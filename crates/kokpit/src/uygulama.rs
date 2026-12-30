//! Fiori (UI5) uygulamaları: müşteri klasöründekileri listeleme, SAP'deki BSP uygulamasını indirme,
//! bilgisayardaki bir uygulamayı müşteri klasörüne kopyalama. SAP'den yalnızca okunur.

use crate::{adt, detay, dosya, md};
use crate::musteri::System;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Müşteri klasöründeki bir uygulama.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub klasor: String,
    pub app_id: String,
    pub baslik: String,
    pub bsp: String,
    pub paket: String,
    #[serde(skip)]
    pub servisler: Vec<String>,
}

/// SAP'deki bir BSP uygulaması.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bsp {
    pub ad: String,
    pub aciklama: String,
    pub paket: String,
    /// SAP'nin UI5 uygulama dizininde var. Yoksa UI5 olmayan bir BSP olabilir.
    pub ui5: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BspList {
    pub liste: Vec<Bsp>,
    /// Listenin neden eksik olabileceği.
    pub uyari: String,
}

/// Kopyalanabilecek uygulama.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Candidate {
    pub yol: String,
    pub klasor: String,
    pub baslik: String,
}

// ---------- Yerel uygulamalar ----------

/// `key: değer` satırının değeri: tırnaksız, sondaki açıklama atılmış.
pub fn yaml_scalar(line: &str, key: &str) -> Option<String> {
    let v = line.trim().strip_prefix(key)?.strip_prefix(':')?.trim();
    let v = match v.chars().next() {
        Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
        _ => v.split(" #").next().unwrap_or("").trim(),
    };
    Some(v.to_string())
}

/// ui5-deploy.yaml'daki `app:` bloğundan (BSP adı, paket).
fn deploy_info(yaml: &str) -> (String, String) {
    let (mut name, mut package) = (String::new(), String::new());
    let mut depth = None;
    for line in yaml.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
        let indent = line.len() - line.trim_start().len();
        match depth {
            None if line.trim_end().trim_start() == "app:" => depth = Some(indent),
            Some(d) if indent <= d => break,
            Some(_) => {
                if let Some(v) = yaml_scalar(line, "name") {
                    name = v;
                } else if let Some(v) = yaml_scalar(line, "package") {
                    package = v;
                }
            }
            None => {}
        }
    }
    (name, package)
}

/// `{{anahtar}}` başlığını i18n dosyasından çözer.
fn title(webapp: &Path, manifest: &Value) -> String {
    let t = manifest["sap.app"]["title"].as_str().unwrap_or("");
    let Some(key) = t.strip_prefix("{{").and_then(|x| x.strip_suffix("}}")) else { return t.to_string() };
    for f in ["i18n_tr.properties", "i18n.properties"] {
        let text = dosya::read_text(&webapp.join("i18n").join(f)).unwrap_or_default();
        let hit = text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()));
        if let Some(v) = hit {
            return unescape_properties(&v);
        }
    }
    String::new()
}

fn read_app(dir: &Path) -> Option<App> {
    let webapp = dir.join("webapp");
    let text = dosya::read_text(&webapp.join("manifest.json"))?;
    let m = dosya::parse_jsonc(&text).unwrap_or(Value::Null);
    let (bsp, paket) = deploy_info(&dosya::read_text(&dir.join("ui5-deploy.yaml")).unwrap_or_default());
    let servisler = m["sap.app"]["dataSources"].as_object().into_iter().flatten()
        .filter_map(|(_, s)| s["uri"].as_str()?.trim_end_matches('/').rsplit('/').next().map(str::to_string))
        .filter(|s| s.to_uppercase().ends_with("_SRV"))
        .collect();
    Some(App {
        klasor: dir.file_name()?.to_string_lossy().to_string(),
        app_id: m["sap.app"]["id"].as_str().unwrap_or("").to_string(),
        baslik: title(&webapp, &m),
        bsp,
        paket,
        servisler,
    })
}

/// Doğrudan alt klasörlerdeki uygulamalar (`webapp\manifest.json` içerenler), ada göre sıralı.
fn sub_apps(dir: &Path) -> Vec<App> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<App> = entries.flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_name() != "node_modules")
        .filter_map(|e| read_app(&e.path()))
        .collect();
    list.sort_by_key(|a| a.klasor.to_lowercase());
    list
}

pub fn list(dir: &Path) -> Vec<App> {
    sub_apps(dir)
}

fn check_folder(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let up = name.to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL", "NODE_MODULES", "DOCS", "TOOLS"].contains(&up.as_str())
        || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")));
    let ok = name.len() <= 60 && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok || reserved {
        return Err(format!("Klasör adı geçersiz: \"{name}\". Harf, rakam, - ve _ kullanın (en çok 60 karakter)."));
    }
    let target = dir.join(name);
    if target.exists() {
        return Err(format!("{name} klasörü zaten var; üzerine yazılmaz. Başka bir ad verin."));
    }
    Ok(target)
}

