//! SOAP-RFC istemcisi: zarfı kurar, Windows'un curl'ü ile gönderir, yanıtı ayrıştırır.
//!
//! Hatalı denemeler SAP hesabını kilitleyebildiği için istek yinelenmez; SAP girişi bir kez reddederse
//! bu istemci bir daha istek göndermez.

use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::BTreeMap;
use std::fmt;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const NS: &str = "urn:sap-com:document:sap:rfc:functions";
const PATH: &str = "/sap/bc/soap/rfc";
/// SAP kullanıcıyı veya şifreyi kabul etmedi.
pub const AUTH: &str = "AUTH";

pub type Fields = BTreeMap<String, String>;
pub type Params<'a> = &'a [(&'a str, Value)];

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Row(Fields),
    Table(Vec<Fields>),
}

impl Value {
    /// Tablo satırları. Boş tablo yanıtta boş metinden ayırt edilemez; ikisi de boş listedir.
    pub fn rows(&self) -> &[Fields] {
        if let Value::Table(t) = self { t } else { &[] }
    }
}

/// `code`: "AUTH", "NETWORK", "HTTP_<kod>", "BAD_RESPONSE", "BAD_INPUT" veya SAP'nin istisna adı.
#[derive(Debug, Clone, PartialEq)]
pub struct SapError {
    pub code: String,
    pub message: String,
}

impl SapError {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        SapError { code: code.into(), message: message.into() }
    }
}

impl fmt::Display for SapError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// Şifre içerir: `Debug` bilerek yoktur, günlüğe veya dosyaya yazılmaz.
#[derive(Clone)]
pub struct Conn {
    pub url: String,
    pub client: String,
    pub user: String,
    pub password: String,
    pub language: String,
    pub insecure: bool,
}

/// Uzaktan çağrılabilen bir fonksiyonu çalıştırır; testler sahtesini verir.
pub trait Caller {
    fn call(&self, fm: &str, params: Params) -> Result<BTreeMap<String, Value>, SapError>;
}

pub struct Client {
    conn: Conn,
    endpoint: String,
    rejected: AtomicBool,
}

impl Client {
    pub fn new(conn: Conn) -> Result<Client, SapError> {
        let bad = |m: &str| Err(SapError::new("BAD_INPUT", m));
        // Kullanıcı adındaki ':' şifreyle karışır; satır sonu curl ayarlarını bozar.
        if conn.user.contains(':') || [&conn.user, &conn.password].iter().any(|v| v.chars().any(char::is_control)) {
            return bad("Kullanıcı veya şifre kullanılamayan bir karakter içeriyor.");
        }
        let url = conn.url.trim_end_matches('/');
        let url = url.strip_suffix(PATH).unwrap_or(url);
        let scheme_ok = ["https://", "http://"].iter().any(|p| url.to_lowercase().starts_with(p));
        if !scheme_ok || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return bad("Bağlantının adresi geçersiz.");
        }
        if conn.client.len() != 3 || !conn.client.bytes().all(|b| b.is_ascii_digit()) {
            return bad("Client üç haneli olmalı.");
        }
        if !conn.language.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return bad("Oturum dili geçersiz.");
        }
        let lang = if conn.language.is_empty() { String::new() } else { format!("&sap-language={}", conn.language) };
        let endpoint = format!("{url}{PATH}?sap-client={}{lang}", conn.client);
        Ok(Client { endpoint, conn, rejected: AtomicBool::new(false) })
    }

    /// (HTTP kodu, gövde)
    fn post(&self, body: &str) -> Result<(String, Vec<u8>), SapError> {
        let net = |m: String| SapError::new("NETWORK", m);
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        // Yönlendirme izlenmez, vekil sunucu kullanılmaz, yineleme yoktur. Şifre komut satırında görünmesin diye ayarlar girişten okunur.
        let mut child = Command::new(Path::new(&root).join("System32").join("curl.exe"))
            .args(["-q", "-sS", "--basic", "--proto", "=https,http", "--ssl-revoke-best-effort", "--connect-timeout", "10", "--max-time", "60"])
            .args(["-w", "\n%{http_code}", "-K", "-"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW)
            .spawn().map_err(|e| net(format!("curl başlatılamadı: {e}")))?;
        let mut config = format!(
            "globoff\nnoproxy = \"*\"\nurl = {}\nuser = {}\nheader = \"Content-Type: text/xml; charset=utf-8\"\nheader = \"SOAPAction: {NS}\"\ndata-binary = {}\n",
            quote(&self.endpoint), quote(&format!("{}:{}", self.conn.user, self.conn.password)), quote(body)
        );
        if self.conn.insecure {
            config += "insecure\n";
        }
        let sent = child.stdin.take().map(|mut i| i.write_all(config.as_bytes()));
        let out = child.wait_with_output().map_err(|e| net(format!("curl beklenirken hata: {e}")))?;
        if !matches!(sent, Some(Ok(()))) {
            return Err(net("İstek gönderilemedi.".into()));
        }
        let mut body = out.stdout;
        let code = body.iter().rposition(|b| *b == b'\n').map(|i| String::from_utf8_lossy(&body.split_off(i)).trim().to_string()).unwrap_or_default();
        if !out.status.success() || code == "000" {
            let e = String::from_utf8_lossy(&out.stderr);
            let e = e.lines().next().unwrap_or("").trim_start_matches("curl: ");
            return Err(net(format!("SAP'ye ulaşılamadı ({e}). VPN bağlantısını ve adresi kontrol edin.")));
        }
        Ok((code, body))
    }
}

