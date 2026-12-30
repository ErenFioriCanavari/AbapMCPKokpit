//! sap-adt sunucusuyla bağlanan müşteriler: `<müşteri>\.sap-adt\config.json` yönetimi ve vsp'den geçiş.
//! Müşteri başına tek MCP sunucusu vardır; sistemleri config.json'dadır. Şifreyi vsp-baslat.exe kasadan verir.

use crate::{arsiv, bilgi, dosya, esitle, kit, kurulum, musteri};
use crate::sistem::DEFAULT_LANGUAGE;
use musteri::{Customer, Problem, System, Vault};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// .mcp.json'daki sunucu adı; araçlar `mcp__sap-adt__...` olur.
pub const SERVER: &str = "sap-adt";
pub const SERVER_FILE: &str = "sap-adt-mcp.mjs";
pub const LAUNCHER: &str = "sap-adt";
/// AGENTS.md bağlantı tablosundaki satır: `100 / TR`.
pub const CLIENT_ROW: &str = "Client / dil";
const NODE_MIN: (u32, u32) = (22, 19);

/// Geçişte CLAUDE.md'nin sonuna eklenen bölüm. Ajan kiti kurulunca yerini kitin bölümleri alır.
pub const APPROVAL: &str = "## Yazma onayı (sap-adt sunucusu)\n\
    - Bağlantı: MCP sunucusu `sap-adt`; sistemleri `.sap-adt/config.json`, sistem bilgisi `AGENTS.md` dosyasındadır.\n\
    - Onay her işlem için değil, iş başında bir kez `set_work_plan` ile alınır: nesne listesi ve transport. Listede olmayan nesne yeni onay ister.\n\
    - Kod yazmadan önce `get_rules` ile geçerli kurallar okunur.\n";

/// Açılsa bile her kullanımda sorulacak araçlar: iş planı onayı, request ve debug.
const ASK: [&str; 14] = [
    "set_work_plan", "adt_create_transport", "adt_release_transport", "adt_debug_set_breakpoint", "adt_debug_delete_breakpoint",
    "adt_debug_listen", "adt_debug_stack", "adt_debug_variables", "adt_debug_stop", "adt_debug_step", "adt_debug_goto_stack",
    "adt_debug_set_variable", "adt_debug_set_watchpoint", "adt_debug_delete_watchpoint",
];

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join(".sap-adt").join("config.json")
}

pub fn is_launcher(command: &str, args: &[String]) -> bool {
    command.to_lowercase().ends_with("vsp-baslat.exe") && args.first().is_some_and(|a| a == "--sap-adt")
}

/// config.json metnini okur. Şifresi `env:` ile verilmeyen dosya kabul edilmez.
pub fn parse(text: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("config.json geçerli JSON değil: {e}"))?;
    let systems = v["systems"].as_object().filter(|m| !m.is_empty()).ok_or("config.json içinde sistem yok.")?;
    if let Some((n, _)) = systems.iter().find(|(_, s)| !s["password"].as_str().is_some_and(|p| p.starts_with("env:"))) {
        return Err(format!("config.json: {n} için şifre env: ile verilmemiş. Dosyaya şifre yazılmaz."));
    }
    Ok(v)
}

fn load(dir: &Path) -> Result<Value, String> {
    parse(&dosya::read_text(&config_path(dir)).ok_or("config.json okunamadı.")?)
}

