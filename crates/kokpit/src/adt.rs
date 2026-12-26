//! sap-adt sunucusuyla bağlanan müşteriler: `<müşteri>\.sap-adt\config.json` yönetimi ve vsp'den geçiş.
//! Müşteri başına tek MCP sunucusu vardır; sistemleri config.json'dadır. Şifreyi vsp-baslat.exe kasadan verir.

use crate::{dosya, musteri};
use musteri::{Customer, System};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// .mcp.json'daki sunucu adı; araçlar `mcp__sap-adt__...` olur.
pub const SERVER: &str = "sap-adt";
pub const SERVER_FILE: &str = "sap-adt-mcp.mjs";
pub const LAUNCHER: &str = "sap-adt";
const NODE_MIN: (u32, u32) = (22, 19);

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

/// Müşterinin config.json'daki sistemleri. Hatalar `problems` listesine yazılır.
pub fn systems(dir: &Path, customer: &str, vault: &HashMap<String, String>, problems: &mut Vec<String>) -> Vec<System> {
    let config = match load(dir) {
        Ok(c) => c,
        Err(e) => {
            problems.push(e);
            return vec![];
        }
    };
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let packages: Vec<String> = config["packages"]["allow"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
    let main = config["defaultSystem"].as_str().unwrap_or("");
    config["systems"].as_object().into_iter().flatten().map(|(name, s)| {
        let target = kasa::target(customer, name);
        let saved = vault.get(&target).cloned();
        let user = text(&s["user"]);
        if saved.as_ref().is_some_and(|u| !u.eq_ignore_ascii_case(&user)) {
            problems.push(format!("{name}: kasadaki kullanıcı config.json'dakiyle aynı değil. \"Şifreyi değiştir\" ile düzeltin."));
        }
        let ca = text(&s["caFile"]);
        if !ca.is_empty() && !Path::new(&ca).is_file() {
            problems.push(format!("{name}: sertifika dosyası bulunamadı: {ca}"));
        }
        System {
            name: name.clone(),
            url: text(&s["host"]),
            client: text(&s["client"]),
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
        }
    }).collect()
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
    set_connection(mcp_dir, kokpit_dir, id, system, "client", client, "Client / dil", &format!("{client} / TR"))
}

pub fn set_address(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, url: &str) -> Result<(), String> {
    set_connection(mcp_dir, kokpit_dir, id, system, "host", url, "ADT URL", url)
}

/// config.json alanını değiştirir; ana sistemse sunucunun karşılaştırdığı AGENTS.md satırını da.
#[allow(clippy::too_many_arguments)]
fn set_connection(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, key: &str, value: &str, label: &str, cell: &str) -> Result<(), String> {
    let mut main = false;
    edit(mcp_dir, kokpit_dir, id, |c| {
        main = is_main(c, system);
        c["systems"][system][key] = json!(value);
        Ok(())
    })?;
    let path = mcp_dir.join(id).join("AGENTS.md");
    let Some(text) = dosya::read_text(&path).filter(|_| main) else { return Ok(()) };
    let new: String = text.split_inclusive('\n').map(|l| {
        let is_row = l.split('|').nth(1).is_some_and(|c| c.trim() == label);
        if is_row { format!("| {label} | {cell} |{}", if l.ends_with("\r\n") { "\r\n" } else { "\n" }) } else { l.to_string() }
    }).collect();
    if new == text { Ok(()) } else { write(&path, &new) }
}

/// Boş verilirse kaldırılır (sunucu sertifikayı bilinen kök sertifikalarla doğrular).
pub fn set_ca(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, file: &str) -> Result<(), String> {
    let file = check_ca(file)?;
    musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    edit(mcp_dir, kokpit_dir, id, |c| {
        let s = c["systems"][system].as_object_mut().ok_or("Sistem bulunamadı.")?;
        if file.is_empty() {
            s.remove("caFile");
        } else {
            s.insert("caFile".into(), json!(file));
        }
        Ok(())
    })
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

fn system_entry(name: &str, url: &str, client: &str, user: &str, ca: &str, read_only: bool) -> Value {
    let mut s = json!({
        "host": url, "client": client, "language": "TR", "user": user,
        "password": format!("env:{}", env_name(name)), "readOnly": read_only,
    });
    if !ca.is_empty() {
        s["caFile"] = json!(ca);
    }
    s
}

/// Geçmiş bir müşteriye salt okunur sistem ekler; sistemin adını döndürür.
pub fn add_system(mcp_dir: &Path, kokpit_dir: &Path, id: &str, role: &str, url: &str, client: &str, user: &str) -> Result<String, String> {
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
        systems.insert(name.clone(), system_entry(&name, url, client, user, "", true));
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
    let out = Command::new("node").arg("--version").creation_flags(CREATE_NO_WINDOW).output()
        .map_err(|_| format!("{need}; bu bilgisayarda Node.js bulunamadı. nodejs.org adresinden kurun."))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if node_ok(&text) { Ok(()) } else { Err(format!("{need}; kurulu sürüm: {text}.")) }
}

fn node_ok(version: &str) -> bool {
    let mut p = version.trim_start_matches('v').split('.').map(|x| x.parse::<u32>().ok());
    matches!((p.next().flatten(), p.next().flatten()), (Some(a), Some(b)) if (a, b) >= NODE_MIN)
}

#[derive(Deserialize)]
pub struct Migration {
    /// Geliştirme sisteminin SID'si; sunucu bağlandığı sistemle karşılaştırır.
    pub sid: String,
    /// Sistem adı -> sertifika dosyası (boş olabilir).
    #[serde(default)]
    pub sertifikalar: HashMap<String, String>,
}

fn agents_section(main: &System, sid: &str) -> String {
    format!(
        "## Sistem ve bağlantı\n\nsap-adt sunucusu yazmadan önce bağlandığı sistemi bu tabloyla karşılaştırır.\n\n\
         | Alan | Değer |\n|---|---|\n| MCP bağlantı kimliği | {} |\n| SID | {sid} |\n| Client / dil | {} / TR |\n| ADT URL | {} |\n\n\
         Platform kodu: `gui`\n",
        main.name.to_lowercase(), main.client, main.url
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
    let c = musteri::find(mcp_dir, id)?;
    let plan = plan(&c, req)?;
    let dir = mcp_dir.join(id);
    let server = kokpit_dir.join("bin").join(SERVER_FILE);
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
    if agents.contains("MCP bağlantı kimliği") {
        return Err("AGENTS.md dosyasında zaten bir bağlantı tablosu var. Onu kaldırıp yeniden deneyin.".into());
    }

    let config = config_path(&dir);
    if config.exists() {
        dosya::backup(kokpit_dir, id, &config)?;
    }
    fs::create_dir_all(dir.join(".sap-adt")).and_then(|_| fs::create_dir_all(dir.join(".claude")))
        .map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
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
        "command": path(&kokpit_dir.join("bin").join("vsp-baslat.exe")),
        "args": ["--sap-adt", id, path(&server), path(&config)],
    }));
    dosya::backup(kokpit_dir, id, &mcp_path)?;
    let title = if agents.is_empty() { format!("# {id}\n\n") } else { agents.trim_end().to_string() + "\n\n" };
    write(&agents_path, &(title + &agents_section(&plan.main, &plan.sid)))?;
    if let Err(e) = write(&mcp_path, &pretty(&mcp)) {
        // Tablo kalırsa yeniden deneme reddedilirdi.
        let _ = if agents.is_empty() { fs::remove_file(&agents_path).map_err(|e| e.to_string()) } else { write(&agents_path, &agents) };
        return Err(e);
    }

    let mut notes = plan.notes;
    let rules = dir.join("CLAUDE.md");
    if let Some(md) = dosya::read_text(&rules).filter(|t| !t.contains("set_work_plan")) {
        let new = md.trim_end().to_string() + "\n\n## Yazma onayı (sap-adt sunucusu)\n\
            - Bağlantı: MCP sunucusu `sap-adt`; sistemleri `.sap-adt/config.json`, sistem bilgisi `AGENTS.md` dosyasındadır.\n\
            - Onay her işlem için değil, iş başında bir kez `set_work_plan` ile alınır: nesne listesi ve transport. Listede olmayan nesne yeni onay ister.\n\
            - Kod yazmadan önce `get_rules` ile geçerli kurallar okunur.\n";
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

fn plan(c: &Customer, req: &Migration) -> Result<Plan, String> {
    if c.systems.iter().any(|s| s.launcher == LAUNCHER) {
        return Err(format!("{} zaten sap-adt sunucusunu kullanıyor.", c.id));
    }
    if c.cloud.is_some() || c.systems.is_empty() {
        return Err("Yalnızca vsp ile bağlanan on-premise müşteriler geçirilebilir.".into());
    }
    let sid = req.sid.trim().to_uppercase();
    if sid.len() != 3 || !sid.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Geliştirme sisteminin SID'si üç karakter olmalı (ör. S4D).".into());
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
    let main = moved.iter().find(|s| s.read_only_source == "env").or(moved.first()).cloned()
        .ok_or("Geçirilecek geliştirme veya test sistemi yok.")?;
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
        let ca = check_ca(req.sertifikalar.get(&s.name).map_or("", String::as_str)).map_err(|e| format!("{}: {e}", s.name))?;
        if ca.is_empty() && s.insecure {
            notes.push(format!("{}: sertifika artık doğrulanıyor. Bağlantı sertifika hatası verirse sertifika dosyasını seçin.", s.name));
        }
        systems.insert(s.name.clone(), system_entry(&s.name, &s.url, &s.client, &s.user, &ca, s.name != main.name || s.read_only));
    }
    if main.packages.is_empty() {
        notes.push("İzinli paket yok; paket eklenene kadar yazma kapalı.".into());
    }
    let config = json!({ "defaultSystem": main.name, "systems": systems, "packages": { "allow": main.packages }, "audit": { "enabled": true } });
    Ok(Plan { config, main, moved, sid, notes })
}

#[cfg(test)]
mod tests {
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

    fn istek(d: &Gecici) -> Migration {
        let ca = d.0.join("ca.pem").to_string_lossy().to_string();
        Migration { sid: "abc".into(), sertifikalar: [("SAP-Dev".to_string(), ca)].into() }
    }

    fn oku(p: PathBuf) -> Value {
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn gecis_sistemleri_tasir_vsp_kaydini_kaldirir() {
        let (d, k, a) = kur("gecis");
        let notes = migrate(&d.0, &k, "A", &istek(&d)).unwrap();
        assert!(notes.iter().any(|n| n.contains("SAP-Prod")) && notes.iter().any(|n| n.starts_with("SAP-Test: sertifika")), "{notes:?}");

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
        assert!(migrate(&d.0, &k, "A", &istek(&d)).unwrap_err().contains("zaten"));
    }

    #[test]
    fn hatali_istek_hicbir_seyi_degistirmez() {
        let (d, k, a) = kur("hata");
        let dene = |r: &Migration| {
            assert!(migrate(&d.0, &k, "A", r).is_err());
            assert_eq!(fs::read_to_string(a.join(".mcp.json")).unwrap(), MCP);
            assert!(!config_path(&a).exists() && !a.join("AGENTS.md").exists());
        };
        dene(&Migration { sid: "".into(), ..istek(&d) });
        dene(&Migration { sertifikalar: [("SAP-Dev".into(), r"C:\yok.pem".into())].into(), ..istek(&d) });
        fs::write(d.0.join("ca.pem"), "-----BEGIN PRIVATE KEY-----").unwrap();
        dene(&istek(&d));
        fs::write(a.join(".env"), format!("{ENV}SAP_PASSWORD=x\n")).unwrap();
        dene(&Migration { sertifikalar: HashMap::new(), ..istek(&d) });
        fs::write(a.join(".env"), ENV).unwrap();
        fs::write(a.join(".mcp.json"), MCP.replace(r#""U3","--read-only""#, r#""U3""#)).unwrap();
        assert!(migrate(&d.0, &k, "A", &Migration { sertifikalar: HashMap::new(), ..istek(&d) }).unwrap_err().contains("kilitli değil"));
        fs::write(a.join(".mcp.json"), MCP).unwrap();
        fs::remove_file(k.join("bin").join(SERVER_FILE)).unwrap();
        dene(&Migration { sertifikalar: HashMap::new(), ..istek(&d) });
    }

    #[test]
    fn ayarlar_config_ve_agents_dosyasinda_degisir() {
        let (d, k, a) = kur("ayarla");
        migrate(&d.0, &k, "A", &istek(&d)).unwrap();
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

        assert!(add_system(&d.0, &k, "A", "Prod", "https://p", "300", "U").is_err());
        assert_eq!(add_system(&d.0, &k, "A", "Test", "https://t2:44300", "300", "U").unwrap(), "SAP-Test-300");
        assert_eq!(oku(config_path(&a))["systems"]["SAP-Test-300"]["readOnly"], true);
    }

    #[test]
    fn yedekten_geri_donulur() {
        let (d, k, a) = kur("don");
        migrate(&d.0, &k, "A", &istek(&d)).unwrap();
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