impl Caller for Client {
    fn call(&self, fm: &str, params: Params) -> Result<BTreeMap<String, Value>, SapError> {
        let refused = || SapError::new(AUTH, "SAP girişi kabul etmedi: kullanıcı, şifre veya client yanlış ya da kullanıcı kilitli. Hesap kilitlenmesin diye yeniden denenmez; şifreyi SAP Kokpit'te düzeltip yeniden bağlanın.");
        if self.rejected.load(Ordering::Relaxed) {
            return Err(refused());
        }
        let (code, body) = self.post(&envelope(fm, params))?;
        let http = |m: String| Err(SapError::new(&format!("HTTP_{code}"), m));
        match code.as_str() {
            // Kod sayfası farklıysa Türkçe harfler sessizce bozulurdu.
            "200" => match String::from_utf8(body) {
                Ok(b) => parse(&b, fm),
                Err(_) => Err(SapError::new("BAD_RESPONSE", "SAP'nin yanıtı UTF-8 değil; Türkçe harfler bozulmasın diye kullanılmadı.")),
            },
            "401" => {
                self.rejected.store(true, Ordering::Relaxed);
                Err(refused())
            }
            _ if String::from_utf8_lossy(&body).contains("Fault>") => parse(&String::from_utf8_lossy(&body), fm),
            "403" | "404" => http(format!("SAP isteği reddetti (HTTP {code}): SICF'te {PATH} servisi kapalı veya kullanıcının yetkisi (S_ICF, S_RFC) eksik olabilir.")),
            c if c.starts_with('3') => http("Sunucu başka bir sayfaya yönlendirdi; kullanıcı ve şifreyle giriş kapalı olabilir (SSO).".into()),
            _ => http(format!("SAP beklenmeyen bir yanıt verdi (HTTP {code}).")),
        }
    }
}