/// Müşterinin config.json'daki sistemleri. Tek sistemi ilgilendiren hatalar `problems` listesine yazılır.
pub fn systems(dir: &Path, customer: &str, vault: &Vault, problems: &mut Vec<Problem>) -> Result<Vec<System>, String> {
    let config = load(dir)?;
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let packages: Vec<String> = config["packages"]["allow"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
    let main = config["defaultSystem"].as_str().unwrap_or("");
    Ok(config["systems"].as_object().into_iter().flatten().map(|(name, s)| {
        let target = kasa::target(customer, name);
        let saved = vault.user(&target);
        let user = text(&s["user"]);
        if saved.as_ref().is_some_and(|u| !u.eq_ignore_ascii_case(&user)) {
            problems.push(Problem::fix(format!("{name}: kasadaki kullanıcı config.json'dakiyle aynı değil. \"Şifreyi değiştir\" ile düzeltin."), "sifre").on(name));
        }
        let ca = text(&s["caFile"]);
        if !ca.is_empty() && !Path::new(&ca).is_file() {
            problems.push(Problem::fix(format!("{name}: sertifika dosyası bulunamadı: {ca}"), "sertifika").on(name));
        }
        System {
            name: name.clone(),
            url: text(&s["host"]),
            client: text(&s["client"]),
            dil: text(&s["language"]).to_uppercase(),
            sid: String::new(),
            user,
            user_locked: false,
            read_only: config["readOnly"] == true || s["readOnly"] != false,
            // Yalnızca ana (geliştirme) sistem yazılabilir yapılabilir.
            read_only_source: if name == main { "config".into() } else { "flag".into() },
            insecure: false,
            transportable: true,
            packages: packages.clone(),
            cred_saved: saved.is_some(),
            cred_user: saved.unwrap_or_default(),
            cred_target: Some(target),
            plain_password: false,
            launcher: LAUNCHER.into(),
            live: false,
            ca_file: ca,
            ca_pin: text(&s["caPin"]),
            bilgi: None,
            giris_red: false,
        }
    }).collect())
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    dosya::write_safe(path, text).map_err(|e| format!("{} yazılamadı: {e}", path.file_name().unwrap_or_default().to_string_lossy()))
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default() + "\n"
}

/// config.json'ı değiştirir (önce yedek alır).
fn edit(mcp_dir: &Path, kokpit_dir: &Path, id: &str, change: impl FnOnce(&mut Value) -> Result<(), String>) -> Result<(), String> {
    let dir = mcp_dir.join(id);
    let old = load(&dir)?;
    let mut new = old.clone();
    change(&mut new)?;
    if new == old {
        return Ok(());
    }
    let path = config_path(&dir);
    dosya::backup(kokpit_dir, id, &path)?;
    write(&path, &pretty(&new))
}

fn is_main(config: &Value, system: &str) -> bool {
    config["defaultSystem"] == system
}

pub fn set_packages(mcp_dir: &Path, kokpit_dir: &Path, id: &str, packages: &[String]) -> Result<(), String> {
    edit(mcp_dir, kokpit_dir, id, |c| {
        c["packages"] = json!({ "allow": packages });
        Ok(())
    })
}

pub fn set_read_only(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, value: bool) -> Result<(), String> {
    edit(mcp_dir, kokpit_dir, id, |c| {
        if !is_main(c, system) {
            return Err(format!("{system} salt okunurdur; yalnızca geliştirme sistemi yazılabilir yapılabilir."));
        }
        c["systems"][system]["readOnly"] = json!(value);
        Ok(())
    })
}

pub fn set_user(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, user: &str) -> Result<(), String> {
    edit(mcp_dir, kokpit_dir, id, |c| {
        c["systems"][system]["user"] = json!(user);
        Ok(())
    })
}

pub fn set_client(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, client: &str) -> Result<(), String> {
    let lang = load(&mcp_dir.join(id))?["systems"][system]["language"].as_str().unwrap_or(DEFAULT_LANGUAGE).to_uppercase();
    set_connection(mcp_dir, kokpit_dir, id, system, "client", client, CLIENT_ROW, &format!("{client} / {lang}"))
}

pub fn set_language(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, lang: &str) -> Result<(), String> {
    edit(mcp_dir, kokpit_dir, id, |c| {
        c["systems"][system]["language"] = json!(lang);
        Ok(())
    })
}

/// Sistemin dili; ayarında yazmıyorsa TR.
pub fn language_of(s: &System) -> &str {
    if s.dil.is_empty() { DEFAULT_LANGUAGE } else { &s.dil }
}

pub fn set_address(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, url: &str) -> Result<(), String> {
    set_connection(mcp_dir, kokpit_dir, id, system, "host", url, "ADT URL", url)
}

/// config.json alanını değiştirir; ana sistemse sunucunun karşılaştırdığı AGENTS.md satırını da.
#[allow(clippy::too_many_arguments)]
fn set_connection(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, key: &str, value: &str, label: &str, cell: &str) -> Result<(), String> {
    let (mut main, mut new_host) = (false, false);
    edit(mcp_dir, kokpit_dir, id, |c| {
        main = is_main(c, system);
        new_host = key == "host" && kit::host(c["systems"][system][key].as_str().unwrap_or("")) != kit::host(value);
        c["systems"][system][key] = json!(value);
        // Sabitlenen sertifika eski sunucunundu.
        if key == "host" && c["systems"][system]["caPin"].is_string() {
            unpin(&mut c["systems"][system], true);
        }
        Ok(())
    })?;
    let path = mcp_dir.join(id).join("AGENTS.md");
    let Some(text) = dosya::read_text(&path).filter(|_| main) else { return Ok(()) };
    let text = if new_host { esitle::moved(&text, false) } else { text };
    let new: String = text.split_inclusive('\n').map(|l| {
        let is_row = l.split('|').nth(1).is_some_and(|c| c.trim() == label);
        if is_row { format!("| {label} | {cell} |{}", if l.ends_with("\r\n") { "\r\n" } else { "\n" }) } else { l.to_string() }
    }).collect();
    if new == text && !new_host { Ok(()) } else { write(&path, &new) }
}

/// Boş verilirse kaldırılır (sunucu sertifikayı bilinen kök sertifikalarla doğrular).
pub fn set_ca(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, file: &str) -> Result<(), String> {
    let file = check_ca(file)?;
    musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    edit(mcp_dir, kokpit_dir, id, |c| {
        let s = &mut c["systems"][system];
        unpin(s, true);
        if !file.is_empty() {
            s["caFile"] = json!(file);
        }
        Ok(())
    })
}

fn unpin(s: &mut Value, file: bool) {
    if let Some(o) = s.as_object_mut() {
        o.shift_remove("caPin");
        if file {
            o.shift_remove("caFile");
        }
    }
}

/// Sunucudan alınan sertifika.
#[derive(Deserialize, Clone)]
pub struct Cert {
    pem: String,
    pin: String,
    ad: String,
    /// YYYY-MM-DD
    bitis: String,
}

impl Cert {
    fn text(&self) -> String {
        let date = self.bitis.split('-').rev().collect::<Vec<_>>().join(".");
        format!("{}, {date} tarihine kadar geçerli", if self.ad.is_empty() { "adsız" } else { &self.ad })
    }
}

/// Sunucunun sertifikası; genel olarak tanınıyorsa None. Yalnızca TLS bağlantısı kurulur, şifre gönderilmez.
fn fetch_cert(server: &Path, url: &str) -> Result<Option<Cert>, String> {
    let r = arsiv::call(server, server.parent().unwrap_or(Path::new(".")), &json!({ "islem": "sertifika", "url": url }))?;
    if let Some(e) = r["hata"].as_str() {
        return Err(e.into());
    }
    if r["guvenilir"] == true {
        return Ok(None);
    }
    let c: Cert = serde_json::from_value(r).map_err(|_| "Sunucunun sertifikası okunamadı.")?;
    // Özet curl ayarına, metin dosyaya girer.
    let ok = c.pin.len() == 44 && c.pin.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)) && c.pem.starts_with("-----BEGIN CERTIFICATE-----");
    if ok { Ok(Some(c)) } else { Err("Sunucunun sertifikası okunamadı.".into()) }
}

fn pem_path(dir: &Path, system: &str) -> PathBuf {
    let name: String = system.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    dir.join(".sap-adt").join(format!("sertifika-{name}.pem"))
}

