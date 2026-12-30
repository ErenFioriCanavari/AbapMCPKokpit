//! Bağlantıyı deneme: kasadaki kullanıcı ve şifreyle ADT'ye (ADT'siz sistemde SOAP-RFC'ye) tek bir okuma isteği.
//!
//! Hatalı denemeler SAP hesabını kilitleyebildiği için istek bir kez gönderilir, kendiliğinden yinelenmez.

use crate::musteri::System;
use serde::Serialize;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Debug, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    /// SAP kullanıcıyı veya şifreyi kabul etmedi: yeniden denemek hesabı kilitleyebilir.
    pub giris_hatasi: bool,
    pub mesaj: String,
}

fn explain(code: &str, error: &str) -> Outcome {
    let r = |ok, giris_hatasi, mesaj: &str| Outcome { ok, giris_hatasi, mesaj: mesaj.into() };
    match code {
        "200" => r(true, false, "Giriş başarılı, ADT yanıt veriyor."),
        "401" => r(false, true, "SAP girişi kabul etmedi: kullanıcı, şifre veya client yanlış ya da kullanıcı kilitli. Düzeltmeden yeniden denemeyin, hesap kilitlenebilir."),
        "403" => r(false, false, "Sunucu isteği reddetti: kullanıcının ADT yetkisi (S_ADT_RES) eksik veya ADT servisi (SICF) kapalı olabilir."),
        "404" => r(false, false, "Sunucu yanıt verdi ama ADT bulunamadı. Adres yanlış olabilir veya ADT servisi (SICF: /sap/bc/adt) kapalıdır."),
        "000" | "" if error.contains("certificate") || error.contains("SSL") || error.contains("schannel") =>
            r(false, false, "Güvenli bağlantı kurulamadı (sertifika veya port sorunu)."),
        "000" | "" => r(false, false, "Sunucuya ulaşılamadı. VPN bağlantısını ve adresi kontrol edin."),
        c if c.starts_with('3') => r(false, false, "Sunucu başka bir giriş sayfasına yönlendirdi; kullanıcı ve şifreyle giriş kapalı olabilir (SSO)."),
        c => r(false, false, &format!("Sunucu beklenmeyen bir yanıt verdi (HTTP {c}).")),
    }
}

/// curl ayar dosyasında tırnak içindeki değer.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// ADT'siz sistemde deneme: tek bir SOAP-RFC çağrısı.
fn test_rfc(s: &System) -> Result<Outcome, String> {
    use rfc::Caller;
    Ok(match crate::uygulama::rfc_client(s)?.call("RFC_SYSTEM_INFO", &[]) {
        Ok(_) => Outcome { ok: true, giris_hatasi: false, mesaj: "Giriş başarılı, SAP-RFC yanıt veriyor.".into() },
        Err(e) if e.code == rfc::AUTH => explain("401", ""),
        Err(e) => Outcome { ok: false, giris_hatasi: false, mesaj: e.message },
    })
}