/// curl ayar dosyasında tırnak içindeki değer.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r"))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub(crate) fn envelope(fm: &str, params: Params) -> String {
    let fields = |f: &Fields| f.iter().map(|(k, v)| format!("<{k}>{}</{k}>", escape(v))).collect::<String>();
    let body: String = params.iter().map(|(name, v)| match v {
        Value::Table(t) if t.is_empty() => format!("<{name}/>"),
        Value::Table(t) => format!("<{name}>{}</{name}>", t.iter().map(|r| format!("<item>{}</item>", fields(r))).collect::<String>()),
        Value::Row(r) => format!("<{name}>{}</{name}>", fields(r)),
        Value::Text(t) => format!("<{name}>{}</{name}>", escape(t)),
    }).collect();
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><soapenv:Envelope xmlns:soapenv=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:urn=\"{NS}\"><soapenv:Header/><soapenv:Body><urn:{fm}>{body}</urn:{fm}></soapenv:Body></soapenv:Envelope>")
}

#[derive(Default)]
struct Node {
    name: String,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    fn fields(&self) -> Fields {
        self.children.iter().map(|c| (c.name.clone(), c.text.clone())).collect()
    }

    fn find(&self, name: &str) -> Option<&Node> {
        self.child(name).or_else(|| self.children.iter().find_map(|c| c.find(name)))
    }
}