/// Hazırlanırken kullanılan klasör; `finish` çağrılmazsa silinir. Hedefle aynı yerdedir, böylece yarım uygulama görünmez.
struct Staging(PathBuf);
impl Staging {
    fn new(dir: &Path) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = dir.join(format!(".kokpit-gecici-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&d).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
        Ok(Staging(d))
    }
    fn finish(self, part: &str, target: &Path) -> Result<(), String> {
        fs::rename(self.0.join(part), target).map_err(|e| format!("{} oluşturulamadı: {e}", target.display()))
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ---------- Klasörden ekleme ----------

/// Yol bir uygulamaysa kendisi, değilse içindeki uygulamalar.
pub fn candidates(path: &str) -> Result<Vec<Candidate>, String> {
    let p = PathBuf::from(path.trim().trim_matches('"'));
    if !p.is_absolute() || !p.is_dir() {
        return Err("Klasör bulunamadı. Tam yolu yazın.".into());
    }
    let list = match read_app(&p) {
        Some(a) => vec![(p.clone(), a)],
        None => sub_apps(&p).into_iter().map(|a| (p.join(&a.klasor), a)).collect(),
    };
    if list.is_empty() {
        return Err("Bu klasörde uygulama yok (webapp\\manifest.json bulunamadı).".into());
    }
    Ok(list.into_iter().map(|(p, a)| Candidate { yol: p.to_string_lossy().to_string(), klasor: a.klasor, baslik: a.baslik }).collect())
}

/// Yeniden üretilebilen klasörler ve içinde şifre bulunabilen dosyalar kopyalanmaz.
fn skipped(name: &str, top: bool) -> bool {
    name == "node_modules" || (top && name == "dist") || name == ".env" || name.starts_with(".env.")
}

fn copy_dir(from: &Path, to: &Path, top: bool, env_left: &mut bool) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("{} kopyalanamadı: {e}", p.display());
    fs::create_dir_all(to).map_err(|e| err(to, e))?;
    for e in fs::read_dir(from).map_err(|e| err(from, e))? {
        let e = e.map_err(|x| err(from, x))?;
        let name = e.file_name().to_string_lossy().to_string();
        let kind = e.file_type().map_err(|x| err(&e.path(), x))?;
        if skipped(&name, top) || kind.is_symlink() {
            *env_left |= name.starts_with(".env");
            continue;
        }
        if kind.is_dir() {
            copy_dir(&e.path(), &to.join(&name), false, env_left)?;
        } else {
            fs::copy(e.path(), to.join(&name)).map_err(|x| err(&e.path(), x))?;
        }
    }
    Ok(())
}

/// Uygulamayı müşteri klasörüne kopyalar; kaynağa dokunmaz. Kullanıcıya gösterilecek notu döndürür.
pub fn copy(dir: &Path, source: &str, folder: &str) -> Result<String, String> {
    let src = PathBuf::from(source);
    if read_app(&src).is_none() {
        return Err(format!("{source} bir uygulama klasörü değil."));
    }
    let target = check_folder(dir, folder)?;
    let (real_src, real_dir) = (src.canonicalize().map_err(|e| e.to_string())?, dir.canonicalize().map_err(|e| e.to_string())?);
    if real_dir.starts_with(&real_src) || real_src.starts_with(&real_dir) {
        return Err("Uygulama zaten bu müşteri klasöründe.".into());
    }
    let st = Staging::new(dir)?;
    let mut env_left = false;
    copy_dir(&src, &st.0.join("a"), true, &mut env_left)?;
    st.finish("a", &target)?;
    write_table(dir)?;
    Ok(if env_left { ".env kopyalanmadı (şifre içerebilir)".into() } else { String::new() })
}

// ---------- SAP'ye erişim ----------

pub struct Conn {
    url: String,
    client: String,
    lang: String,
    user: String,
    password: String,
    insecure: bool,
    ca_file: String,
    ca_pin: String,
}

/// Girişin reddedildiğini belirten hata; kendiliğinden yeniden denenmez.
pub const LOGIN_REJECTED: &str = "SAP girişi kabul etmedi: kullanıcı, şifre veya client yanlış olabilir. Hesap kilitlenmesin diye yeniden denenmedi.";

/// Sistemin kasadaki şifresiyle bağlantı bilgisi.
pub fn connect(s: &System) -> Result<Conn, String> {
    if s.launcher == crate::musteri::RFC {
        return Err(format!("{}: ADT'siz (SOAP-RFC) bağlantıda bu işlem yapılamaz.", s.name));
    }
    let c = credential(s)?;
    Ok(Conn { url: s.url.trim_end_matches('/').into(), client: s.client.clone(), lang: adt::language_of(s).into(), user: c.user, password: c.password, insecure: s.insecure, ca_file: s.ca_file.clone(), ca_pin: s.ca_pin.clone() })
}

/// Sistemin kasadaki kullanıcısı ve şifresi.
fn credential(s: &System) -> Result<kasa::Credential, String> {
    let c = s.cred_target.as_deref().and_then(kasa::read).filter(|c| !c.password.is_empty())
        .ok_or_else(|| format!("{}: şifre Windows kasasında yok. Bağlantılar sekmesinden \"Şifre gir\" ile girin.", s.name))?;
    // Yanlış kullanıcıyla deneme SAP hesabını kilitleyebilir.
    if !s.user.is_empty() && !c.user.eq_ignore_ascii_case(&s.user) {
        return Err(format!("{}: kasadaki kullanıcı ({}) bağlantıdakiyle ({}) aynı değil. Şifreyi yeniden girin.", s.name, c.user, s.user));
    }
    Ok(c)
}

/// ADT'siz sistemin SOAP-RFC istemcisi.
pub fn rfc_client(s: &System) -> Result<rfc::Client, String> {
    let c = credential(s)?;
    rfc::Client::new(rfc::Conn { url: s.url.clone(), client: s.client.clone(), user: c.user, password: c.password, language: adt::language_of(s).into(), insecure: s.insecure })
        .map_err(|e| e.to_string())
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// curl ayar dosyasında tırnaklı değer.
fn quoted(v: &str) -> Result<String, String> {
    if v.contains(['\r', '\n', '\0']) {
        return Err("Bağlantı bilgisinde geçersiz karakter var.".into());
    }
    Ok(format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")))
}

/// curl'ün sertifika ayarları. Sabitlenen sunucuda curl yalnızca o anahtarı kabul eder; zincir ve ad ayrıca
/// aranmaz, çünkü kurumun kendi imzaladığı sertifikada ikisi de tutmayabilir (ör. IP adresiyle bağlanınca).
pub fn tls_config(insecure: bool, ca_file: &str, ca_pin: &str) -> Result<String, String> {
    if !ca_pin.is_empty() {
        Ok(format!("insecure\npinnedpubkey = {}\n", quoted(&format!("sha256//{ca_pin}"))?))
    } else if insecure {
        Ok("insecure\n".into())
    } else if !ca_file.is_empty() {
        Ok(format!("cacert = {}\n", quoted(ca_file)?))
    } else {
        Ok(String::new())
    }
}

impl Conn {
    /// sap-adt paketine standart girişten verilen bağlantı bilgisi. Şifre içerir: günlüğe veya dosyaya yazılmaz.
    pub fn request(&self) -> serde_json::Value {
        serde_json::json!({
            "url": self.url, "client": self.client, "kullanici": self.user, "sifre": self.password,
            "sertifika": self.ca_file, "sertifikaAtla": self.insecure,
        })
    }

    /// Yolları `out` klasörüne 0, 1, 2... adlarıyla indirir; HTTP kodlarını döndürür.
    /// Şifre komut satırına değil, curl'ün standart girişine yazılır. Yönlendirme izlenmez: şifre başka sunucuya gitmesin.
    fn get(&self, paths: &[String], out: &Path) -> Result<Vec<u16>, String> {
        let mut cfg = format!("user = {}\n", quoted(&format!("{}:{}", self.user, self.password))?);
        cfg += "basic\nsilent\nshow-error\nproto = \"=http,https\"\nnoproxy = \"*\"\ncookie = \"\"\nssl-revoke-best-effort\n";
        cfg += "connect-timeout = 10\nmax-time = 300\nmax-filesize = 104857600\nparallel\nparallel-max = 6\nwrite-out = \"%{urlnum} %{http_code}\\n\"\n";
        cfg += "header = \"Accept-Language: tr\"\n";
        cfg += &tls_config(self.insecure, &self.ca_file, &self.ca_pin)?;
        for (i, p) in paths.iter().enumerate() {
            let sep = if p.contains('?') { '&' } else { '?' };
            let client = if self.client.is_empty() { String::new() } else { format!("{sep}sap-client={}", encode(&self.client)) };
            cfg += &format!("url = {}\noutput = \"{i}\"\n", quoted(&format!("{}{p}{client}", self.url))?);
        }
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut child = Command::new(Path::new(&root).join("System32").join("curl.exe"))
            .args(["-q", "--globoff", "-K", "-"])
            .current_dir(out)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("curl başlatılamadı: {e}"))?;
        let sent = child.stdin.take().map(|mut i| i.write_all(cfg.as_bytes()));
        let r = child.wait_with_output().map_err(|e| e.to_string())?;
        let mut codes = vec![0u16; paths.len()];
        for l in String::from_utf8_lossy(&r.stdout).lines() {
            if let Some((i, c)) = l.split_once(' ').and_then(|(i, c)| Some((i.parse::<usize>().ok()?, c.trim().parse().ok()?))) {
                if let Some(x) = codes.get_mut(i) {
                    *x = c;
                }
            }
        }
        let ok = r.status.success() && matches!(sent, Some(Ok(())));
        if !ok || codes.contains(&0) {
            let e = String::from_utf8_lossy(&r.stderr);
            let e = e.lines().next().unwrap_or("").trim_start_matches("curl: ").to_string();
            let hint = if e.contains("(60)") || e.contains("(35)") || e.contains("(77)") || e.contains("(90)") { "Sertifika doğrulanamadı." } else { "SAP'ye ulaşılamadı. VPN açık mı?" };
            return Err(format!("{hint} {e}").trim().to_string());
        }
        if codes.contains(&401) {
            return Err("SAP kullanıcı veya şifreyi kabul etmedi (401). Hesap kilitlenmesin diye yeniden denenmedi.".into());
        }
        Ok(codes)
    }

    /// Tek girişle sırayla okur: ilk istek girişi doğrular ve oturumu açar, reddedilirse ötekiler gönderilmez.
    /// `(yol, sorgu)`: sorgu verilirse salt okunur SQL önizlemesi olarak gönderilir. Yanıt: (HTTP kodu, metin).
    pub fn read_all(&self, items: &[(&str, Option<&str>)], out: &Path) -> Result<Vec<(u16, String)>, String> {
        let block = |path: &str, extra: &str| -> Result<String, String> {
            let sep = if path.contains('?') { '&' } else { '?' };
            let client = if self.client.is_empty() { String::new() } else { format!("{sep}sap-client={}", encode(&self.client)) };
            let mut c = format!("url = {}\nuser = {}\n", quoted(&format!("{}{path}{client}", self.url))?, quoted(&format!("{}:{}", self.user, self.password))?);
            c += "basic\nsilent\nshow-error\ngloboff\nproto = \"=http,https\"\nnoproxy = \"*\"\nssl-revoke-best-effort\nconnect-timeout = 10\nmax-time = 45\nmax-filesize = 8388608\n";
            c += &tls_config(self.insecure, &self.ca_file, &self.ca_pin)?;
            Ok(c + extra)
        };
        let run = |cfg: String| -> Result<String, String> {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            let mut child = Command::new(Path::new(&root).join("System32").join("curl.exe")).args(["-q", "-K", "-"]).current_dir(out)
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW)
                .spawn().map_err(|e| format!("curl başlatılamadı: {e}"))?;
            let sent = child.stdin.take().map(|mut i| i.write_all(cfg.as_bytes()));
            let r = child.wait_with_output().map_err(|e| e.to_string())?;
            if !matches!(sent, Some(Ok(()))) {
                return Err("curl başlatılamadı.".into());
            }
            let o = String::from_utf8_lossy(&r.stdout).to_string();
            if o.is_empty() || o.contains("KOD 000") && !o.contains("KOD 2") {
                let e = String::from_utf8_lossy(&r.stderr);
                let cert = ["(60)", "(35)", "(77)"].iter().any(|c| e.contains(c));
                return Err(if cert { "Güvenli bağlantı kurulamadı (sertifika veya port sorunu).".into() } else { "Sunucuya ulaşılamadı. VPN bağlantısını ve adresi kontrol edin.".into() });
            }
            Ok(o)
        };
        let first = run(block("/sap/bc/adt/core/discovery", "header = \"X-CSRF-Token: Fetch\"\ndump-header = \"-\"\noutput = \"NUL\"\nwrite-out = \"KOD %{http_code}\\n\"\n")?)?;
        match first.lines().find_map(|l| l.strip_prefix("KOD ")).unwrap_or("") {
            "200" => {}
            "401" => return Err(LOGIN_REJECTED.into()),
            c => return Err(format!("SAP beklenen yanıtı vermedi (HTTP {c}).")),
        }
        let header = |n: &str| first.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.trim().to_string()).collect::<Vec<_>>();
        let cookies = header("set-cookie").iter().filter_map(|c| c.split(';').next().map(String::from)).collect::<Vec<_>>().join("; ");
        let token = header("x-csrf-token").pop().unwrap_or_default();
        let mut cfg = vec![];
        for (i, (path, sql)) in items.iter().enumerate() {
            let mut x = format!("output = \"{i}\"\nwrite-out = \"{i} KOD %{{http_code}}\\n\"\n");
            if !cookies.is_empty() {
                x += &format!("cookie = {}\n", quoted(&cookies)?);
            }
            if let Some(q) = sql {
                x += &format!("header = {}\nheader = \"Content-Type: text/plain; charset=utf-8\"\nheader = \"Accept: application/vnd.sap.adt.datapreview.table.v1+xml\"\ndata-raw = {}\n", quoted(&format!("X-CSRF-Token: {token}"))?, quoted(q)?);
            }
            cfg.push(block(path, &x)?);
        }
        let codes = run(cfg.join("next\n"))?;
        Ok((0..items.len()).map(|i| {
            let code = codes.lines().find_map(|l| l.strip_prefix(&format!("{i} KOD "))?.trim().parse().ok()).unwrap_or(0);
            let body = fs::read(out.join(i.to_string())).unwrap_or_default();
            let _ = fs::remove_file(out.join(i.to_string()));
            (code, String::from_utf8_lossy(&body).trim_start_matches('\u{feff}').to_string())
        }).collect())
    }

    fn get_text(&self, path: &str, tmp: &Path) -> Result<(u16, String), String> {
        let code = self.get(&[path.to_string()], tmp)?[0];
        let body = fs::read(tmp.join("0")).unwrap_or_default();
        let _ = fs::remove_file(tmp.join("0"));
        Ok((code, String::from_utf8_lossy(&body).trim_start_matches('\u{feff}').to_string()))
    }
}

/// Müşteri uygulaması adı: Z veya Y ile başlar.
fn bsp_ok(name: &str) -> bool {
    name.len() <= 30 && name.starts_with(['Z', 'Y']) && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// ADT arama sonucu: BSP adı -> (açıklama, paket).
fn parse_search(xml: &str) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let mut r = Reader::from_str(xml);
    loop {
        let e = match r.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => e,
            Ok(Event::Eof) | Err(_) => return out,
            Ok(_) => continue,
        };
        let get = |n: &str| e.try_get_attribute(n).ok().flatten().and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok()).map(|v| v.trim().to_string()).unwrap_or_default();
        let name = get("adtcore:name").to_uppercase();
        if get("adtcore:type").starts_with("WAPA") && bsp_ok(&name) {
            out.insert(name, (get("adtcore:description"), get("adtcore:packageName")));
        }
    }
}