pub fn test(s: &System) -> Result<Outcome, String> {
    if s.launcher == crate::musteri::RFC {
        return test_rfc(s);
    }
    let target = s.cred_target.as_deref().ok_or("Bu sistem Windows kasasını kullanmıyor.")?;
    let cred = kasa::read(target).ok_or("Önce şifreyi girin.")?;
    // --user bayrağı kasadaki kullanıcıdan önceliklidir.
    let user = if s.user_locked { &s.user } else { &cred.user };
    // Kullanıcı adındaki ':' şifreyle karışır; satır sonu ayar dosyasını bozar.
    if user.contains(':') || [user, &cred.password].iter().any(|v| v.chars().any(char::is_control)) {
        return Err("Kullanıcı veya şifre denenemeyen bir karakter içeriyor.".into());
    }
    let scheme_ok = ["https://", "http://"].iter().any(|p| s.url.to_lowercase().starts_with(p));
    if !scheme_ok || s.url.chars().any(|c| c.is_control()) || !s.client.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Bağlantının adresi veya client'ı geçersiz.".into());
    }
    let client = if s.client.is_empty() { String::new() } else { format!("?sap-client={}", s.client) };
    let url = format!("{}/sap/bc/adt/core/discovery{client}", s.url.trim_end_matches('/'));
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut cmd = Command::new(Path::new(&root).join("System32").join("curl.exe"));
    // Yönlendirme izlenmez, yineleme yoktur. Şifre komut satırında görünmesin diye ayarlar girişten okunur.
    cmd.args(["-q", "-sS", "--basic", "--proto", "=https,http", "--ssl-revoke-best-effort", "--connect-timeout", "10", "--max-time", "30"])
        .args(["-o", "NUL", "-w", "%{http_code}", "-K", "-"]);
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW)
        .spawn().map_err(|e| format!("Deneme başlatılamadı: {e}"))?;
    let config = format!("url = {}\nuser = {}\n", quote(&url), quote(&format!("{user}:{}", cred.password))) + &crate::uygulama::tls_config(s.insecure, &s.ca_file, &s.ca_pin)?;
    let sent = child.stdin.take().ok_or("Deneme başlatılamadı.")?.write_all(config.as_bytes());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    sent.map_err(|e| format!("Deneme başlatılamadı: {e}"))?;
    Ok(explain(String::from_utf8_lossy(&out.stdout).trim(), &String::from_utf8_lossy(&out.stderr)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    /// Kasaya aynı anda yazılırken Windows okumayı ara sıra boş döndürüyor; kasayı kullanan testler sırayla çalışır.
    static KASA: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Tek isteğe yanıt veren sahte sunucu; gelen istekleri döner.
    fn serve(status: &'static str) -> (String, std::thread::JoinHandle<Vec<String>>) {
        serve_body(status, "")
    }

    fn serve_body(status: &'static str, body: &'static str) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        (url, std::thread::spawn(move || {
            l.set_nonblocking(true).unwrap();
            let (mut got, start) = (vec![], std::time::Instant::now());
            while start.elapsed().as_millis() < 1500 {
                let Ok((mut s, _)) = l.accept() else { std::thread::sleep(std::time::Duration::from_millis(10)); continue };
                s.set_nonblocking(false).unwrap();
                let mut b = [0; 4096];
                let n = s.read(&mut b).unwrap();
                got.push(String::from_utf8_lossy(&b[..n]).to_string());
                write!(s, "HTTP/1.1 {status}\r\nWWW-Authenticate: Basic realm=\"SAP\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            got
        }))
    }

    #[test]
    fn rfc_denemesi() {
        const OK: &str = "<e:Envelope xmlns:e=\"x\"><e:Body><u:RFC_SYSTEM_INFO.Response xmlns:u=\"y\"><RFCSI_EXPORT><RFCSYSID>ABC</RFCSYSID></RFCSI_EXPORT></u:RFC_SYSTEM_INFO.Response></e:Body></e:Envelope>";
        let _sira = KASA.lock().unwrap_or_else(|e| e.into_inner());
        let target = kasa::target(&format!("_DeneRfc{}", std::process::id()), "Dev");
        kasa::write(&target, "KUL", "gizli-p").unwrap();
        let sistem = |url: &str| System { launcher: crate::musteri::RFC.into(), ..crate::musteri::tests::baglanti(url, "100", &target) };
        for (status, body, ok, giris, metin) in [("200 OK", OK, true, false, "SAP-RFC"), ("401 Unauthorized", "", false, true, "kilitlenebilir"), ("404 Not Found", "", false, false, "/sap/bc/soap/rfc")] {
            let (url, h) = serve_body(status, body);
            let r = test(&sistem(&url)).unwrap();
            assert_eq!((r.ok, r.giris_hatasi), (ok, giris), "{r:?}");
            assert!(r.mesaj.contains(metin) && !r.mesaj.contains("gizli-p"), "{r:?}");
            let got = h.join().unwrap();
            assert_eq!(got.len(), 1, "yalnızca bir istek gitmeli");
            assert!(got[0].starts_with("POST /sap/bc/soap/rfc?sap-client=100"), "{}", got[0]);
        }
        kasa::delete(&target).unwrap();
        assert!(test(&sistem("http://127.0.0.1:1")).is_err());
    }

    #[test]
    fn giris_bir_kez_denenir() {
        let _sira = KASA.lock().unwrap_or_else(|e| e.into_inner());
        let target = kasa::target(&format!("_Dene{}", std::process::id()), "Dev");
        kasa::write(&target, "KUL", "p\"a\\ş").unwrap();
        for (status, ok, giris) in [("200 OK", true, false), ("401 Unauthorized", false, true), ("302 Found\r\nLocation: http://127.0.0.1:1/", false, false)] {
            let (url, h) = serve(status);
            let s: System = crate::musteri::tests::baglanti(&url, "100", &target);
            let r = test(&s).unwrap();
            assert_eq!((r.ok, r.giris_hatasi), (ok, giris), "{r:?}");
            let got = h.join().unwrap();
            assert_eq!(got.len(), 1, "yalnızca bir istek gitmeli");
            assert!(got[0].starts_with("GET /sap/bc/adt/core/discovery?sap-client=100 "), "{}", got[0]);
            // KUL:p"a\ş
            assert!(got[0].contains("Authorization: Basic S1VMOnAiYVzFnw=="), "{}", got[0]);
        }
        let r = test(&crate::musteri::tests::baglanti("http://127.0.0.1:1", "100", &target)).unwrap();
        assert!(!r.ok && r.mesaj.contains("ulaşılamadı"), "{r:?}");
        kasa::delete(&target).unwrap();
        assert!(test(&crate::musteri::tests::baglanti("http://127.0.0.1:1", "100", &target)).is_err());
    }
}