/// `&amp;`, `&#252;`, `&#x22;` gibi başvurunun karşılığı.
fn reference(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// XML ağacı. Bozuk veya yarım belgede `None`: eksik kaynak tammış gibi gösterilmez.
fn tree(xml: &str) -> Option<Node> {
    let mut r = Reader::from_str(xml);
    let mut stack = vec![Node::default()];
    loop {
        match r.read_event().ok()? {
            Event::Start(e) => stack.push(Node { name: e.local_name().as_ref().to_string(), ..Node::default() }),
            Event::Empty(e) => stack.last_mut()?.children.push(Node { name: e.local_name().as_ref().to_string(), ..Node::default() }),
            Event::End(_) => {
                let n = stack.pop()?;
                stack.last_mut()?.children.push(n);
            }
            Event::Text(t) => stack.last_mut()?.text += &t,
            Event::CData(t) => stack.last_mut()?.text += &t,
            Event::GeneralRef(t) => stack.last_mut()?.text.push(reference(&t)?),
            Event::Eof => return if stack.len() == 1 { stack.pop() } else { None },
            _ => {}
        }
    }
}

pub(crate) fn parse(xml: &str, fm: &str) -> Result<BTreeMap<String, Value>, SapError> {
    let bad = || SapError::new("BAD_RESPONSE", "SAP'den beklenmeyen bir yanıt geldi (SOAP yanıtı değil veya yarım).");
    let doc = tree(xml).ok_or_else(bad)?;
    let body = doc.child("Envelope").and_then(|e| e.child("Body")).ok_or_else(bad)?;
    if let Some(f) = body.child("Fault") {
        let text = |n: Option<&Node>| n.map(|n| n.text.trim().to_string()).filter(|t| !t.is_empty());
        let detail = f.child("detail");
        let code = text(detail.and_then(|d| d.find("Name"))).or_else(|| text(f.child("faultstring"))).unwrap_or_else(|| "FAULT".into());
        let more = text(detail.and_then(|d| d.find("Text"))).map(|t| format!(" ({t})")).unwrap_or_default();
        return Err(SapError::new(&code, format!("SAP hatası: {code}{more}")));
    }
    let res = body.child(&format!("{fm}.Response")).ok_or_else(bad)?;
    Ok(res.children.iter().map(|n| {
        let v = if n.children.is_empty() {
            Value::Text(n.text.clone())
        } else if n.children.iter().all(|c| c.name == "item") {
            Value::Table(n.children.iter().map(Node::fields).collect())
        } else {
            Value::Row(n.fields())
        };
        (n.name.clone(), v)
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    fn yanit(ic: &str) -> String {
        format!("<?xml version=\"1.0\"?><SOAP-ENV:Envelope xmlns:SOAP-ENV=\"x\"><SOAP-ENV:Body>{ic}</SOAP-ENV:Body></SOAP-ENV:Envelope>")
    }

    /// `ms` boyunca her isteğe aynı yanıtı veren sahte sunucu; gelen istekleri döner.
    fn serve(status: &'static str, body: impl Into<Vec<u8>>, ms: u128) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let body = body.into();
        (url, std::thread::spawn(move || {
            l.set_nonblocking(true).unwrap();
            let (mut got, start) = (vec![], Instant::now());
            while start.elapsed().as_millis() < ms {
                let Ok((mut s, _)) = l.accept() else { std::thread::sleep(Duration::from_millis(10)); continue };
                s.set_nonblocking(false).unwrap();
                let (mut all, mut b) = (vec![], [0; 4096]);
                loop {
                    let n = s.read(&mut b).unwrap();
                    all.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&all).to_string();
                    let done = t.split_once("\r\n\r\n").is_some_and(|(h, _)| {
                        let len = h.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|n| n.parse::<usize>().ok())).unwrap_or(0);
                        all.len() >= h.len() + 4 + len
                    });
                    if n == 0 || done { break; }
                }
                got.push(String::from_utf8_lossy(&all).to_string());
                write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                s.write_all(&body).unwrap();
            }
            got
        }))
    }

    fn conn(url: &str) -> Conn {
        Conn { url: url.into(), client: "100".into(), user: "KUL".into(), password: "g\"i\\zliş".into(), language: "TR".into(), insecure: true }
    }

    #[test]
    fn zarf_kacislari() {
        let row = Fields::from([("TEXT".to_string(), "A = 'B'".to_string())]);
        let e = envelope("ZFM", &[("X", Value::Text("A<B&'C'".into())), ("DATA", Value::Table(vec![])), ("OPTIONS", Value::Table(vec![row]))]);
        assert!(e.contains("<urn:ZFM><X>A&lt;B&amp;&apos;C&apos;</X><DATA/><OPTIONS><item><TEXT>A = &apos;B&apos;</TEXT></item></OPTIONS></urn:ZFM>"), "{e}");
    }

    #[test]
    fn kaynak_satiri_bozulmaz() {
        let r = parse(&yanit("<urn:F.Response xmlns:urn=\"y\"><S>\n<item><LINE>  IF a &lt;&gt; b. &#x22;ş&#252;&amp;</LINE></item>\n<item><LINE>   </LINE></item><item><LINE/></item></S></urn:F.Response>"), "F").unwrap();
        let Value::Table(t) = &r["S"] else { panic!("{r:?}") };
        assert_eq!(t.iter().map(|x| x["LINE"].as_str()).collect::<Vec<_>>(), ["  IF a <> b. \"şü&", "   ", ""]);
    }

    #[test]
    fn bos_tablo_ve_yapi() {
        let r = parse(&yanit("<F.Response><DATA/><E><SID>ABC</SID></E><T><item><A>1</A></item></T><X>7</X></F.Response>"), "F").unwrap();
        assert!(r["DATA"].rows().is_empty());
        assert_eq!(r["E"], Value::Row(Fields::from([("SID".into(), "ABC".into())])));
        assert_eq!((r["T"].rows().len(), &r["X"]), (1, &Value::Text("7".into())));
        assert_eq!(parse(&yanit("<Baska/>"), "F").unwrap_err().code, "BAD_RESPONSE");
        assert_eq!(parse("<html>giriş", "F").unwrap_err().code, "BAD_RESPONSE");
    }

    #[test]
    fn sap_istisnasi() {
        let f = "<S:Fault><faultcode>c</faultcode><faultstring>NOT_FOUND</faultstring><detail><rfc:F.Exception><Name>NOT_FOUND</Name><Text>Program yok</Text></rfc:F.Exception></detail></S:Fault>";
        let e = parse(&yanit(f), "F").unwrap_err();
        assert_eq!(e.code, "NOT_FOUND");
        assert!(e.message.contains("Program yok"));
    }

    #[test]
    fn istek_ve_hata_yaniti() {
        let (url, h) = serve("500 Internal Server Error", yanit("<Fault><faultstring>DATA_BUFFER_EXCEEDED</faultstring></Fault>"), 1200);
        let c = Client::new(conn(&format!("{url}/sap/bc/soap/rfc/"))).unwrap();
        assert_eq!(c.call("ZFM", &[("X", Value::Text("ş\"\\".into()))]).unwrap_err().code, "DATA_BUFFER_EXCEEDED");
        let got = h.join().unwrap();
        assert!(got[0].starts_with("POST /sap/bc/soap/rfc?sap-client=100&sap-language=TR "), "{}", got[0]);
        assert!(got[0].contains("SOAPAction: urn:sap-com:document:sap:rfc:functions") && got[0].contains("Content-Type: text/xml; charset=utf-8"));
        assert!(got[0].contains("Authorization: Basic S1VMOmciaVx6bGnFnw==") && got[0].contains("<X>ş&quot;\\</X>"), "{}", got[0]);
    }

    #[test]
    fn reddedilen_giris_bir_kez_gider() {
        let (url, h) = serve("401 Unauthorized", String::new(), 1500);
        let c = Client::new(conn(&url)).unwrap();
        for _ in 0..2 {
            assert_eq!(c.call("ZFM", &[]).unwrap_err().code, AUTH);
        }
        assert_eq!(h.join().unwrap().len(), 1, "ikinci istek gitmemeli");
    }

    #[test]
    fn servis_kapali() {
        for status in ["403 Forbidden", "404 Not Found"] {
            let (url, h) = serve(status, "<html>gizlenen sayfa</html>", 1000);
            let e = Client::new(conn(&url)).unwrap().call("ZFM", &[]).unwrap_err();
            assert!(e.message.contains("/sap/bc/soap/rfc"), "{e:?}");
            h.join().unwrap();
        }
    }

    /// Vekil sunucu ayarı şifreyi SAP'den başka bir yere göndermez.
    #[test]
    fn vekil_sunucu_kullanilmaz() {
        let (vekil, h) = serve("403 Forbidden", "", 1500);
        std::env::set_var("HTTP_PROXY", &vekil);
        let e = Client::new(conn("http://sap.ornek.invalid:8000")).unwrap().call("ZFM", &[]).unwrap_err();
        std::env::remove_var("HTTP_PROXY");
        assert_eq!((e.code.as_str(), h.join().unwrap().len()), ("NETWORK", 0), "{e:?}");
    }

    /// Başka kod sayfasındaki yanıtta Türkçe harfler sessizce bozulmaz.
    #[test]
    fn utf8_olmayan_yanit() {
        let mut govde = yanit("<F.Response><S><item><LINE>WRITE '?'.</LINE></item></S></F.Response>").into_bytes();
        let i = govde.windows(3).position(|w| w == b"'?'").unwrap() + 1;
        govde[i] = 0xFE;
        let (url, h) = serve("200 OK", govde, 1000);
        let e = Client::new(conn(&url)).unwrap().call("F", &[]).unwrap_err();
        assert!(e.code == "BAD_RESPONSE" && e.message.contains("UTF-8"), "{e:?}");
        h.join().unwrap();
        // Hata sayfasının kod sayfası, asıl nedeni gizlemez.
        let (url, h) = serve("401 Unauthorized", vec![0xFE], 1000);
        assert_eq!(Client::new(conn(&url)).unwrap().call("F", &[]).unwrap_err().code, AUTH);
        h.join().unwrap();
    }

    #[test]
    fn sifre_iletide_yok() {
        let e = Client::new(conn("http://127.0.0.1:1")).unwrap().call("ZFM", &[]).unwrap_err();
        assert_eq!(e.code, "NETWORK");
        assert!(!e.message.contains("zli"), "{e:?}");
        for bad in [Conn { user: "A:B".into(), ..conn("http://a") }, Conn { client: "1&x".into(), ..conn("http://a") }, conn("ftp://a"), Conn { password: "a\nb".into(), ..conn("http://a") }] {
            assert!(Client::new(bad).is_err());
        }
    }
}