/// Sunucunun sertifikasını alıp sabitler; kullanıcıya gösterilecek sonucu döndürür.
pub fn pin(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str) -> Result<String, String> {
    let s = musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    if s.launcher != LAUNCHER {
        return Err("Sertifika yalnızca sap-adt ile bağlanan sistemlerde saklanır.".into());
    }
    let cert = fetch_cert(&kurulum::program_dir(kokpit_dir).join(SERVER_FILE), &s.url)?;
    let file = pem_path(&mcp_dir.join(id), system);
    if let Some(c) = &cert {
        write(&file, &c.pem)?;
    }
    edit(mcp_dir, kokpit_dir, id, |v| {
        let s = &mut v["systems"][system];
        unpin(s, true);
        if let Some(c) = &cert {
            s["caFile"] = json!(file);
            s["caPin"] = json!(c.pin);
        }
        Ok(())
    })?;
    Ok(cert.map_or("Sertifika genel olarak tanınıyor; dosya gerekmiyor.".into(), |c| format!("Sertifika kaydedildi: {}.", c.text())))
}

/// Sertifikası olmayan sap-adt sisteminde sertifikayı almayı dener. Olmazsa bağlantı kurulurken açık hata çıkar.
pub fn pin_if_missing(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str) {
    let missing = musteri::find(mcp_dir, id).and_then(|c| musteri::find_system(&c, system))
        .is_ok_and(|s| s.launcher == LAUNCHER && !s.live && s.ca_file.is_empty() && s.url.starts_with("https://"));
    if missing {
        let _ = pin(mcp_dir, kokpit_dir, id, system);
    }
}

/// Sertifika dosyası: tam yol, PEM biçimi ve içinde özel anahtar olmaması.
fn check_ca(file: &str) -> Result<String, String> {
    let file = file.trim().trim_matches('"').to_string();
    if file.is_empty() {
        return Ok(file);
    }
    if !Path::new(&file).is_absolute() {
        return Err(r"Sertifika dosyasının tam yolunu yazın (ör. C:\Sertifika\sap.pem).".into());
    }
    let text = dosya::read_text(Path::new(&file)).ok_or("Sertifika dosyası bulunamadı veya metin biçiminde (PEM) değil.")?;
    if text.contains("PRIVATE KEY") {
        return Err("Bu dosyada özel anahtar var. Yalnızca sertifikayı (.pem) seçin.".into());
    }
    if !text.contains("BEGIN CERTIFICATE") {
        return Err("Dosya PEM biçiminde bir sertifika değil. Windows'ta \"Base-64 encoded X.509\" olarak dışa aktarın.".into());
    }
    Ok(file)
}

fn env_name(system: &str) -> String {
    let mid: String = system.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    format!("SAP_ADT_{mid}_PASSWORD")
}

fn system_entry(name: &str, url: &str, client: &str, user: &str, lang: &str, read_only: bool) -> Value {
    json!({
        "host": url, "client": client, "language": lang, "user": user,
        "password": format!("env:{}", env_name(name)), "readOnly": read_only,
    })
}