/// UI5 uygulama dizini: BSP adı -> başlık.
fn parse_index(json: &str) -> Option<BTreeMap<String, String>> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some(v["results"].as_array()?.iter().filter_map(|r| {
        let name = r["repoName"].as_str()?.to_uppercase();
        bsp_ok(&name).then(|| (name, r["sap.app/title"].as_str().unwrap_or("").to_string()))
    }).collect())
}

const MAX: usize = 1000;

/// SAP'deki Z/Y BSP uygulamaları. İki kaynak birleştirilir: ADT araması (açıklama, paket) ve UI5 uygulama dizini.
pub fn remote(c: &Conn, tmp: &Path) -> Result<BspList, String> {
    let st = Staging::new(tmp)?;
    // İlk istek tek başına gider: şifre yanlışsa yalnızca bir kez denenmiş olur.
    let search = |q: &str| c.get_text(&format!("/sap/bc/adt/repository/informationsystem/search?operation=quickSearch&query={q}*&objectType=WAPA&maxResults={MAX}"), &st.0);
    let (code, xml) = search("Z")?;
    let mut found = parse_search(&xml);
    let mut full = found.len() >= MAX;
    if code == 200 {
        let y = parse_search(&search("Y")?.1);
        full |= y.len() >= MAX;
        found.extend(y);
    }
    let (icode, body) = c.get_text(&format!("/sap/bc/ui5_ui5/ui2/app_index/search?fields=sap.app/id,sap.app/title,repoName&sap-language={}", c.lang), &st.0)?;
    let index = if icode == 200 { parse_index(&body) } else { None };
    if code != 200 && index.is_none() {
        return Err(format!("Uygulama listesi alınamadı (arama: HTTP {code}, UI5 dizini: HTTP {icode}). BSP adını elle yazarak indirebilirsiniz."));
    }
    let mut notes = vec![];
    if code != 200 {
        notes.push(format!("ADT araması yanıt vermedi (HTTP {code}); paketler gösterilemiyor."));
    }
    if index.is_none() {
        notes.push("UI5 uygulama dizini okunamadı; listede UI5 olmayan BSP'ler de olabilir.".into());
    }
    if full {
        notes.push(format!("Yalnızca ilk {MAX} kayıt gösteriliyor."));
    }
    let known = index.is_some();
    let index = index.unwrap_or_default();
    let names: std::collections::BTreeSet<String> = found.keys().chain(index.keys()).cloned().collect();
    let mut liste: Vec<Bsp> = names.into_iter().map(|ad| {
        let (text, paket) = found.get(&ad).cloned().unwrap_or_default();
        let t = index.get(&ad);
        let aciklama = if text.is_empty() { t.cloned().unwrap_or_default() } else { text };
        Bsp { ui5: !known || t.is_some(), ad, aciklama, paket }
    }).collect();
    liste.sort_by_key(|b| !b.ui5);
    Ok(BspList { liste, uyari: notes.join(" ") })
}

