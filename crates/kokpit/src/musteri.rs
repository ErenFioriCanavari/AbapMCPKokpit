//! Müşteri klasörlerini okuma ve yönetilebilir ayarları (paketler, salt okunur) değiştirme.

use crate::{adt, bilgi, dosya, kit};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Kullanıcıya gösterilen ayar hatası.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Problem {
    pub mesaj: String,
    /// "Düzelt" düğmesinin işi: `onarim::run` türü veya arayüzün açacağı pencere. Kokpit'ten düzeltilemiyorsa yok.
    pub duzelt: Option<&'static str>,
    /// Hatanın ait olduğu bağlantı; müşteri geneliyse boş.
    pub sistem: String,
}

impl Problem {
    pub fn fix(mesaj: impl Into<String>, duzelt: &'static str) -> Self {
        Problem { mesaj: mesaj.into(), duzelt: Some(duzelt), sistem: String::new() }
    }
    pub fn on(mut self, system: &str) -> Self {
        self.sistem = system.into();
        self
    }
}

impl<T: Into<String>> From<T> for Problem {
    fn from(m: T) -> Self {
        Problem { mesaj: m.into(), ..Default::default() }
    }
}

impl std::ops::Deref for Problem {
    type Target = str;
    fn deref(&self) -> &str {
        &self.mesaj
    }
}