/// Geçmiş bir müşteriye salt okunur sistem ekler; sistemin adını döndürür.
#[allow(clippy::too_many_arguments)]
pub fn add_system(mcp_dir: &Path, kokpit_dir: &Path, id: &str, role: &str, url: &str, client: &str, user: &str, lang: &str) -> Result<String, String> {
    if role == "Prod" {
        return Err("Canlı sistem sap-adt sunucusuna eklenmez.".into());
    }
    let mut name = String::new();
    edit(mcp_dir, kokpit_dir, id, |c| {
        let systems = c["systems"].as_object_mut().ok_or("config.json içinde sistem yok.")?;
        let taken = |n: &str| systems.keys().any(|k| env_name(k) == env_name(n));
        name = format!("SAP-{role}");
        if taken(&name) {
            name = format!("SAP-{role}-{client}");
        }
        let base = name.clone();
        let mut n = 2;
        while taken(&name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        systems.insert(name.clone(), system_entry(&name, url, client, user, lang, true));
        Ok(())
    })?;
    Ok(name)
}

/// Sistemi config.json'dan çıkarır. Ana sistem silinmez: paketler ve AGENTS.md onu tanımlar.
pub fn remove_system(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str) -> Result<(), String> {
    edit(mcp_dir, kokpit_dir, id, |c| {
        if is_main(c, system) {
            return Err(format!("{system} bu müşterinin ana sistemi; tek başına silinemez. Adresini değiştirebilir veya müşteriyi silebilirsiniz."));
        }
        c["systems"].as_object_mut().ok_or("config.json içinde sistem yok.")?.shift_remove(system);
        Ok(())
    })
}

/// Kurulu Node.js sürümü yeterli mi?
pub fn check_node() -> Result<(), String> {
    let need = format!("Node.js {}.{} veya üstü gerekli", NODE_MIN.0, NODE_MIN.1);
    let text = node_version().ok_or_else(|| format!("{need}; bu bilgisayarda Node.js bulunamadı. nodejs.org adresinden kurun."))?;
    if node_ok(&text) { Ok(()) } else { Err(format!("{need}; kurulu sürüm: {text}.")) }
}

/// Kurulu Node.js'in sürümü (ör. "v22.19.0").
pub fn node_version() -> Option<String> {
    let out = Command::new("node").arg("--version").creation_flags(CREATE_NO_WINDOW).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn node_ok(version: &str) -> bool {
    let mut p = version.trim_start_matches('v').split('.').map(|x| x.parse::<u32>().ok());
    matches!((p.next().flatten(), p.next().flatten()), (Some(a), Some(b)) if (a, b) >= NODE_MIN)
}

/// `| etiket | değer |` satırının değerini değiştirir; satır yoksa None.
pub fn set_cell(text: &str, label: &str, value: &str) -> Option<String> {
    let mut done = false;
    let out = text.split_inclusive('\n').map(|l| {
        if done || l.trim_start().split('|').nth(1).is_none_or(|c| c.trim() != label) {
            return l.to_string();
        }
        done = true;
        format!("| {label} | {value} |{}", if l.ends_with("\r\n") { "\r\n" } else if l.ends_with('\n') { "\n" } else { "" })
    }).collect();
    done.then_some(out)
}

/// AGENTS.md'ye bağlantı tablosunu ekler. Tablo zaten varsa yerinde tamamlanır; başka bir sistemi gösteriyorsa durur.
fn agents_text(old: &str, id: &str, main: &System, sid: &str) -> Result<String, String> {
    const KEY: &str = "MCP bağlantı kimliği";
    let own = bilgi::without_block(old);
    if set_cell(&own, KEY, "").is_none() {
        let title = if old.is_empty() { format!("# {id}\n\n") } else { old.trim_end().to_string() + "\n\n" };
        return Ok(title + &agents_section(main, sid));
    }
    let host = |u: &str| bilgi::address(u);
    let conflict = |label: &str, was: &str, now: &str| Err(format!("AGENTS.md'de {label} {was} yazıyor, {} sisteminde {now}. Yeniden kur'a basın veya AGENTS.md'yi düzeltin, sonra yeniden deneyin.", main.name));
    let url = bilgi::cell(&own, "ADT URL");
    if !url.is_empty() && host(&url) != host(&main.url) {
        return conflict("ADT URL", &url, &main.url);
    }
    let client = bilgi::cell(&own, CLIENT_ROW);
    if !client.is_empty() && client.get(..3) != Some(main.client.as_str()) {
        return conflict("client", &client, &main.client);
    }
    let old_sid = bilgi::cell(&own, "SID");
    if !old_sid.is_empty() && !old_sid.eq_ignore_ascii_case(sid) {
        return conflict("SID", &old_sid, sid);
    }
    let mut text = old.to_string();
    let conn = Some(bilgi::cell(&own, KEY)).filter(|c| !c.is_empty()).unwrap_or(main.name.to_lowercase());
    // Eksik satırlar bağlantı kimliğinin altına eklenir.
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut rows = conn.clone();
    for (label, now, value) in [("SID", &old_sid, sid.to_string()), (CLIENT_ROW, &client, format!("{} / {}", main.client, language_of(main))), ("ADT URL", &url, main.url.clone())] {
        if now.is_empty() {
            match set_cell(&text, label, &value) {
                Some(t) => text = t,
                None => rows += &format!(" |{eol}| {label} | {value}"),
            }
        }
    }
    text = set_cell(&text, KEY, &rows).unwrap_or(text);
    Ok(set_cell(&text, "MCP sunucusu", &format!("`{SERVER}` (SAP Kokpit)")).unwrap_or(text))
}

#[derive(Deserialize)]
pub struct Migration {
    /// Geliştirme sisteminin SID'si; boşsa SAP'den okunan bilgi kullanılır.
    #[serde(default)]
    pub sid: String,
}

/// Yazılabilecek ana sistem: `.env`'deki, yoksa AGENTS.md'de tanımlı olan, yoksa adında Dev geçen, yoksa ilki.
pub fn main_system(dir: &Path, c: &Customer) -> Option<System> {
    let agents = bilgi::without_block(&dosya::read_text(&dir.join("AGENTS.md")).unwrap_or_default());
    let (url, client) = (bilgi::cell(&agents, "ADT URL"), bilgi::cell(&agents, CLIENT_ROW));
    let listed: Vec<&System> = c.systems.iter().filter(|s| !s.live).collect();
    let named = |s: &&&System| !url.is_empty() && bilgi::address(&s.url) == bilgi::address(&url) && client.starts_with(&s.client);
    listed.iter().find(|s| s.read_only_source == "env").or(listed.iter().find(named))
        .or(listed.iter().find(|s| s.name.to_lowercase().contains("dev"))).or(listed.first()).map(|s| (*s).clone())
}

pub fn agents_section(main: &System, sid: &str) -> String {
    format!(
        "## Sistem ve bağlantı\n\nsap-adt sunucusu yazmadan önce bağlandığı sistemi bu tabloyla karşılaştırır.\n\n\
         | Alan | Değer |\n|---|---|\n| MCP bağlantı kimliği | {} |\n| SID | {sid} |\n| {CLIENT_ROW} | {} / {} |\n| ADT URL | {} |\n\n\
         Platform kodu: `gui`\n",
        main.name.to_lowercase(), main.client, language_of(main), main.url
    )
}

/// `.claude\settings.local.json`: sunucuyu etkinleştirir, izinleri ekler; diğer ayarlar kalır.
fn merge_settings(v: &mut Value) {
    fn add(list: &mut Value, item: String) {
        if !list.is_array() {
            *list = json!([]);
        }
        if let Some(l) = list.as_array_mut().filter(|l| !l.iter().any(|x| x == item.as_str())) {
            l.push(json!(item));
        }
    }
    if !v.is_object() {
        *v = json!({});
    }
    add(&mut v["enabledMcpjsonServers"], SERVER.into());
    if !v["permissions"].is_object() {
        v["permissions"] = json!({});
    }
    let p = &mut v["permissions"];
    add(&mut p["allow"], format!("mcp__{SERVER}"));
    for t in ASK {
        add(&mut p["ask"], format!("mcp__{SERVER}__{t}"));
    }
    for f in ["**/_kokpit/ayarlar.json", "**/.sap-adt/config.json"] {
        add(&mut p["deny"], format!("Edit(//{f})"));
    }
}

/// Müşteriyi vsp'den sap-adt sunucusuna geçirir. Kullanıcıya gösterilecek notları döndürür.
/// `.mcp.json` en son yazılır: önceki bir adım başarısız olursa müşteri vsp ile çalışmaya devam eder.
/// Geri dönüş: Yedekler sayfasından eski `.mcp.json`.
pub fn migrate(mcp_dir: &Path, kokpit_dir: &Path, id: &str, req: &Migration) -> Result<Vec<String>, String> {
    let server = kurulum::program_dir(kokpit_dir).join(SERVER_FILE);
    migrate_with(mcp_dir, kokpit_dir, id, req, |url| fetch_cert(&server, url))
}

pub(crate) fn migrate_with(mcp_dir: &Path, kokpit_dir: &Path, id: &str, req: &Migration, cert: impl Fn(&str) -> Result<Option<Cert>, String>) -> Result<Vec<String>, String> {
    let c = musteri::find(mcp_dir, id)?;
    let dir = mcp_dir.join(id);
    let mut plan = plan(&dir, &c, req)?;
    let server = kurulum::program_dir(kokpit_dir).join(SERVER_FILE);
    if !server.is_file() {
        return Err(format!("{SERVER_FILE} kurulu değil."));
    }
    let mcp_path = dir.join(".mcp.json");
    let mut mcp: Value = dosya::read_text(&mcp_path).and_then(|t| serde_json::from_str(&t).ok())
        .ok_or(".mcp.json okunamadı veya yorum içeriyor; önce o düzeltilmeli.")?;
    let settings_path = dir.join(".claude").join("settings.local.json");
    let mut settings = match dosya::read_text(&settings_path) {
        Some(t) => serde_json::from_str(&t).map_err(|_| ".claude\\settings.local.json geçerli JSON değil; önce o düzeltilmeli.")?,
        None => json!({}),
    };
    let agents_path = dir.join("AGENTS.md");
    let agents = dosya::read_text(&agents_path).unwrap_or_default();
    if agents.is_empty() && agents_path.exists() {
        return Err("AGENTS.md okunamadı.".into());
    }
    let new_agents = agents_text(&agents, id, &plan.main, &plan.sid)?;
    let mut certs = vec![];
    for s in plan.moved.iter().filter(|s| s.url.to_lowercase().starts_with("https://")) {
        match cert(&s.url) {
            Ok(Some(c)) => {
                let file = pem_path(&dir, &s.name);
                plan.config["systems"][&s.name]["caFile"] = json!(file);
                plan.config["systems"][&s.name]["caPin"] = json!(c.pin);
                plan.notes.push(format!("{}: sunucunun sertifikası kaydedildi ({}). Sunucu bundan sonra başka bir sertifika gösterirse bağlanılmaz.", s.name, c.text()));
                certs.push((file, c.pem));
            }
            Ok(None) => {}
            Err(e) if s.name == plan.main.name => return Err(format!("{}: {e}", s.name)),
            Err(e) => plan.notes.push(format!("{}: sertifikası alınamadı ({e}) Bağlantılar sekmesinden sonra alabilirsiniz.", s.name)),
        }
    }

    let config = config_path(&dir);
    if config.exists() {
        dosya::backup(kokpit_dir, id, &config)?;
    }
    fs::create_dir_all(dir.join(".sap-adt")).and_then(|_| fs::create_dir_all(dir.join(".claude")))
        .map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    for (file, pem) in &certs {
        write(file, pem)?;
    }
    write(&config, &pretty(&plan.config))?;
    merge_settings(&mut settings);
    write(&settings_path, &pretty(&settings))?;

    for s in &plan.moved {
        let to = kasa::target(id, &s.name);
        if let Some(from) = s.cred_target.as_ref().filter(|t| **t != to) {
            if let Some(k) = kasa::read(from) {
                kasa::write(&to, &k.user, &k.password)?;
            }
        }
    }

    let path = |p: &Path| p.to_string_lossy().to_string();
    let servers = mcp["mcpServers"].as_object_mut().ok_or(".mcp.json içinde mcpServers yok.")?;
    for s in &plan.moved {
        servers.shift_remove(&s.name);
    }
    servers.insert(SERVER.into(), json!({
        "command": path(&kurulum::program_dir(kokpit_dir).join("vsp-baslat.exe")),
        "args": ["--sap-adt", id, path(&server), path(&config), path(&kokpit_dir.join("ayarlar.json"))],
    }));
    dosya::backup(kokpit_dir, id, &mcp_path)?;
    if !agents.is_empty() {
        dosya::backup(kokpit_dir, id, &agents_path)?;
    }
    let other = mcp["mcpServers"]["abap-remote-fs"].is_object();
    write(&agents_path, &new_agents)?;
    if let Err(e) = write(&mcp_path, &pretty(&mcp)) {
        // Tablo kalırsa yeniden deneme reddedilirdi.
        let _ = if agents.is_empty() { fs::remove_file(&agents_path).map_err(|e| e.to_string()) } else { write(&agents_path, &agents) };
        return Err(e);
    }

    let mut notes = plan.notes;
    if other {
        notes.push("VS Code eklentisinin bağlantısı (abap-remote-fs) olduğu gibi duruyor. Ayarlar'daki kurallar onunla yapılan yazmalarda uygulanmaz.".into());
    }
    let rules = dir.join("CLAUDE.md");
    if let Some(md) = dosya::read_text(&rules).filter(|t| !t.contains("set_work_plan")) {
        let new = md.trim_end().to_string() + "\n\n" + APPROVAL;
        if write(&rules, &new).is_err() {
            notes.push("CLAUDE.md güncellenemedi; yazma onayı bölümünü elle ekleyin.".into());
        }
    }
    Ok(notes)
}

struct Plan {
    config: Value,
    main: System,
    moved: Vec<System>,
    sid: String,
    notes: Vec<String>,
}

fn plan(dir: &Path, c: &Customer, req: &Migration) -> Result<Plan, String> {
    if c.systems.iter().any(|s| s.launcher == LAUNCHER) {
        return Err(format!("{} zaten sap-adt sunucusunu kullanıyor.", c.id));
    }
    if c.cloud.is_some() || c.systems.is_empty() {
        return Err("Yalnızca vsp ile bağlanan on-premise müşteriler geçirilebilir.".into());
    }
    if musteri::is_rfc(c) {
        return Err(format!("{} ADT'siz (SOAP-RFC) bir müşteri; sap-adt ile çalışmaz.", c.id));
    }
    let main = main_system(dir, c).ok_or("Geçirilecek geliştirme veya test sistemi yok.")?;
    if let Some(i) = main.bilgi.as_ref().filter(|i| i.urun.starts_with("ECC")) {
        return Err(format!("{} eski bir SAP sürümü ({}); sap-adt ile çalışmaz, vsp'de kalmalı.", main.name, i.urun));
    }
    let read = main.bilgi.as_ref().map_or("", |i| i.sid.as_str());
    let sid = if req.sid.trim().is_empty() { read } else { req.sid.trim() }.to_uppercase();
    if sid.len() != 3 || !sid.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(format!("{} sisteminin SID'si bilinmiyor; üç karakterlik SID'yi yazın (ör. S4D).", main.name));
    }
    // Canlı sistemler sunucunun kapsamı dışında. Salt okunuru kilitliyse vsp'de kalabilir, değilse kurallar vsp üzerinden aşılabilirdi.
    let (prod, moved): (Vec<System>, Vec<System>) = c.systems.iter().cloned().partition(|s| s.live);
    let mut notes = vec![];
    for s in &prod {
        if s.read_only_source != "flag" {
            return Err(format!("{} canlı sistem gibi görünüyor ama salt okunur ayarı kilitli değil. Önce --read-only ile kilitlenmeli.", s.name));
        }
        notes.push(format!("{} canlı sistem olduğu için vsp'de salt okunur kaldı.", s.name));
    }
    let mut systems = serde_json::Map::new();
    let mut names: Vec<String> = vec![];
    for s in &moved {
        if s.plain_password {
            return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
        }
        if s.url.is_empty() || s.client.is_empty() || s.user.is_empty() {
            return Err(format!("{}: adres, client veya kullanıcı eksik.", s.name));
        }
        if names.contains(&env_name(&s.name)) {
            return Err(format!("{}: adı başka bir sistemle çakışıyor.", s.name));
        }
        names.push(env_name(&s.name));
        systems.insert(s.name.clone(), system_entry(&s.name, &s.url, &s.client, &s.user, language_of(s), s.name != main.name || s.read_only));
    }
    if main.packages.is_empty() {
        notes.push("İzinli paket yok; paket eklenene kadar yazma kapalı.".into());
    }
    let config = json!({ "defaultSystem": main.name, "systems": systems, "packages": { "allow": main.packages }, "audit": { "enabled": true } });
    Ok(Plan { config, main, moved, sid, notes })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    const MCP: &str = r#"{"mcpServers":{
        "SAP-Dev":{"command":"C:\\k\\vsp-baslat.exe","args":["SAP-Kokpit:A:SAP-Dev","vsp.exe","--allowed-packages","ZPP,ZMM","--expect","ABC.100"]},
        "SAP-Test":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:A:SAP-Test","vsp.exe","--url","https://t:44300","--client","200","--user","U2","--insecure","--read-only"]},
        "SAP-Prod":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:A:SAP-Prod","vsp.exe","--url","https://p","--client","300","--user","U3","--read-only"]},
        "baska":{"command":"x.exe","args":[]}}}"#;
    const ENV: &str = "SAP_URL=https://d:44300\nSAP_CLIENT=100\nSAP_USER=U1\nSAP_READ_ONLY=false\nSAP_INSECURE=true\n";

    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("A"));
        for (p, t) in [
            (k.join("bin").join(SERVER_FILE), "x"),
            (a.join(".mcp.json"), MCP),
            (a.join(".env"), ENV),
            (a.join("CLAUDE.md"), "# A\n"),
            (a.join("A.code-workspace"), r#"{"folders":[]}"#),
            (a.join(".claude/settings.local.json"), r#"{"enabledMcpjsonServers":["SAP-Dev"],"permissions":{"allow":["Bash(ls:*)"]},"x":1}"#),
        ] {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        }
        fs::write(d.0.join("ca.pem"), "-----BEGIN CERTIFICATE-----\nx\n").unwrap();
        (d, k, a)
    }

    fn istek() -> Migration {
        Migration { sid: "abc".into() }
    }

    pub(crate) fn sert() -> Cert {
        Cert { pem: "-----BEGIN CERTIFICATE-----\nx\n".into(), pin: "P".into(), ad: "*.ornek.local".into(), bitis: "2038-01-31".into() }
    }

    /// Geliştirme sunucusunun kendi sertifikası var, testinki genel olarak tanınıyor.
    fn migrate(m: &Path, k: &Path, id: &str, r: &Migration) -> Result<Vec<String>, String> {
        migrate_with(m, k, id, r, |url| Ok(url.contains("//d").then(sert)))
    }

    /// Kasa eski kaydın yazımını korur: "a" adıyla girilen şifre "A" klasöründe de görünmeli.
    #[test]
    fn kasa_kaydinin_harf_buyuklugu_onemsizdir() {
        let (d, k, a) = kur("adt-kasa-harf");
        migrate(&d.0, &k, "A", &istek()).unwrap();
        let vault = Vault::new([("SAP-Kokpit:a:sap-dev".to_string(), "U1".to_string())]);
        let mut problems = vec![];
        let list = systems(&a, "A", &vault, &mut problems).unwrap();
        let sis = |n: &str| list.iter().find(|s| s.name == n).unwrap();
        assert!(sis("SAP-Dev").cred_saved && sis("SAP-Dev").cred_user == "U1");
        assert!(!sis("SAP-Test").cred_saved);
    }

    fn oku(p: PathBuf) -> Value {
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn gecis_sistemleri_tasir_vsp_kaydini_kaldirir() {
        let (d, k, a) = kur("gecis");
        let notes = migrate(&d.0, &k, "A", &istek()).unwrap();
        assert!(notes.iter().any(|n| n.contains("SAP-Prod")) && notes.iter().any(|n| n.contains("31.01.2038") && n.starts_with("SAP-Dev:")), "{notes:?}");

        let mcp = oku(a.join(".mcp.json"));
        let ad: Vec<&String> = mcp["mcpServers"].as_object().unwrap().keys().collect();
        assert_eq!(ad, ["SAP-Prod", "baska", SERVER]);
        let args = &mcp["mcpServers"][SERVER]["args"];
        assert_eq!((args[0].as_str(), args[1].as_str()), (Some("--sap-adt"), Some("A")));
        assert!(args[3].as_str().unwrap().ends_with(r"A\.sap-adt\config.json"));

        let cfg = oku(config_path(&a));
        assert_eq!(cfg["defaultSystem"], "SAP-Dev");
        assert_eq!(cfg["packages"]["allow"], json!(["ZPP", "ZMM"]));
        assert_eq!(cfg["systems"]["SAP-Dev"]["readOnly"], false);
        assert_eq!(cfg["systems"]["SAP-Dev"]["password"], "env:SAP_ADT_SAP_DEV_PASSWORD");
        assert_eq!((&cfg["systems"]["SAP-Test"]["readOnly"], &cfg["systems"]["SAP-Test"]["user"]), (&json!(true), &json!("U2")));
        assert_eq!(cfg["systems"]["SAP-Dev"]["caPin"], "P");
        assert_eq!(fs::read_to_string(cfg["systems"]["SAP-Dev"]["caFile"].as_str().unwrap()).unwrap(), sert().pem);
        assert!(cfg["systems"]["SAP-Prod"].is_null() && cfg["systems"]["SAP-Test"]["caFile"].is_null());

        let s = oku(a.join(".claude/settings.local.json"));
        assert_eq!((&s["x"], &s["permissions"]["allow"]), (&json!(1), &json!(["Bash(ls:*)", "mcp__sap-adt"])));
        assert!(s["permissions"]["ask"].as_array().unwrap().contains(&json!("mcp__sap-adt__set_work_plan")));
        let ag = fs::read_to_string(a.join("AGENTS.md")).unwrap();
        assert!(ag.contains("| MCP bağlantı kimliği | sap-dev |") && ag.contains("| SID | ABC |") && ag.contains("| Client / dil | 100 / TR |"));
        assert!(fs::read_to_string(a.join("CLAUDE.md")).unwrap().contains("set_work_plan"));

        let c = musteri::find(&d.0, "A").unwrap();
        let dev = musteri::find_system(&c, "SAP-Dev").unwrap();
        assert_eq!((dev.launcher.as_str(), dev.read_only, dev.insecure, dev.read_only_source.as_str()), (LAUNCHER, false, false, "config"));
        assert_eq!(c.systems.len(), 3);
        assert_eq!(c.problems.len(), 1, "{:?}", c.problems); // yalnızca "baska"
        assert!(migrate(&d.0, &k, "A", &istek()).unwrap_err().contains("zaten"));
    }

    #[test]
    fn hatali_istek_hicbir_seyi_degistirmez() {
        let (d, k, a) = kur("hata");
        let dene = |r: &Migration| {
            assert!(migrate(&d.0, &k, "A", r).is_err());
            assert_eq!(fs::read_to_string(a.join(".mcp.json")).unwrap(), MCP);
            assert!(!config_path(&a).exists() && !a.join("AGENTS.md").exists());
        };
        dene(&Migration { sid: "".into() });
        // Ana sistemin sunucusuna ulaşılamazsa geçilmez.
        assert!(migrate_with(&d.0, &k, "A", &istek(), |_| Err("ulaşılamadı".into())).is_err());
        assert_eq!(fs::read_to_string(a.join(".mcp.json")).unwrap(), MCP);
        fs::write(a.join(".env"), format!("{ENV}SAP_PASSWORD=x\n")).unwrap();
        dene(&istek());
        fs::write(a.join(".env"), ENV).unwrap();
        fs::write(a.join(".mcp.json"), MCP.replace(r#""U3","--read-only""#, r#""U3""#)).unwrap();
        assert!(migrate(&d.0, &k, "A", &istek()).unwrap_err().contains("kilitli değil"));
        fs::write(a.join(".mcp.json"), MCP).unwrap();
        fs::remove_file(k.join("bin").join(SERVER_FILE)).unwrap();
        dene(&istek());
    }

    #[test]
    fn tum_paketler_secimi_vsp_ve_sap_adt_de_yazilir() {
        let (d, k, a) = kur("tumu");
        musteri::set_packages(&d.0, &k, "A", "SAP-Dev", &["*".into()]).unwrap();
        assert_eq!(musteri::find(&d.0, "A").unwrap().systems.iter().find(|s| s.name == "SAP-Dev").unwrap().packages, ["*"]);
        migrate(&d.0, &k, "A", &istek()).unwrap();
        assert_eq!(oku(config_path(&a))["packages"]["allow"], json!(["*"]));
    }

    #[test]
    fn ayarlar_config_ve_agents_dosyasinda_degisir() {
        let (d, k, a) = kur("ayarla");
        migrate(&d.0, &k, "A", &istek()).unwrap();
        musteri::set_packages(&d.0, &k, "A", "SAP-Dev", &["zsd*".into()]).unwrap();
        musteri::set_read_only(&d.0, &k, "A", "SAP-Dev", true, None).unwrap();
        assert!(musteri::set_read_only(&d.0, &k, "A", "SAP-Test", false, None).is_err());
        crate::sistem::set_client(&d.0, &k, "A", "SAP-Dev", "110").unwrap();
        crate::sistem::set_client(&d.0, &k, "A", "SAP-Test", "210").unwrap();
        set_address(&d.0, &k, "A", "SAP-Dev", "https://d2:44300").unwrap();
        set_user(&d.0, &k, "A", "SAP-Dev", "YENI").unwrap();
        set_ca(&d.0, &k, "A", "SAP-Dev", "").unwrap();
        assert!(set_ca(&d.0, &k, "A", "Yok", "").is_err());
        let cfg = oku(config_path(&a));
        assert_eq!(cfg["packages"]["allow"], json!(["ZSD*"]));
        assert_eq!(
            cfg["systems"]["SAP-Dev"],
            json!({ "host": "https://d2:44300", "client": "110", "language": "TR", "user": "YENI", "password": "env:SAP_ADT_SAP_DEV_PASSWORD", "readOnly": true })
        );
        let ag = fs::read_to_string(a.join("AGENTS.md")).unwrap();
        assert!(ag.contains("| Client / dil | 110 / TR |") && ag.contains("| ADT URL | https://d2:44300 |") && !ag.contains("210"));

        assert!(add_system(&d.0, &k, "A", "Prod", "https://p", "300", "U", "TR").is_err());
        assert_eq!(add_system(&d.0, &k, "A", "Test", "https://t2:44300", "300", "U", "EN").unwrap(), "SAP-Test-300");
        assert_eq!(oku(config_path(&a))["systems"]["SAP-Test-300"]["readOnly"], true);
        assert_eq!(oku(config_path(&a))["systems"]["SAP-Test-300"]["language"], "EN");

        // Dil değişince AGENTS.md yalnızca ana sistemde değişir; client değişimi dili korur.
        let agents = || fs::read_to_string(a.join("AGENTS.md")).unwrap();
        crate::sistem::set_language(&d.0, &k, "A", "SAP-Test-300", "DE").unwrap();
        assert!(agents().contains("| Client / dil | 110 / TR |"));
        crate::sistem::set_language(&d.0, &k, "A", "SAP-Dev", "en").unwrap();
        assert!(agents().contains("| Client / dil | 110 / EN |"));
        set_client(&d.0, &k, "A", "SAP-Dev", "120").unwrap();
        assert!(agents().contains("| Client / dil | 120 / EN |"));
        assert_eq!(oku(config_path(&a))["systems"]["SAP-Dev"]["language"], "EN");
        assert!(crate::sistem::set_language(&d.0, &k, "A", "SAP-Dev", "ENG").is_err());
    }

    #[test]
    fn sid_okunan_bilgiden_agents_tablosu_yerinde() {
        let (d, k, a) = kur("tablo");
        fs::create_dir_all(a.join(".kokpit")).unwrap();
        fs::write(a.join(".kokpit/sistemler.json"), r#"{"sistemler":[{"url":"https://d:44300","client":"100","sid":"ABC","urun":"S/4HANA 2023"}]}"#).unwrap();
        let t = "# A\r\n\r\n| Alan | Değer |\r\n|---|---|\r\n| MCP bağlantı kimliği | a_dev |\r\n| ADT URL | https://D:44300/ |\r\n| Client / dil | <client> |\r\n| MCP sunucusu | `abap-remote-fs` |\r\n\r\nson\r\n";
        let bos = Migration { sid: String::new() };
        for (bad, why) in [(t.replace("https://D:44300/", "https://x"), "ADT URL"), (t.replace("<client>", "200 / TR"), "client"), (t.replace("| ADT URL", "| SID | XYZ |\r\n| ADT URL"), "SID")] {
            fs::write(a.join("AGENTS.md"), &bad).unwrap();
            assert!(migrate(&d.0, &k, "A", &bos).unwrap_err().contains(why));
            assert_eq!(fs::read_to_string(a.join("AGENTS.md")).unwrap(), bad);
        }
        fs::write(a.join("AGENTS.md"), t).unwrap();
        migrate(&d.0, &k, "A", &bos).unwrap();
        let once = fs::read_to_string(a.join("AGENTS.md")).unwrap();
        assert_eq!(once, "# A\r\n\r\n| Alan | Değer |\r\n|---|---|\r\n| MCP bağlantı kimliği | a_dev |\r\n| SID | ABC |\r\n| ADT URL | https://D:44300/ |\r\n| Client / dil | 100 / TR |\r\n| MCP sunucusu | `sap-adt` (SAP Kokpit) |\r\n\r\nson\r\n");
        // Geri dönüp yeniden geçilebilir.
        fs::write(a.join(".mcp.json"), MCP).unwrap();
        migrate(&d.0, &k, "A", &bos).unwrap();
        assert_eq!(fs::read_to_string(a.join("AGENTS.md")).unwrap(), once);
        // Adres değişince eski sunucunun sertifikası bırakılır.
        set_address(&d.0, &k, "A", "SAP-Dev", "https://yeni").unwrap();
        let s = &oku(config_path(&a))["systems"]["SAP-Dev"];
        assert!(s["caPin"].is_null() && s["caFile"].is_null());
    }

    #[test]
    fn yedekten_geri_donulur() {
        let (d, k, a) = kur("don");
        migrate(&d.0, &k, "A", &istek()).unwrap();
        musteri::set_read_only(&d.0, &k, "A", "SAP-Dev", true, None).unwrap();
        let bul = |f: &str| crate::yedek::list(&k, "A").into_iter().find(|b| b.dosya == f).unwrap().ad;
        let f = crate::yedek::diff(&d.0, &k, "A", &bul("config.json")).unwrap();
        assert!(f.uyarilar.iter().any(|u| u.contains("Salt okunur kapanır")));
        crate::yedek::restore(&d.0, &k, "A", &bul("config.json")).unwrap();
        assert_eq!(oku(config_path(&a))["systems"]["SAP-Dev"]["readOnly"], false);
        crate::yedek::restore(&d.0, &k, "A", &bul(".mcp.json")).unwrap();
        assert!(musteri::find(&d.0, "A").unwrap().systems.iter().all(|s| s.launcher == "exe"));
    }

    #[test]
    fn acik_sifreli_config_kabul_edilmez() {
        assert!(parse(r#"{"systems":{"A":{"password":"gizli"}}}"#).is_err_and(|e| !e.contains("gizli")));
        assert!(parse(r#"{"systems":{}}"#).is_err() && parse("{").is_err());
        assert!(parse(r#"{"systems":{"A":{"password":"env:SAP_X"}}}"#).is_ok());
    }

    #[test]
    fn node_surumu() {
        assert!(node_ok("v22.19.0") && node_ok("v24.0.1"));
        assert!(!node_ok("v22.18.9") && !node_ok("v20.30.0") && !node_ok(""));
    }
}