// ---------- İndirme ----------

/// `\uXXXX` kaçışlarını çözer (ui5 build Türkçe karakterleri kaçışlar). ASCII kaçışlar olduğu gibi kalır.
fn unescape_properties(s: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\u") {
        units.extend(rest[..i].encode_utf16());
        match rest.get(i + 2..i + 6).and_then(|h| u16::from_str_radix(h, 16).ok()).filter(|u| *u >= 0x80) {
            Some(u) => {
                units.push(u);
                rest = &rest[i + 6..];
            }
            None => {
                units.extend("\\u".encode_utf16());
                rest = &rest[i + 2..];
            }
        }
    }
    units.extend(rest.encode_utf16());
    String::from_utf16_lossy(&units)
}

/// Sunucudan gelen dosya yolu müşteri klasörünün dışına çıkmasın.
fn safe_path(p: &str) -> bool {
    p.split('/').all(|s| {
        !s.is_empty() && !s.ends_with(['.', ' ']) && !s.contains(['\\', ':', '*', '?', '"', '<', '>', '|']) && !s.chars().any(char::is_control)
    })
}

/// (kaydedilecek ad, indirilecek ad). Derlenmiş paketler atlanır, `.js` için okunabilir `-dbg` sürümü alınır.
fn wanted(names: &[String]) -> Vec<(String, String)> {
    let all: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut out: Vec<_> = names.iter().filter_map(|f| {
        let (dir, base) = f.rsplit_once('/').map_or(("", f.as_str()), |(d, b)| (d, b));
        if f.starts_with('/') || !f.contains('.') || base == "sap-ui-cachebuster-info.json" || base.ends_with(".map") || base.contains("-dbg.") || base.ends_with("-preload.js") {
            return None;
        }
        let dbg = base.split_once('.').filter(|_| base.ends_with(".js")).map(|(a, b)| {
            if dir.is_empty() { format!("{a}-dbg.{b}") } else { format!("{dir}/{a}-dbg.{b}") }
        }).filter(|d| all.contains(d.as_str()));
        Some((f.clone(), dbg.unwrap_or_else(|| f.clone())))
    }).collect();
    out.sort();
    out
}