/// Okunamayan ayar dosyası; Kokpit'te yedeği varsa oradan geri yüklenebilir.
fn unreadable(mcp_dir: &Path, id: &str, file: &str, mesaj: String) -> Problem {
    let saved = dosya::backups(&mcp_dir.join("_kokpit").join("yedek").join(id)).iter().any(|b| b.file == file);
    Problem { mesaj, duzelt: saved.then_some("yedek"), sistem: String::new() }
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Customer {
    pub id: String,
    pub label: String,
    pub color: String,
    /// "onprem" | "cloud" | "bilinmiyor"
    pub kind: String,
    pub summary: String,
    pub has_start_script: bool,
    pub has_rules: bool,
    pub workspace: String,
    pub systems: Vec<System>,
    pub cloud: Option<Cloud>,
    /// ABAP FS VS Code eklentisinin sunucusuyla kurulan bağlantılar (ör. "Dev · client 200"). Kokpit bunları yönetmez.
    pub eklenti: Vec<String>,
    /// Süreli yazma izninin bitişi (Unix ms). Dolmuşsa veya süresizse yok.
    pub yazma_bitis: Option<i64>,
    /// Kullanıcıya gösterilecek ayar hataları (bozuk JSON, eksik dosya...).
    pub problems: Vec<Problem>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub name: String,
    pub url: String,
    pub client: String,
    /// SAP oturum dili (ör. TR); ayarında yazmıyorsa boş.
    pub dil: String,
    /// --expect ile denetlenen SID; yoksa boş.
    pub sid: String,
    /// vsp'nin gerçekten kullanacağı kullanıcı (bkz. `effective_user`).
    pub user: String,
    /// Kullanıcı .mcp.json'da --user ile sabit; kasadaki kullanıcı adı kullanılmaz.
    pub user_locked: bool,
    pub read_only: bool,
    /// Salt okunur ayarının kaynağı: "env" (.env) ve "config" (sap-adt config.json) kokpitten değiştirilebilir | "flag" kilitli
    pub read_only_source: String,
    /// TLS sertifikası doğrulanmıyor (--insecure / SAP_INSECURE).
    pub insecure: bool,
    /// Taşınabilir paketlerde düzenleme açık (--allow-transportable-edits / SAP_ALLOW_TRANSPORTABLE_EDITS).
    pub transportable: bool,
    pub packages: Vec<String>,
    pub cred_target: Option<String>,
    pub cred_saved: bool,
    pub cred_user: String,
    pub plain_password: bool,
    /// "exe" (vsp-baslat.exe) | "node" (eski vsp-baslat.js) | "dogrudan" (vsp.exe, kasasız) | "sap-adt" | "rfc" (ADT'siz sistem)
    pub launcher: String,
    /// Adına göre canlı sistem: bağlanmak her seferinde onay ister.
    pub live: bool,
    /// sap-adt sistemlerinde sertifika dosyası (config.json `caFile`).
    pub ca_file: String,
    /// `ca_file` sunucudan alındıysa o sertifikanın açık anahtar özeti (config.json `caPin`).
    pub ca_pin: String,
    /// SAP'den okunan sistem özellikleri; henüz bağlanılmadıysa yok.
    pub bilgi: Option<bilgi::Info>,
    /// Son girişi SAP reddetti: şifre değişene kadar kendiliğinden bağlanılmaz.
    pub giris_red: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Cloud {
    pub port: u16,
    pub enabled: bool,
    pub destination: String,
    pub packages: String,
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// vsp'nin öncelik sırası: --user bayrağı, kasa (vsp-baslat ortam değişkeni olarak verir), .env.
fn effective_user(flag: Option<&str>, vault: &str, env: &str) -> String {
    match flag {
        Some(u) => u,
        None if !vault.is_empty() => vault,
        None => env,
    }
    .to_string()
}

/// Kasaya yazılacak kullanıcı adını denetler. --user sabitse başka kullanıcı kabul edilmez: yeni şifre
/// eski kullanıcıyla denenir ve SAP hesabı kilitlenebilir.
pub fn check_user(s: &System, user: &str) -> Result<(), String> {
    if s.user_locked && !user.eq_ignore_ascii_case(&s.user) {
        return Err(format!("{} için kullanıcı .mcp.json'da {} olarak sabit; buradan değiştirilemez.", s.name, s.user));
    }
    Ok(())
}

/// CLAUDE.md içindeki "## Sistem" bölümünün ilk maddesi.
fn system_summary(md: &str) -> String {
    let mut in_sys = false;
    for line in md.lines() {
        let t = line.trim();
        if t.starts_with("## ") {
            if in_sys {
                break;
            }
            in_sys = t.trim_start_matches('#').trim() == "Sistem";
            continue;
        }
        if in_sys && t.starts_with('-') {
            let t = t.trim_start_matches('-').trim().replace("**", "").replace('`', "");
            // Kokpit'in kendi yazdığı satırlar özet değildir (ilk ikisi eski sürümlerden).
            let own = ["Müşteri sistemi.", "Şirket içi sistem.", "Bağlantı:"].iter().any(|x| t.starts_with(x));
            return if own { String::new() } else { t };
        }
    }
    String::new()
}

/// ADT'si olmayan sistemin bağlantısı: SOAP-RFC ile yalnızca okur (`vsp-baslat.exe <kasa kaydı> --sap-rfc ...`).
pub const RFC: &str = "rfc";
pub const RFC_FLAG: &str = "--sap-rfc";

/// ADT'siz sistemlerle çalışan müşteri mi? Kokpit iki türü aynı müşteride birleştirmez.
pub fn is_rfc(c: &Customer) -> bool {
    c.systems.iter().any(|s| s.launcher == RFC)
}

/// .mcp.json'daki bir sunucunun başlatıcı biçimini çözer: (kasa kaydı, vsp argümanları, başlatıcı türü)
fn split_launcher(command: &str, args: &[String]) -> Option<(Option<String>, Vec<String>, &'static str)> {
    let cmd = command.to_lowercase();
    if cmd.ends_with("vsp-baslat.exe") && args.len() >= 2 {
        return Some((Some(args[0].clone()), args[2..].to_vec(), if args[1] == RFC_FLAG { RFC } else { "exe" }));
    }
    if args.len() >= 3 && args[0].to_lowercase().ends_with("vsp-baslat.js") {
        return Some((Some(args[1].clone()), args[3..].to_vec(), "node"));
    }
    if cmd.ends_with("vsp.exe") {
        return Some((None, args.to_vec(), "dogrudan"));
    }
    None
}

/// ABAP FS eklentisi: sunucuyu VS Code bu bilgisayarda açar, .mcp.json yalnızca adresini verir.
fn is_extension(srv: &Value) -> bool {
    let url = srv["url"].as_str().unwrap_or("");
    srv["command"].is_null() && ["http://localhost:", "http://127.0.0.1:"].iter().any(|p| url.starts_with(p))
}

pub fn workspace_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().map(|x| x == "code-workspace").unwrap_or(false))
}

/// `_` ve `.` ile başlayan klasörler müşteri değildir.
pub fn is_customer_name(name: &str) -> bool {
    !name.is_empty() && name != "node_modules" && !name.starts_with(['_', '.']) && !name.contains(['/', '\\', ':'])
}

/// Kokpit'in eklediği her müşteride workspace veya bağlantı dosyası bulunur. İkisi de olmayan klasör
/// (ör. `node_modules`) müşteri değildir.
fn has_customer_files(p: &Path) -> bool {
    p.join(".mcp.json").is_file() || workspace_file(p).is_some()
}

pub fn is_customer_dir(p: &Path) -> bool {
    is_project_dir(p) && has_customer_files(p)
}

/// Köke ait klasör; müşteri olmayabilir. İçinde kendi `_kokpit`i olan klasör ayrı bir Kokpit kurulumudur.
pub fn is_project_dir(p: &Path) -> bool {
    p.is_dir() && p.file_name().is_some_and(|n| is_customer_name(&n.to_string_lossy())) && !p.join("_kokpit").is_dir()
}

/// Kasadaki kayıtların adı ve kullanıcısı. Windows kayıt adında büyük/küçük harf ayırmaz ve var olan kaydı
/// güncellerken eski yazımı korur: `SAP-Kokpit:ornek:…` kaydı `Ornek` klasörünün de kaydıdır.
#[derive(Default)]
pub struct Vault(HashMap<String, String>);

impl Vault {
    pub fn new(list: impl IntoIterator<Item = (String, String)>) -> Self {
        Self(list.into_iter().map(|(t, u)| (t.to_lowercase(), u)).collect())
    }

    /// Kaydın kullanıcısı; kayıt yoksa `None`.
    pub fn user(&self, target: &str) -> Option<String> {
        self.0.get(&target.to_lowercase()).cloned()
    }
}

fn vault_users() -> Vault {
    Vault::new(kasa::list(&format!("{}*", kasa::PREFIX)))
}

pub fn scan(mcp_dir: &Path) -> Vec<Customer> {
    let vault = vault_users();
    let Ok(entries) = fs::read_dir(mcp_dir) else { return Vec::new() };
    let mut list: Vec<Customer> = entries
        .flatten()
        .filter(|e| is_customer_dir(&e.path()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .map(|n| read_customer(mcp_dir, &n, &vault))
        .collect();
    list.sort_by_key(|c| c.id.to_lowercase());
    list
}

/// Tek bir müşteri klasörünü okur. Okunamayan ayarlar `problems` listesine yazılır.
fn read_customer(mcp_dir: &Path, name: &str, vault: &Vault) -> Customer {
    let dir = mcp_dir.join(name);
    let mut problems = Vec::new();
    let ws_path = workspace_file(&dir);
    let ws = match &ws_path {
        None => {
            problems.push(Problem::fix("Workspace dosyası (.code-workspace) yok; VS Code buradan açılamaz.", "workspace"));
            Value::Null
        }
        Some(p) => dosya::read_text(p).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or_else(|| {
            let file = p.file_name().unwrap_or_default().to_string_lossy();
            problems.push(unreadable(mcp_dir, name, &file, "Workspace dosyası okunamadı veya geçerli JSON değil.".into()));
            Value::Null
        }),
    };
    let s = &ws["settings"];
    let title = s["window.title"].as_str().unwrap_or("");
    let label = title
        .split_once('[')
        .and_then(|(_, r)| r.split_once(']'))
        .map(|(l, _)| l.to_string())
        .unwrap_or_else(|| name.to_string());
    let color = s[COLOR_KEY]
        .as_str()
        .or_else(|| s["workbench.colorCustomizations"]["titleBar.activeBackground"].as_str())
        .unwrap_or("#64748b")
        .to_string();
    let md = dosya::read_text(&dir.join("CLAUDE.md"));

    let mut c = Customer {
        id: name.to_string(),
        label,
        color,
        kind: "bilinmiyor".into(),
        summary: md.as_deref().map(system_summary).unwrap_or_default(),
        has_start_script: dir.join("start-claude.ps1").exists(),
        has_rules: md.is_some(),
        workspace: ws_path.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        systems: vec![],
        cloud: None,
        eklenti: vec![],
        yazma_bitis: None,
        problems,
    };

    if !s["adt.mcpServer.enabled"].is_null() || !s["adt.mcpServer.port"].is_null() {
        c.kind = "cloud".into();
        let r = &s["adt.mcpServer.accessRestrictions"];
        c.cloud = Some(Cloud {
            port: s["adt.mcpServer.port"].as_u64().unwrap_or(0) as u16,
            enabled: s["adt.mcpServer.enabled"].as_bool().unwrap_or(false),
            destination: r["destinations"].as_str().unwrap_or("").to_string(),
            packages: r["packages-objectChanges"].as_str().unwrap_or("").to_string(),
        });
    }

    let mcp_path = dir.join(".mcp.json");
    let mcp_text = dosya::read_text(&mcp_path);
    let mcp = mcp_text.as_deref().and_then(dosya::parse_jsonc);
    if mcp_path.exists() {
        if mcp.is_none() {
            c.problems.push(unreadable(mcp_dir, name, ".mcp.json", ".mcp.json okunamadı veya geçerli JSON değil; bağlantılar gösterilemiyor.".into()));
        } else if mcp_text.is_some_and(|t| serde_json::from_str::<Value>(&t).is_err()) {
            c.problems.push(Problem::fix(".mcp.json yorum veya fazladan virgül içeriyor; paketler buradan kaydedilemez.", "yorum"));
        }
    } else if c.cloud.is_none() && !ws.is_null() {
        c.problems.push(Problem::fix(".mcp.json yok; bağlantı tanımlı değil.", "ekle"));
    }
    if let Some(mcp) = mcp {
        if c.kind == "bilinmiyor" {
            c.kind = "onprem".into();
        }
        let env = dosya::read_env(&dir.join(".env"));
        let until = write_until(&env);
        let expired = until.is_some_and(|t| t <= now_secs());
        if !expired && !env.get("SAP_READ_ONLY").is_some_and(dosya::is_true) {
            c.yazma_bitis = until.map(|t| t * 1000);
        }
        if let Some(servers) = mcp["mcpServers"].as_object() {
            for (sname, srv) in servers {
                let command = srv["command"].as_str().unwrap_or("");
                let raw_args: Vec<String> = srv["args"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                if adt::is_launcher(command, &raw_args) {
                    let list = adt::systems(&dir, name, vault, &mut c.problems).unwrap_or_else(|e| {
                        c.problems.push(unreadable(mcp_dir, name, "config.json", e));
                        vec![]
                    });
                    c.systems.extend(list);
                    continue;
                }
                if is_extension(srv) {
                    let remotes = s["abapfs.remote"].as_object();
                    for (conn, r) in remotes.into_iter().flatten() {
                        let client = r["client"].as_str().unwrap_or("");
                        c.eklenti.push(if client.is_empty() { conn.clone() } else { format!("{conn} · client {client}") });
                        if kasa::is_live_system(name, conn) {
                            c.problems.push(format!("{conn}: canlı sistem ama VS Code eklentisiyle bağlanırken onay sorulamıyor. Workspace dosyasından kaldırın.").into());
                        }
                    }
                    if c.eklenti.is_empty() {
                        c.eklenti.push(sname.clone());
                    }
                    continue;
                }
                let Some((cred_target, args, launcher)) = split_launcher(command, &raw_args) else {
                    c.problems.push(format!("{sname}: bu sunucuyu kokpit yönetmiyor (vsp veya sap-adt ile başlamıyor).").into());
                    continue;
                };
                let own_url = arg_value(&args, "--url");
                let from_env = |k: &str| if own_url.is_some() { String::new() } else { env.get(k).unwrap_or("").to_string() };
                let rfc = launcher == RFC;
                let flag_ro = rfc || args.iter().any(|a| a == "--read-only");
                // vsp .env'i --url verilmiş sunucularda da okur; bu ayarlar yalnızca bağlantıya bağlı değildir.
                let env_on = |k: &str| env.get(k).is_some_and(dosya::is_true);
                let has_flag = |f: &str| args.iter().any(|a| a == f);
                if own_url.is_none() && env.get("SAP_URL").unwrap_or("").is_empty() {
                    c.problems.push(Problem::fix(format!("{sname}: .env dosyasında SAP_URL yok."), "duzenle").on(sname));
                }
                let saved = cred_target.as_ref().and_then(|t| vault.user(t));
                let cred_saved = saved.is_some();
                let cred_user = saved.unwrap_or_default();
                let user_flag = arg_value(&args, "--user");
                let user = effective_user(user_flag.as_deref(), &cred_user, &from_env("SAP_USER"));
                c.systems.push(System {
                    name: sname.clone(),
                    url: own_url.clone().unwrap_or_else(|| env.get("SAP_URL").unwrap_or("").to_string()),
                    client: arg_value(&args, "--client").unwrap_or_else(|| from_env("SAP_CLIENT")),
                    dil: arg_value(&args, "--language").unwrap_or_default().to_uppercase(),
                    sid: arg_value(&args, "--expect").and_then(|e| e.split(['.', '/']).next().map(String::from)).unwrap_or_default(),
                    user,
                    user_locked: user_flag.is_some(),
                    read_only: flag_ro || expired || env_on("SAP_READ_ONLY"),
                    read_only_source: if flag_ro { "flag".into() } else { "env".into() },
                    insecure: has_flag("--insecure") || (!rfc && env_on("SAP_INSECURE")),
                    transportable: !rfc && (has_flag("--allow-transportable-edits") || env_on("SAP_ALLOW_TRANSPORTABLE_EDITS")),
                    packages: arg_value(&args, "--allowed-packages")
                        .map(|p| p.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
                        .unwrap_or_default(),
                    cred_target,
                    cred_saved,
                    cred_user,
                    plain_password: own_url.is_none() && env.has_plain_password,
                    launcher: launcher.into(),
                    live: false,
                    ca_file: String::new(),
            ca_pin: String::new(),
                    bilgi: None,
                    giris_red: false,
                });
            }
        }
        for s in &mut c.systems {
            s.live = kasa::is_live_system(name, &s.name);
            if s.live && !["exe", RFC, adt::LAUNCHER].contains(&s.launcher.as_str()) {
                c.problems.push(format!("{}: canlı sistem ama bağlanırken onay sorulamıyor. .mcp.json kaydı vsp-baslat.exe ile başlamalı.", s.name).into());
            }
        }
        bilgi::attach(&dir, &mut c.systems, &mut c.problems);
        let mut kit_problems = vec![];
        kit::problems(mcp_dir, &c, &mut kit_problems);
        c.problems.extend(kit_problems);
        if c.systems.iter().any(|s| s.launcher == adt::LAUNCHER) {
            for s in c.systems.iter().filter(|s| s.launcher != adt::LAUNCHER && !s.read_only) {
                c.problems.push(Problem::fix(format!("{}: vsp kaydı yazılabilir durumda; Ayarlar'daki kurallar bu bağlantıda uygulanmaz. Salt okunur yapın veya kaydı kaldırın.", s.name), "salt").on(&s.name));
            }
        }
    }
    c
}

pub fn find(mcp_dir: &Path, id: &str) -> Result<Customer, String> {
    if !is_customer_name(id) || !mcp_dir.join(id).is_dir() {
        return Err(format!("Müşteri bulunamadı: {id}"));
    }
    Ok(read_customer(mcp_dir, id, &vault_users()))
}

pub fn find_system(c: &Customer, system: &str) -> Result<System, String> {
    c.systems.iter().find(|s| s.name == system).cloned().ok_or_else(|| format!("Sistem bulunamadı: {system}"))
}

/// Müşterinin rengi; VS Code boyanmasa da Kokpit bunu kullanır. VS Code bu anahtarı yok sayar.
pub const COLOR_KEY: &str = "sapKokpit.color";

pub const ALL_PACKAGES: &str = "*";

/// SAP paket adı: harf, rakam, _, /, $ ve * (joker). Boş liste reddedilir; `*` yalnız başına,
/// bilerek seçilen "tüm paketler" demektir.
pub fn normalize_packages(packages: &[String]) -> Result<Vec<String>, String> {
    // "Tüm paketler" seçimi: yalnız başına `*`. vsp de sap-adt de bunu her paket diye okur.
    if packages.len() == 1 && packages[0].trim() == ALL_PACKAGES {
        return Ok(vec![ALL_PACKAGES.into()]);
    }
    let mut out: Vec<String> = Vec::new();
    for p in packages {
        let p = p.trim().to_uppercase();
        if p.is_empty() {
            continue;
        }
        if p.len() > 30 || !p.chars().all(|c| c.is_ascii_alphanumeric() || "_/$*".contains(c)) {
            return Err(format!("Geçersiz paket adı: {p}"));
        }
        if p.chars().all(|c| c == '*') {
            return Err("Tek başına * kullanılamaz: tüm paketlere yazma izni verir. Z* gibi bir ön ek yazın.".into());
        }
        if !out.contains(&p) {
            out.push(p);
        }
    }
    if out.is_empty() {
        return Err("En az bir paket olmalı. Boş liste, tüm paketlere yazma izni verir.".into());
    }
    Ok(out)
}

/// .mcp.json'da bir sunucunun --allowed-packages değerini değiştirir (önce yedek alır).
pub fn set_packages(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, packages: &[String]) -> Result<Vec<String>, String> {
    let c = find(mcp_dir, id)?;
    let s = find_system(&c, system)?;
    let pk = normalize_packages(packages)?;
    if s.launcher == RFC {
        return Err("ADT'siz bağlantı salt okunurdur; paket izni yoktur.".into());
    }
    if s.launcher == adt::LAUNCHER {
        return adt::set_packages(mcp_dir, kokpit_dir, id, &pk).map(|_| pk);
    }
    let file = mcp_dir.join(id).join(".mcp.json");
    let text = dosya::read_text(&file).ok_or(".mcp.json okunamadı")?;
    let mut json: Value = serde_json::from_str(&text).map_err(|e| format!(".mcp.json çözümlenemedi: {e}"))?;
    let args = json["mcpServers"][system]["args"].as_array_mut().ok_or("Sunucunun args listesi yok")?;
    let joined = Value::String(pk.join(","));
    match args.iter().position(|a| a.as_str() == Some("--allowed-packages")) {
        Some(i) if i + 1 < args.len() => args[i + 1] = joined,
        _ => {
            args.push(Value::String("--allowed-packages".into()));
            args.push(joined);
        }
    }
    dosya::backup(kokpit_dir, id, &file)?;
    let out = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&file, &out).map_err(|e| format!(".mcp.json yazılamadı: {e}"))?;
    Ok(pk)
}

/// .env'de süreli yazma izninin bitişi (Unix saniye). vsp-baslat da okur: süre dolunca bağlantıyı kapatır.
const WRITE_UNTIL: &str = "KOKPIT_YAZMA_BITIS";

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Okunamayan değer süresi dolmuş sayılır: izin yanlışlıkla açık kalmasın.
fn write_until(env: &dosya::EnvFile) -> Option<i64> {
    env.get(WRITE_UNTIL).map(str::trim).filter(|v| !v.is_empty()).map(|v| v.parse().unwrap_or(0))
}

/// Süresi dolan yazma izinlerini kapatır ve kapatılan müşterileri döner.
pub fn expire_writes(mcp_dir: &Path, kokpit_dir: &Path) -> Vec<String> {
    let names = fs::read_dir(mcp_dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string());
    names.filter(|n| is_customer_name(n)).filter(|id| {
        let file = mcp_dir.join(id).join(".env");
        let env = dosya::read_env(&file);
        if !write_until(&env).is_some_and(|t| t <= now_secs()) {
            return false;
        }
        if !env.has_plain_password {
            let _ = dosya::backup(kokpit_dir, id, &file);
        }
        let was_open = !env.get("SAP_READ_ONLY").is_some_and(dosya::is_true);
        // Önce izin kapanır, sonra süre silinir: arada kalırsa süresi dolmuş kaydı yine kapalı sayılır.
        dosya::set_env_value(&file, "SAP_READ_ONLY", "true").and_then(|_| dosya::set_env_value(&file, WRITE_UNTIL, "")).is_ok() && was_open
    }).collect()
}

/// .env'deki SAP_READ_ONLY değerini değiştirir (önce yedek alır). --read-only bayraklı sunucular kilitlidir.
/// `hours`: yazma izni açılırken süresi; yoksa siz kapatana kadar açık kalır.
pub fn set_read_only(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, value: bool, hours: Option<u32>) -> Result<(), String> {
    if hours.is_some_and(|h| h == 0 || h > 24) {
        return Err("Süre 1 ile 24 saat arasında olmalı.".into());
    }
    let c = find(mcp_dir, id)?;
    let s = find_system(&c, system)?;
    if s.launcher == adt::LAUNCHER {
        if hours.is_some() && !value {
            // Süreyi vsp-baslat yalnızca .env ile çalışan vsp'de izler; izin sessizce süresiz kalmasın.
            return Err("sap-adt ile bağlanan sistemde yazma izni süreli açılamaz.".into());
        }
        return adt::set_read_only(mcp_dir, kokpit_dir, id, system, value);
    }
    if s.read_only_source != "env" {
        return Err(format!("{system} için salt okunur ayarı .mcp.json'da sabit; kokpitten değiştirilemez."));
    }
    let file = mcp_dir.join(id).join(".env");
    if dosya::read_env(&file).has_plain_password {
        // Yedek, şifrenin bir kopyasını daha oluştururdu.
        return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
    }
    dosya::backup(kokpit_dir, id, &file)?;
    let until = hours.filter(|_| !value).map(|h| (now_secs() + i64::from(h) * 3600).to_string()).unwrap_or_default();
    if value {
        dosya::set_env_value(&file, "SAP_READ_ONLY", "true")?;
    }
    // Süre, izinden önce yazılır: izin süresiz açık kalmasın.
    if !until.is_empty() || dosya::read_env(&file).get(WRITE_UNTIL).is_some() {
        dosya::set_env_value(&file, WRITE_UNTIL, &until)?;
    }
    if !value {
        dosya::set_env_value(&file, "SAP_READ_ONLY", "false")?;
    }
    Ok(())
}

/// CLAUDE.md'yi kaydeder (önce yedek alır). `old`: düzenlemeye başlanan metin; dosya bu sırada değiştiyse yazılmaz.
pub fn save_rules(mcp_dir: &Path, kokpit_dir: &Path, id: &str, old: &str, new: &str) -> Result<(), String> {
    find(mcp_dir, id)?;
    let path = mcp_dir.join(id).join("CLAUDE.md");
    let now = dosya::read_text(&path).ok_or("CLAUDE.md okunamadı.")?;
    let plain = |s: &str| s.replace("\r\n", "\n");
    if plain(&now) != plain(old) {
        return Err("CLAUDE.md bu sırada başka bir yerde değişti. Metninizi kopyalayın, vazgeçip yeniden açın.".into());
    }
    if new.trim().is_empty() {
        return Err("Kurallar boş olamaz.".into());
    }
    let text = if now.contains("\r\n") { plain(new).replace('\n', "\r\n") } else { plain(new) };
    if text == now {
        return Ok(());
    }
    dosya::backup(kokpit_dir, id, &path)?;
    dosya::write_safe(&path, &text).map_err(|e| format!("CLAUDE.md yazılamadı: {e}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn system(user: &str, user_locked: bool) -> System {
        System {
            name: "SAP-Prod".into(),
            url: String::new(),
            client: String::new(),
            dil: String::new(),
            sid: String::new(),
            user: user.into(),
            user_locked,
            read_only: true,
            read_only_source: "flag".into(),
            insecure: false,
            transportable: false,
            packages: vec![],
            cred_target: None,
            cred_saved: false,
            cred_user: String::new(),
            plain_password: false,
            launcher: "exe".into(),
            live: true,
            ca_file: String::new(),
            ca_pin: String::new(),
            bilgi: None,
            giris_red: false,
        }
    }

    pub(crate) fn baglanti(url: &str, client: &str, target: &str) -> System {
        System { url: url.into(), client: client.into(), cred_target: Some(target.into()), ..system("", false) }
    }

    #[test]
    fn kurallar_kaydedilir() {
        let d = Gecici::new("kural");
        kur(&d, "A", Some(WS), Some(MCP), Some("SAP_URL=https://a"));
        let (k, f) = (d.0.join("_kokpit"), d.0.join("A").join("CLAUDE.md"));
        fs::write(&f, "a\r\nb\r\n").unwrap();
        save_rules(&d.0, &k, "A", "a\nb\n", "a\nc\n").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "a\r\nc\r\n");
        assert!(save_rules(&d.0, &k, "A", "a\nb\n", "x").unwrap_err().contains("başka bir yerde"));
        assert!(save_rules(&d.0, &k, "A", "a\nc\n", " ").is_err());
        let b = dosya::backups(&k.join("yedek").join("A"));
        assert_eq!((b.len(), b[0].file.as_str()), (1, "CLAUDE.md"));
        crate::yedek::restore(&d.0, &k, "A", &b[0].name).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "a\r\nb\r\n");
    }

    /// Geçici MCP klasöründe bir müşteri oluşturur; None verilen dosya yazılmaz.
    fn kur(d: &Gecici, id: &str, ws: Option<&str>, mcp: Option<&str>, env: Option<&str>) -> Customer {
        let dir = d.0.join(id);
        fs::create_dir_all(&dir).unwrap();
        for (ad, icerik) in [("x.code-workspace", ws), (".mcp.json", mcp), (".env", env)] {
            if let Some(t) = icerik {
                fs::write(dir.join(ad), t).unwrap();
            }
        }
        find(&d.0, id).unwrap()
    }

    const WS: &str = r#"{"settings":{"window.title":"[X - MÜŞTERİ] a"}}"#;
    const MCP: &str = r#"{"mcpServers":{
        "Dev":{"command":"C:\\a\\vsp-baslat.exe","args":["SAP-Kokpit:_Yok:Dev","vsp.exe","--allowed-packages","ZPP"]},
        "Url":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:_Yok:Url","vsp.exe","--url","https://b","--insecure"]},
        "Prod":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:_Yok:Prod","vsp.exe","--url","https://c","--read-only"]}}}"#;

    #[test]
    fn saglam_musteri_okunur() {
        let d = Gecici::new("saglam");
        let env = "SAP_URL=https://a\nSAP_READ_ONLY=true # not\nSAP_ALLOW_TRANSPORTABLE_EDITS=true\n";
        let c = kur(&d, "A", Some(WS), Some(MCP), Some(env));
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let s = |n: &str| find_system(&c, n).unwrap();
        assert_eq!((s("Dev").url.as_str(), s("Url").url.as_str()), ("https://a", "https://b"));
        // --url verilmiş sunucuda da .env'deki salt okunur ayarı geçerlidir.
        assert!(s("Url").read_only && s("Url").read_only_source == "env");
        assert_eq!(s("Prod").read_only_source, "flag");
        assert!(s("Url").insecure && !s("Dev").insecure && s("Dev").transportable);
    }

    #[test]
    fn rfc_kaydi_taninir() {
        let d = Gecici::new("rfc-kayit");
        let kayit = |ad: &str| format!(r#""{ad}":{{"command":"C:\\k\\vsp-baslat.exe","args":["SAP-Kokpit:_Yok:{ad}","--sap-rfc","--url","http://dev.ornek.local:8000","--client","100","--insecure","--read-only","--expect","ABC.100","--language","TR"]}}"#);
        let mcp = format!(r#"{{"mcpServers":{{{},{}}}}}"#, kayit("SAP-Dev"), kayit("SAP-Prod"));
        // Klasördeki vsp ayarları bu bağlantıyı etkilemez.
        let c = kur(&d, "A", Some(WS), Some(&mcp), Some("SAP_URL=https://a\nSAP_READ_ONLY=false\nSAP_ALLOW_TRANSPORTABLE_EDITS=true\n"));
        let s = find_system(&c, "SAP-Dev").unwrap();
        assert_eq!((s.launcher.as_str(), s.read_only, s.read_only_source.as_str(), s.transportable), (RFC, true, "flag", false));
        assert_eq!((s.url.as_str(), s.client.as_str(), s.sid.as_str(), s.dil.as_str()), ("http://dev.ornek.local:8000", "100", "ABC", "TR"));
        assert_eq!(s.cred_target.as_deref(), Some("SAP-Kokpit:_Yok:SAP-Dev"));
        assert!(is_rfc(&c) && find_system(&c, "SAP-Prod").unwrap().live);
        assert!(!c.problems.iter().any(|p| p.contains("onay sorulamıyor") || p.contains("yönetmiyor")), "{:?}", c.problems);
    }

    #[test]
    fn vscode_eklentisi_hata_sayilmaz() {
        let d = Gecici::new("eklenti");
        let ws = |ad: &str| format!(r#"{{"settings":{{"abapfs.remote":{{"{ad}":{{"client":"200"}}}}}}}}"#);
        let mcp = |url: &str| format!(r#"{{"mcpServers":{{"abap-remote-fs":{{"type":"http","url":"{url}"}}}}}}"#);
        let yerel = mcp("http://localhost:4852/mcp");
        let c = kur(&d, "A", Some(&ws("Firma_Dev")), Some(&yerel), None);
        assert!(c.problems.is_empty() && c.systems.is_empty(), "{:?}", c.problems);
        assert_eq!(c.eklenti, ["Firma_Dev · client 200"]);
        assert_eq!(kur(&d, "B", Some(WS), Some(&yerel), None).eklenti, ["abap-remote-fs"]);
        // Canlı bağlantı ve bilinmeyen adres hâlâ uyarı verir.
        assert!(kur(&d, "C", Some(&ws("Firma_Canli")), Some(&yerel), None).problems[0].contains("canlı sistem"));
        assert_eq!(kur(&d, "D", Some(WS), Some(&mcp("https://sap.example/mcp")), None).problems.len(), 1);
    }

    #[test]
    fn bozuk_ayarlar_bildirilir() {
        let d = Gecici::new("bozuk");
        let sorun = |c: Customer, t: &str| assert!(c.problems.iter().any(|p| p.contains(t)), "{t}: {:?}", c.problems);
        let ws_yok = kur(&d, "WsYok", None, Some(MCP), Some("SAP_URL=https://a"));
        assert!(ws_yok.systems.len() == 3);
        sorun(ws_yok, "Workspace dosyası (.code-workspace) yok");
        sorun(kur(&d, "WsBozuk", Some("{"), Some(MCP), Some("SAP_URL=https://a")), "Workspace dosyası okunamadı");
        sorun(kur(&d, "McpBozuk", Some(WS), Some("{"), None), ".mcp.json okunamadı");
        sorun(kur(&d, "McpYok", Some(WS), None, None), ".mcp.json yok");
        sorun(kur(&d, "Yorum", Some(WS), Some(&format!("// not\n{MCP}")), Some("SAP_URL=https://a")), "yorum");
        sorun(kur(&d, "EnvYok", Some(WS), Some(MCP), None), "Dev: .env dosyasında SAP_URL yok");
        sorun(kur(&d, "Baska", Some(WS), Some(r#"{"mcpServers":{"X":{"command":"npx"}}}"#), None), "X: bu sunucuyu");
        fs::create_dir_all(d.0.join("_kokpit")).unwrap();
        assert_eq!(scan(&d.0).len(), 7);
        // Kokpit'in eklemediği klasörler listeye girmez.
        for f in ["node_modules/x/package.json", "node_modules/.mcp.json", "baska/proje/a.txt", "bos/.claude/x"] {
            let p = d.0.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "{}").unwrap();
        }
        assert_eq!(scan(&d.0).len(), 7);
        for id in ["_kokpit", "..", "", "A\\..\\WsYok", "Olmayan"] {
            assert!(find(&d.0, id).is_err(), "{id}");
        }
    }

    #[test]
    fn kayitlar_dosyaya_yazilir_ve_yedeklenir() {
        let d = Gecici::new("kayit");
        kur(&d, "A", Some(WS), Some(MCP), Some("SAP_URL=https://a\nSAP_READ_ONLY=false\n"));
        let k = d.0.join("_kokpit");
        set_packages(&d.0, &k, "A", "Dev", &["zmm".into()]).unwrap();
        set_read_only(&d.0, &k, "A", "Dev", true, None).unwrap();
        assert!(set_read_only(&d.0, &k, "A", "Prod", false, None).is_err());
        let c = find(&d.0, "A").unwrap();
        assert_eq!(c.systems[0].packages, ["ZMM"]);
        assert!(c.systems.iter().all(|s| s.read_only));
        assert_eq!(fs::read_dir(k.join("yedek").join("A")).unwrap().count(), 2);
    }

    #[test]
    fn yazma_izni_suresi_dolunca_kapanir() {
        let d = Gecici::new("sure");
        kur(&d, "A", Some(WS), Some(MCP), Some("SAP_URL=https://a\nSAP_READ_ONLY=true\n"));
        let k = d.0.join("_kokpit");
        assert!(set_read_only(&d.0, &k, "A", "Dev", false, Some(0)).is_err() && set_read_only(&d.0, &k, "A", "Dev", false, Some(25)).is_err());
        set_read_only(&d.0, &k, "A", "Dev", false, Some(2)).unwrap();
        let c = find(&d.0, "A").unwrap();
        let left = c.yazma_bitis.unwrap() / 1000 - now_secs();
        assert!((7190..=7200).contains(&left) && !c.systems[0].read_only);
        assert!(expire_writes(&d.0, &k).is_empty());

        // Süre dolunca Kokpit kapatmadan önce bile salt okunur görünür; bozuk süre de dolmuş sayılır.
        let env = d.0.join("A").join(".env");
        for t in ["1000", "bozuk"] {
            fs::write(&env, format!("SAP_URL=https://a\nSAP_READ_ONLY=false\nKOKPIT_YAZMA_BITIS={t}\n")).unwrap();
            assert!(find(&d.0, "A").unwrap().systems[0].read_only);
            assert_eq!(expire_writes(&d.0, &k), ["A"]);
            let t = fs::read_to_string(&env).unwrap();
            assert!(t.contains("SAP_READ_ONLY=true\nKOKPIT_YAZMA_BITIS=\n"), "{t}");
            assert!(expire_writes(&d.0, &k).is_empty());
        }
        // Süresiz izin.
        set_read_only(&d.0, &k, "A", "Dev", false, None).unwrap();
        assert!(find(&d.0, "A").unwrap().yazma_bitis.is_none() && expire_writes(&d.0, &k).is_empty());
    }

    #[test]
    fn acik_sifreli_env_yedeklenmez() {
        let d = Gecici::new("acik");
        kur(&d, "A", Some(WS), Some(MCP), Some("SAP_URL=https://a\nSAP_PASSWORD=x\n"));
        let k = d.0.join("_kokpit");
        for s in ["Dev", "Url"] {
            assert!(set_read_only(&d.0, &k, "A", s, true, None).is_err());
        }
        assert!(!k.exists());
    }

    fn paketler(l: &[&str]) -> Result<Vec<String>, String> {
        normalize_packages(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn paket_adlari_duzeltilir() {
        assert_eq!(paketler(&[" zpp ", "ZPP", "", "z*", "$tmp", "/ABC/X"]).unwrap(), ["ZPP", "Z*", "$TMP", "/ABC/X"]);
    }

    #[test]
    fn tum_paketler_yalniz_basina_secilir() {
        assert_eq!(paketler(&[" * "]).unwrap(), ["*"]);
        assert!(paketler(&["ZPP", "*"]).is_err() && paketler(&["**"]).is_err());
    }

    #[test]
    fn kisitsiz_veya_gecersiz_paket_reddedilir() {
        for l in [&[][..], &["", " "], &["ZPP", "**"], &["ZPP,ZMM"], &["Z-X"]] {
            assert!(paketler(l).is_err(), "{l:?}");
        }
    }

    #[test]
    fn kullanici_onceligi_bayrak_kasa_env() {
        assert_eq!(effective_user(Some("BAYRAK"), "kasa", "env"), "BAYRAK");
        assert_eq!(effective_user(None, "kasa", "env"), "kasa");
        assert_eq!(effective_user(None, "", "env"), "env");
    }

    #[test]
    fn sabit_kullanici_degistirilemez() {
        let s = system("DANISMAN", true);
        assert!(check_user(&s, "danisman").is_ok());
        assert!(check_user(&s, "BASKASI").is_err());
        assert!(check_user(&system("DANISMAN", false), "BASKASI").is_ok());
    }
}