pub struct Download<'a> {
    pub bsp: &'a str,
    pub klasor: &'a str,
    pub aciklama: &'a str,
    pub paket: &'a str,
}

/// BSP uygulamasını `<müşteri>\<klasör>\webapp` altına indirir ve proje dosyalarını ekler. Dosya sayısını döndürür.
pub fn download(dir: &Path, c: &Conn, d: &Download) -> Result<usize, String> {
    let bsp = d.bsp.trim().to_uppercase();
    if !bsp_ok(&bsp) {
        return Err("BSP adı geçersiz: Z veya Y ile başlamalı.".into());
    }
    let target = check_folder(dir, d.klasor)?;
    let st = Staging::new(dir)?;
    let base = format!("/sap/bc/ui5_ui5/sap/{}", bsp.to_lowercase());
    let (code, text) = c.get_text(&format!("{base}/sap-ui-cachebuster-info.json"), &st.0)?;
    if code != 200 {
        return Err(format!("{bsp}: dosya listesi alınamadı (HTTP {code})."));
    }
    let info: Value = serde_json::from_str(&text).map_err(|_| format!("{bsp}: dosya listesi okunamadı; SAP giriş sayfası dönmüş olabilir."))?;
    let names: Vec<String> = info.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect();
    let files = wanted(&names);
    if let Some((bad, _)) = files.iter().find(|(f, _)| !safe_path(f)) {
        return Err(format!("{bsp}: geçersiz dosya yolu: {bad}"));
    }
    if !files.iter().any(|(f, _)| f == "manifest.json") {
        return Err(format!("{bsp}: manifest.json yok; UI5 uygulaması değil veya çok eski."));
    }
    let raw = st.0.join("ham");
    fs::create_dir_all(&raw).map_err(|e| e.to_string())?;
    let urls: Vec<String> = files.iter().map(|(_, src)| format!("{base}/{}", src.split('/').map(encode).collect::<Vec<_>>().join("/"))).collect();
    let codes = c.get(&urls, &raw)?;
    if let Some(i) = codes.iter().position(|c| *c != 200) {
        return Err(format!("{bsp}: {} indirilemedi (HTTP {}). Hiçbir dosya eklenmedi.", files[i].0, codes[i]));
    }
    let app = st.0.join("a");
    let webapp = app.join("webapp");
    for (i, (f, _)) in files.iter().enumerate() {
        let to = webapp.join(f.replace('/', "\\"));
        let err = |e: std::io::Error| format!("{f} yazılamadı: {e}");
        fs::create_dir_all(to.parent().unwrap_or(&webapp)).map_err(err)?;
        // Boş dosyada curl çıktı oluşturmayabilir.
        let body = fs::read(raw.join(i.to_string())).unwrap_or_default();
        match String::from_utf8(body) {
            Ok(t) if f.ends_with(".properties") => fs::write(&to, unescape_properties(&t)),
            Ok(t) => fs::write(&to, t),
            Err(e) => fs::write(&to, e.into_bytes()),
        }.map_err(err)?;
    }
    project_files(&app, c, &bsp, d)?;
    st.finish("a", &target)?;
    write_table(dir)?;
    Ok(files.len())
}

const GITIGNORE: &str = "node_modules/\ndist/\n.scp/\n.env\nMakefile*.mta\nmta_archives\nmta-*\nresources\narchive.zip\n.*_mta_build_tmp\n";

/// package.json, ui5*.yaml ve .gitignore. Request boş kalır, şifre yazılmaz.
fn project_files(app: &Path, c: &Conn, bsp: &str, d: &Download) -> Result<(), String> {
    let webapp = app.join("webapp");
    let m = dosya::read_text(&webapp.join("manifest.json")).and_then(|t| dosya::parse_jsonc(&t)).ok_or_else(|| format!("{bsp}: manifest.json okunamadı."))?;
    let id = m["sap.app"]["id"].as_str().filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)))
        .ok_or_else(|| format!("{bsp}: manifest.json içinde geçerli sap.app/id yok."))?;
    let deps = &m["sap.ui5"]["dependencies"];
    let min = deps["minUI5Version"].as_str().or_else(|| deps["minUI5Version"][0].as_str()).unwrap_or("");
    let parts: Vec<u32> = min.split('.').filter_map(|p| p.parse().ok()).collect();
    let version = (parts.len() == 3).then_some(min);
    // JSON metni aynı zamanda geçerli YAML metnidir.
    let q = |s: &str| Value::from(s).to_string();

    let query = format!("sap-client={}&sap-language={}&sap-ui-xx-viewCache=false", encode(&c.client), c.lang);
    let flp = webapp.join("test").join("flpSandbox.html").is_file();
    let index = webapp.join("index.html").is_file();
    let start = if flp { format!("test/flpSandbox.html?{query}#app-tile") } else if index { format!("index.html?{query}") } else { format!("test/flp.html?{query}#app-preview") };
    let mut scripts = json!({ "start": format!("fiori run --open \"{start}\"") });
    if version.is_some() {
        scripts["start-local"] = format!("fiori run --config ./ui5-local.yaml --open \"{start}\"").into();
    }
    scripts["build"] = "ui5 build -a --clean-dest --include-task=generateCachebusterInfo".into();
    scripts["deploy"] = "npm run build && fiori deploy --config ui5-deploy.yaml && rimraf archive.zip".into();
    scripts["deploy-test"] = "npm run build && fiori deploy --config ui5-deploy.yaml --testMode true".into();
    let package = json!({
        "name": id.to_lowercase(), "version": "0.0.1", "private": true, "sapuxLayer": "CUSTOMER_BASE", "description": d.aciklama,
        "keywords": ["ui5", "openui5", "sapui5"], "main": "webapp/index.html", "scripts": scripts,
        "devDependencies": { "@sap/ux-ui5-tooling": "^1.28.0", "@ui5/cli": "^4.1.0", "rimraf": "^6.1.3" }
    });

    let head = format!("specVersion: \"4.0\"\nmetadata:\n  name: {id}\ntype: application\n");
    let (url, client, insecure) = (q(&c.url), q(&c.client), c.insecure);
    let server = |cdn: bool| {
        let ui5 = if cdn {
            let v = version.map(|v| format!("          version: {v}\n")).unwrap_or_default();
            format!("        ui5:\n          path:\n            - /resources\n            - /test-resources\n          url: https://ui5.sap.com\n{v}")
        } else { String::new() };
        format!("server:\n  customMiddleware:\n    - name: fiori-tools-proxy\n      afterMiddleware: compression\n      configuration:\n        ignoreCertError: {insecure}\n        backend:\n          - path: /sap\n            url: {url}\n            client: {client}\n{ui5}    - name: fiori-tools-appreload\n      afterMiddleware: compression\n      configuration:\n        port: 35729\n        path: webapp\n        delay: 300\n    - name: fiori-tools-preview\n      afterMiddleware: fiori-tools-appreload\n      configuration:\n        component: {id}\n")
    };
    let mut out = vec![
        ("package.json", serde_json::to_string_pretty(&package).unwrap_or_default() + "\n"),
        ("ui5.yaml", format!("{head}{}", server(true))),
        ("ui5-deploy.yaml", format!("# yaml-language-server: $schema=https://sap.github.io/ui5-tooling/schema/ui5.yaml.json\n\n{head}builder:\n  resources:\n    excludes:\n      - /test/**\n      - /localService/**\n  customTasks:\n    - name: deploy-to-abap\n      afterTask: generateCachebusterInfo\n      configuration:\n        ignoreCertError: {insecure}\n        target:\n          url: {url}\n          client: {client}\n        app:\n          name: {bsp}\n          description: {}\n          package: {}\n          transport: \"\" # deploy ederken girilir\n        exclude:\n          - /test/\n", q(d.aciklama), q(d.paket))),
        (".gitignore", GITIGNORE.to_string()),
    ];
    if let Some(v) = version {
        let mut libs: Vec<String> = deps["libs"].as_object().into_iter().flatten().map(|(k, _)| k.clone())
            .filter(|k| (k.starts_with("sap.") && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')) && !k.starts_with("sap.ui.core.")).collect();
        for l in ["sap.m", "sap.ui.core", "sap.ushell", if parts[1] >= 65 { "themelib_sap_fiori_3" } else { "themelib_sap_belize" }] {
            if !libs.iter().any(|x| x == l) {
                libs.push(l.into());
            }
        }
        let libs: String = libs.iter().map(|l| format!("    - name: {l}\n")).collect();
        out.push(("ui5-local.yaml", format!("{head}framework:\n  name: SAPUI5\n  version: {v}\n  libraries:\n{libs}{}", server(false))));
    }
    for (f, t) in out {
        fs::write(app.join(f), t).map_err(|e| format!("{f} yazılamadı: {e}"))?;
    }
    Ok(())
}

// ---------- Uygulama tablosu ----------

const MARK: &str = "<!-- AUTO:UYGULAMALAR:START";

fn table(apps: &[App]) -> String {
    let cell = |s: &str| if s.is_empty() { "—".to_string() } else { format!("`{}`", s.replace(['|', '`', '\n'], " ")) };
    let mut t = String::from("| Klasör | App ID | OData servisi | BSP | Paket |\n|---|---|---|---|---|");
    for a in apps {
        let s = if a.servisler.is_empty() { "—".into() } else { a.servisler.iter().map(|s| cell(s)).collect::<Vec<_>>().join(", ") };
        t += &format!("\n| `{}/` | {} | {s} | {} | {} |", a.klasor, cell(&a.app_id), cell(&a.bsp), cell(&a.paket));
    }
    let mut shared: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for a in apps {
        for s in &a.servisler {
            shared.entry(s).or_default().push(&a.klasor);
        }
    }
    shared.retain(|_, l| l.len() > 1);
    if !shared.is_empty() {
        t += "\n\n**Paylaşılan servisler**: servis değişikliği bu uygulamaların hepsini etkiler:";
        t += &shared.iter().map(|(s, l)| format!("\n- {}: {}", cell(s), l.join(", "))).collect::<String>();
    }
    t
}

fn insert_table(md: &str, apps: &[App], details: bool) -> String {
    let mut body = if apps.is_empty() { "_Uygulama yok (webapp\\manifest.json içeren alt klasör bulunamadı)._".into() } else { table(apps) };
    if details && !apps.is_empty() {
        body += "\n\n**Ayrıntı** (script → backend, deploy hedefi, eski dosyalar): `.ai-state/apps/<klasör>.md`; yalnızca üzerinde çalışılan uygulamanın dosyası okunur.";
    }
    md::keep_eol(md, |t| md::put_auto(t, "UYGULAMALAR", "Uygulamalar", &body))
}

/// Uygulama tablosunu AGENTS.md'ye (yoksa CLAUDE.md'ye) yazar; ikisi de yoksa bir şey yapmaz. Tablo zaten birindeyse orada kalır.
pub fn write_table(dir: &Path) -> Result<(), String> {
    let apps = list(dir);
    // `.ai-state` ajan kitiyle kurulan müşteride vardır.
    let details = dir.join(".ai-state").is_dir();
    if details {
        detay::write(dir, &apps)?;
    }
    let has = |f: &str| fs::read_to_string(dir.join(f)).is_ok_and(|t| t.contains(MARK));
    let order = if !has("AGENTS.md") && has("CLAUDE.md") { ["CLAUDE.md", "AGENTS.md"] } else { ["AGENTS.md", "CLAUDE.md"] };
    for f in order {
        let p = dir.join(f);
        if let Ok(old) = fs::read_to_string(&p) {
            let new = insert_table(&old, &apps, details);
            return if new == old { Ok(()) } else { dosya::write_safe(&p, &new).map_err(|e| format!("Uygulama eklendi ama {f} güncellenemedi: {e}")) };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const END: &str = "<!-- AUTO:UYGULAMALAR:END -->";

    /// Elle: gerçek bir sistemin yanıt biçimlerini gösterir (KOKPIT_URL, KOKPIT_CLIENT, KOKPIT_KASA).
    #[test]
    #[ignore]
    fn gercek_sistem_yanitlari() {
        let v = |n: &str| std::env::var(n).unwrap();
        let mut s = crate::musteri::tests::baglanti(&v("KOKPIT_URL"), &v("KOKPIT_CLIENT"), &v("KOKPIT_KASA"));
        s.insecure = true;
        let d = crate::dosya::tests::Gecici::new("yanit");
        let sql = "/sap/bc/adt/datapreview/freestyle?rowNumber=20";
        let items = [("/sap/bc/adt/core/http/systeminformation", None), ("/sap/bc/adt/system/information", None), ("/sap/bc/adt/system/components", None),
            ("/sap/public/bc/ui5_ui5/bootstrap_info.json", None), ("/sap/public/bc/ui5_ui5/resources/sap-ui-version.json", None),
            ("/sap/public/bc/ui5_ui5/1/resources/sap-ui-version.json", None),
            (sql, Some("SELECT mandt, mtext, cccategory, cccoractiv, ccnocliind FROM t000")), (sql, Some("SELECT spras FROM t002c WHERE lainst = 'X'"))];
        for (i, (c, b)) in connect(&s).unwrap().read_all(&items, &d.0).unwrap().into_iter().enumerate() {
            println!("=== {} {c} ({} bayt)\n{}", items[i].0, b.len(), b.chars().take(9000).collect::<String>());
        }
    }
    use crate::dosya::tests::Gecici;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Yanitlar = Vec<(&'static str, u16, Vec<u8>)>;

    /// Yolun başına göre yanıt veren sahte SAP. Gelen istekleri kaydeder.
    fn sahte_sap(yanitlar: Yanitlar) -> (Conn, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![]));
        let (kayit, y) = (log.clone(), Arc::new(yanitlar));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (kayit, y) = (kayit.clone(), y.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let (mut ilk, mut yetki) = (String::new(), false);
                    let _ = r.read_line(&mut ilk);
                    let mut h = String::new();
                    while r.read_line(&mut h).is_ok_and(|n| n > 2) {
                        // "ALI:p\"w\\ş" -> Basic
                        yetki |= h.trim() == "Authorization: Basic QUxJOnAid1zFnw==";
                        h.clear();
                    }
                    let yol = ilk.split(' ').nth(1).unwrap_or("").to_string();
                    kayit.lock().unwrap().push(yol.clone());
                    let (kod, govde) = if !yetki { (401, vec![]) } else {
                        y.iter().find(|(p, _, _)| yol.split('?').next() == Some(*p)).map_or((404, vec![]), |(_, k, b)| (*k, b.clone()))
                    };
                    let mut s = s;
                    let _ = write!(s, "HTTP/1.1 {kod} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", govde.len());
                    let _ = s.write_all(&govde);
                });
            }
        });
        (Conn { url, client: "200".into(), lang: "TR".into(), user: "ALI".into(), password: "p\"w\\ş".into(), insecure: false, ca_file: String::new(), ca_pin: String::new() }, log)
    }

    const ARAMA: &str = "/sap/bc/adt/repository/informationsystem/search";
    const DIZIN: &str = "/sap/bc/ui5_ui5/ui2/app_index/search";
    const XML: &str = r#"<adtcore:objectReferences xmlns:adtcore="x"><adtcore:objectReference adtcore:type="WAPA/WO" adtcore:name="ZPP_PROCHU" adtcore:packageName="ZPP" adtcore:description="Ürün &amp; Paletleme"/><adtcore:objectReference adtcore:type="WAPA/WO" adtcore:name="ZESKI" adtcore:packageName="ZX"/></adtcore:objectReferences>"#;

    #[test]
    fn liste_iki_kaynagi_birlestirir() {
        let d = Gecici::new("liste");
        let idx = br#"{"results":[{"repoName":"ZPP_PROCHU","sap.app/title":"T"},{"repoName":"ZYENI","sap.app/title":"Yeni"},{"repoName":"UI5STD"}]}"#;
        let (c, _) = sahte_sap(vec![(ARAMA, 200, XML.into()), (DIZIN, 200, idx.to_vec())]);
        let r = remote(&c, &d.0).unwrap();
        let ad: Vec<_> = r.liste.iter().map(|b| (b.ad.as_str(), b.aciklama.as_str(), b.paket.as_str(), b.ui5)).collect();
        assert_eq!(ad, [("ZPP_PROCHU", "Ürün & Paletleme", "ZPP", true), ("ZYENI", "Yeni", "", true), ("ZESKI", "", "ZX", false)]);
        assert_eq!(r.uyari, "");
        let (c, _) = sahte_sap(vec![(ARAMA, 200, XML.into())]);
        let r = remote(&c, &d.0).unwrap();
        assert!(r.liste.len() == 2 && r.liste.iter().all(|b| b.ui5) && r.uyari.contains("UI5 olmayan"));
        let (c, _) = sahte_sap(vec![]);
        assert!(remote(&c, &d.0).unwrap_err().contains("404"));
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 0);
    }

    #[test]
    fn yanlis_sifre_tek_kez_denenir() {
        let d = Gecici::new("sifre");
        let (mut c, log) = sahte_sap(vec![]);
        c.password = "yanlis".into();
        assert!(remote(&c, &d.0).unwrap_err().contains("401"));
        assert_eq!(log.lock().unwrap().len(), 1);
        assert!(download(&d.0, &c, &Download { bsp: "ZA", klasor: "a", aciklama: "", paket: "" }).unwrap_err().contains("401"));
        assert_eq!(log.lock().unwrap().len(), 2);
    }

    const B: &str = "/sap/bc/ui5_ui5/sap/zpp_prochu/";

    fn uygulama(liste: &str) -> Yanitlar {
        let yol = |s: &str| -> &'static str { Box::leak(format!("{B}{s}").into_boxed_str()) };
        let manifest = r#"{"sap.app":{"id":"com.x.Palet","title":"{{t}}","dataSources":{"m":{"uri":"/sap/opu/odata/sap/ZPP_SRV/"},"a":{"uri":"annotations.xml"}}},"sap.ui5":{"dependencies":{"minUI5Version":"1.79.0","libs":{"sap.f":{},"sap.m":{}}}}}"#;
        vec![
            (yol("sap-ui-cachebuster-info.json"), 200, liste.into()),
            (yol("manifest.json"), 200, manifest.into()),
            (yol("Component-dbg.js"), 200, b"okunur".to_vec()),
            (yol("Component.js"), 200, b"kucuk".to_vec()),
            (yol("i18n/i18n.properties"), 200, b"t=\\u00DCr\\u00FCn\nk=\\u003d".to_vec()),
            (yol("img/a%20b.png"), 200, vec![0x89, 0xff, 0, 1]),
            (yol("index.html"), 200, b"<html>".to_vec()),
        ]
    }

    const LISTE: &str = r#"{"manifest.json":"1","Component.js":"1","Component-dbg.js":"1","Component-preload.js":"1","Component.js.map":"1","i18n/i18n.properties":"1","img/a b.png":"1","index.html":"1"}"#;
    const IST: Download = Download { bsp: "zpp_prochu", klasor: "palet", aciklama: "Ürün: \"Palet\"", paket: "ZPP" };

    #[test]
    fn indirme_webapp_ve_proje_dosyalarini_kurar() {
        let d = Gecici::new("indir");
        fs::write(d.0.join("CLAUDE.md"), "# A\r\n").unwrap();
        let (c, log) = sahte_sap(uygulama(LISTE));
        assert_eq!(download(&d.0, &c, &IST).unwrap(), 5);
        let a = d.0.join("palet");
        let oku = |f: &str| fs::read_to_string(a.join(f)).unwrap();
        assert_eq!(oku("webapp/Component.js"), "okunur");
        assert_eq!(oku("webapp/i18n/i18n.properties"), "t=Ürün\nk=\\u003d");
        assert_eq!(fs::read(a.join("webapp/img/a b.png")).unwrap(), [0x89, 0xff, 0, 1]);
        assert!(!a.join("webapp/Component-preload.js").exists() && !a.join("webapp/Component-dbg.js").exists());
        assert!(log.lock().unwrap().iter().all(|y| y.ends_with("?sap-client=200")));

        let p: Value = serde_json::from_str(&oku("package.json")).unwrap();
        assert!(p["scripts"]["start"].as_str().unwrap().contains("index.html?sap-client=200"));
        assert_eq!(p["name"], "com.x.palet");
        assert_eq!(deploy_info(&oku("ui5-deploy.yaml")), ("ZPP_PROCHU".into(), "ZPP".into()));
        assert!(oku("ui5-deploy.yaml").contains(r#"description: "Ürün: \"Palet\"""#) && oku("ui5-deploy.yaml").contains("transport: \"\""));
        assert!(oku("ui5-local.yaml").contains("version: 1.79.0") && oku(".gitignore").contains(".env"));
        for f in ["package.json", "ui5.yaml", "ui5-deploy.yaml", "ui5-local.yaml"] {
            assert!(!oku(f).contains("ALI") && !oku(f).contains("p\"w"), "{f}");
        }
        assert_eq!(list(&d.0)[0].baslik, "Ürün");
        let md = fs::read_to_string(d.0.join("CLAUDE.md")).unwrap();
        assert!(md.starts_with("# A\r\n") && md.contains("| `palet/` | `com.x.Palet` | `ZPP_SRV` | `ZPP_PROCHU` | `ZPP` |"), "{md}");

        // Var olanın üzerine yazılmaz.
        assert!(download(&d.0, &c, &IST).unwrap_err().contains("zaten var"));
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 2);
    }

    #[test]
    fn yarim_veya_tehlikeli_indirme_iz_birakmaz() {
        let d = Gecici::new("yarim");
        for (liste, hata) in [
            (r#"{"manifest.json":"1","yok.js":"1"}"#, "yok.js indirilemedi"),
            (r#"{"manifest.json":"1","../../x.js":"1"}"#, "geçersiz dosya yolu"),
            (r#"{"manifest.json":"1","a/c:\\x.js":"1"}"#, "geçersiz dosya yolu"),
            (r#"{"a.js":"1"}"#, "manifest.json yok"),
            ("<html>", "giriş sayfası"),
        ] {
            let (c, _) = sahte_sap(uygulama(liste));
            let e = download(&d.0, &c, &IST).unwrap_err();
            assert!(e.contains(hata), "{e}");
        }
        let (c, _) = sahte_sap(vec![]);
        for k in ["..", "a/b", "", ".gizli", "con", "a b"] {
            assert!(download(&d.0, &c, &Download { klasor: k, ..IST }).unwrap_err().contains("Klasör adı"), "{k}");
        }
        assert!(download(&d.0, &c, &Download { bsp: "UI5STD", ..IST }).is_err());
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 0);
    }

    #[test]
    fn klasorden_kopya_sifre_ve_paketleri_almaz() {
        let d = Gecici::new("kopya");
        let (kok, m) = (d.0.join("Kaynak"), d.0.join("M"));
        for (f, t) in [("u1/webapp/manifest.json", "{}"), ("u1/webapp/dist/x.js", "x"), ("u1/.git/HEAD", "h"), ("u1/.env", "P=1"), ("u1/node_modules/a/b.js", "x"), ("u1/dist/a.js", "x"), ("bos/x.txt", "x")] {
            let p = kok.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        }
        fs::create_dir_all(&m).unwrap();
        fs::write(m.join("AGENTS.md"), format!("# A\n\n## Uygulamalar\n\n{MARK} - setup -->\neski\n{END}\n\n## Son\n")).unwrap();
        let l = candidates(&format!("\"{}\"", kok.display())).unwrap();
        assert_eq!((l.len(), l[0].klasor.as_str()), (1, "u1"));
        assert_eq!(candidates(&l[0].yol).unwrap(), l);
        assert!(copy(&m, &l[0].yol, "u1").unwrap().contains(".env"));
        let u = m.join("u1");
        assert!(u.join(".git/HEAD").is_file() && u.join("webapp/dist/x.js").is_file());
        assert!(!u.join(".env").exists() && !u.join("node_modules").exists() && !u.join("dist").exists());
        assert!(kok.join("u1/.env").is_file());
        let md = fs::read_to_string(m.join("AGENTS.md")).unwrap();
        assert!(!md.contains("eski") && md.contains("| `u1/` |") && md.ends_with(&format!("{END}\n\n## Son\n")));
        assert!(copy(&m, &l[0].yol, "u1").is_err());
        assert!(copy(&m, &u.to_string_lossy(), "u2").unwrap_err().contains("zaten bu müşteri"));
        assert!(candidates(&kok.join("bos").to_string_lossy()).is_err() && candidates("x").is_err());
    }
}
