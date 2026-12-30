//! Yeni SAP sistemi ekleme: müşteri klasörünü kurar veya var olan müşteriye ikinci bağlantı ekler.

use crate::{adt, ayar, bilgi, dosya, esitle, kit, kurulum, musteri};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const START_SCRIPT: &str = include_str!("../sablon/start-claude.ps1");
/// Müşteri renkleri: birbirinden ayırt edilebilir ki pencereler karışmasın.
pub const COLORS: [&str; 14] = [
    "#dc2626", "#facc15", "#7c3aed", "#06b6d4", "#16a34a", "#ea580c", "#ec4899", "#78350f", "#1e3a8a", "#d4d4d8",
    "#0e7490", "#1d4ed8", "#047857", "#4338ca",
];

#[derive(Deserialize, Clone)]
pub struct NewSystem {
    /// Müşteri adı (Türkçe olabilir); klasör adı bundan türetilir.
    pub musteri: String,
    /// Sistemin SAP GUI'deki adı; elle girildiyse boş. Yalnızca canlı sistemi tanımak için kullanılır.
    #[serde(default)]
    pub ad: String,
    /// "Dev" | "Test" | "Prod"
    pub rol: String,
    pub url: String,
    /// Boş olabilir; doluysa vsp yalnızca bu sisteme bağlanır (--expect).
    pub sid: String,
    pub client: String,
    pub kullanici: String,
    /// Boşsa sonradan "Şifre gir" ile girilir.
    pub sifre: String,
    pub paketler: Vec<String>,
    /// SAP oturum dili (ör. TR); boşsa TR.
    #[serde(default)]
    pub dil: String,
    /// Boşsa ADT; "rfc" ise ADT'si olmayan sistem (SOAP-RFC, salt okunur, paket gerekmez).
    #[serde(default)]
    pub tur: String,
}

#[derive(Serialize, Debug)]
pub struct Added {
    pub id: String,
    pub sistem: String,
    /// Şifre kasaya yazılamadıysa nedeni.
    pub uyari: Option<String>,
    /// Müşterinin ilk sistemi: klasör bu eklemeyle oluştu veya bağlantısı yoktu.
    #[serde(skip)]
    pub yeni: bool,
    /// Klasörde önceden, Kokpit'in yazmadığı bir CLAUDE.md vardı.
    #[serde(skip)]
    pub kendi_kurali: bool,
    /// Kurulumun notları (ör. neden vsp'de kaldığı).
    pub notlar: Vec<String>,
}

/// Klasör adı: Türkçe harfler sadeleşir, kalanlar tire olur ("İğde A.Ş." -> "Igde-A-S").
pub fn folder_name(name: &str) -> Result<String, String> {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = match c {
            'ç' => 'c', 'Ç' => 'C', 'ğ' => 'g', 'Ğ' => 'G', 'ı' => 'i', 'İ' => 'I',
            'ö' => 'o', 'Ö' => 'O', 'ş' => 's', 'Ş' => 'S', 'ü' => 'u', 'Ü' => 'U',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || !(out.is_empty() || out.ends_with('-')) {
            out.push(c);
        }
    }
    let out = out.trim_end_matches('-').to_string();
    let up = out.to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&up.as_str())
        || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")) && up.ends_with(|c: char| c.is_ascii_digit()));
    if out.is_empty() || out.len() > 40 || reserved {
        return Err("Müşteri adı geçersiz: harf veya rakam içermeli, en çok 40 karakter olmalı.".into());
    }
    Ok(out)
}

pub fn upper_tr(s: &str) -> String {
    s.trim().replace('i', "İ").replace('ı', "I").to_uppercase()
}

fn check_host(host: &str) -> Result<(), String> {
    let ok = !host.is_empty() && !host.starts_with('-') && host.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !ok {
        return Err("Sunucu adresi geçersiz. Örnek: 10.0.0.5 veya https://sunucu:44300".into());
    }
    if host.to_lowercase().ends_with(".cloud.sap") {
        return Err("Bu bir Public Cloud adresi. Public Cloud sistemleri VS Code eklentisiyle bağlanır, buradan eklenemez.".into());
    }
    Ok(())
}

/// `https://sunucu:port` biçimine indirger (yol varsa atılır).
pub fn normalize_url(url: &str) -> Result<String, String> {
    let bad = || "Adres geçersiz. Örnek: https://10.0.0.5:44300".to_string();
    let (scheme, rest) = url.trim().split_once("://").ok_or_else(bad)?;
    let scheme = scheme.to_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(bad());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(bad)?),
        None => (authority, if scheme == "https" { 443 } else { 80 }),
    };
    check_host(host)?;
    Ok(format!("{scheme}://{host}:{port}"))
}

/// Programla gelen ve klasörlerdeki vsp.exe'lerden en yenisi.
pub fn find_vsp(mcp_dir: &Path) -> Option<PathBuf> {
    fs::read_dir(mcp_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .chain([kurulum::program_dir(&mcp_dir.join("_kokpit"))])
        .map(|p| p.join("tools").join("vsp").join("vsp.exe"))
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
}

#[derive(Serialize, Debug)]
pub struct Address {
    pub url: String,
    /// ADT bu adreste yanıt verdi. false ise adres yalnızca tahmindir (ör. VPN kapalı).
    pub bulundu: bool,
}

/// Elle yazılan veya SAP GUI'den gelen sunucunun ADT adresini bulur. Giriş yapılmaz.
pub fn detect(mcp_dir: &Path, server: &str, instance: &str) -> Result<Address, String> {
    let server = server.trim();
    if server.contains("://") {
        return Ok(Address { url: normalize_url(server)?, bulundu: false });
    }
    let (host, port) = match server.split_once(':') {
        Some((h, p)) => (h, Some(p.parse::<u16>().map_err(|_| "Port geçersiz.")?)),
        None => (server, None),
    };
    check_host(host)?;
    // 32NN bir SAP GUI portudur: yalnızca örnek numarasını verir.
    let nn = match port {
        Some(p) if (3200..3300).contains(&p) => p - 3200,
        _ => instance.parse::<u16>().ok().filter(|n| *n < 100).unwrap_or(0),
    };
    let https = 44300 + nn;
    let mut ports = vec![https, 443, 8443, 8000 + nn];
    if let Some(p) = port.filter(|p| !(3200..3300).contains(p)) {
        ports.insert(0, p);
    }
    let fallback = port.filter(|p| !(3200..3300).contains(p)).unwrap_or(https);
    let guess = Address { url: format!("https://{host}:{fallback}"), bulundu: false };
    let Some(vsp) = find_vsp(mcp_dir) else { return Ok(guess) };

    // vsp, IP'yi SAP GUI listesindeki benzer bir sistemle karıştırabiliyor; liste ondan gizlenir (boş APPDATA).
    let empty = std::env::temp_dir().join("sap-kokpit-bos");
    fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(vsp);
    cmd.args(["detect", host, "--insecure", "--json"]).current_dir(&empty).env("APPDATA", &empty).creation_flags(CREATE_NO_WINDOW);
    for p in &ports {
        cmd.args(["--port", &p.to_string()]);
    }
    let out = cmd.output().map_err(|e| format!("Adres aranamadı: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    Ok(pick_address(&v, host, &ports).map(|url| Address { url, bulundu: true }).unwrap_or(guess))
}

/// vsp detect çıktısından, istenen sunucuya ait ve ADT yanıtı veren ilk portu seçer.
fn pick_address(v: &Value, host: &str, ports: &[u16]) -> Option<String> {
    if v["host"].as_str()? != host {
        return None;
    }
    let found = v["findings"].as_array()?;
    let hit = ports.iter().find_map(|p| found.iter().find(|f| f["kind"] == "adt" && f["port"] == *p))?;
    normalize_url(hit["url"].as_str()?).ok()
}

pub fn check_client(client: &str) -> Result<(), String> {
    if client.len() != 3 || !client.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Client üç haneli olmalı (ör. 100).".into());
    }
    Ok(())
}

/// SID boş olabilir.
pub fn check_sid(sid: &str) -> Result<(), String> {
    if !sid.is_empty() && (sid.len() != 3 || !sid.bytes().all(|b| b.is_ascii_alphanumeric())) {
        return Err("SID üç karakter olmalı (ör. DS4).".into());
    }
    Ok(())
}

pub const DEFAULT_LANGUAGE: &str = "TR";

/// SAP oturum dili: iki harfli ISO kodu. Boşsa TR.
pub fn check_language(lang: &str) -> Result<String, String> {
    let lang = lang.trim().to_ascii_uppercase();
    if lang.is_empty() {
        return Ok(DEFAULT_LANGUAGE.into());
    }
    if lang.len() != 2 || !lang.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("Dil iki harfli olmalı (ör. TR, EN).".into());
    }
    Ok(lang)
}

fn validate(r: &NewSystem) -> Result<NewSystem, String> {
    let mut r = r.clone();
    r.url = normalize_url(&r.url)?;
    r.client = r.client.trim().to_string();
    r.kullanici = r.kullanici.trim().to_string();
    r.sid = r.sid.trim().to_uppercase();
    r.dil = check_language(&r.dil)?;
    check_client(&r.client)?;
    if r.kullanici.is_empty() || r.kullanici.chars().any(|c| c.is_whitespace() || c.is_control() || "\"'#=".contains(c)) {
        return Err("Kullanıcı adı boş olamaz; boşluk veya tırnak içeremez.".into());
    }
    check_sid(&r.sid)?;
    if !["Dev", "Test", "Prod"].contains(&r.rol.as_str()) {
        return Err("Sistem türü geçersiz.".into());
    }
    if r.rol != "Prod" && kasa::is_live(&r.ad) {
        return Err(format!("\"{}\" canlı bir sistem; türü Canlı olmalı.", r.ad));
    }
    r.paketler = match r.tur.as_str() {
        musteri::RFC => vec![],
        "" => musteri::normalize_packages(&r.paketler)?,
        _ => return Err("Bağlantı türü geçersiz.".into()),
    };
    Ok(r)
}

/// .mcp.json sunucu kaydı. `own` ise bağlantı bilgisi bayraklarla verilir ve sunucu salt okunurdur;
/// değilse .env'den okunur.
fn server_entry(kokpit_dir: &Path, dir: &Path, target: &str, r: &NewSystem, own: bool) -> Value {
    let p = |p: PathBuf| p.to_string_lossy().to_string();
    let rfc = r.tur == musteri::RFC;
    let mut args = vec![target.to_string(), if rfc { musteri::RFC_FLAG.into() } else { p(dir.join("tools").join("vsp").join("vsp.exe")) }];
    let mut add = |l: &[&str]| args.extend(l.iter().map(|s| s.to_string()));
    if own {
        add(&["--url", &r.url, "--client", &r.client, "--insecure", "--read-only"]);
    }
    if !rfc {
        add(&["--allowed-packages", &r.paketler.join(",")]);
    }
    if !r.sid.is_empty() {
        // Kullanıcı yazılmaz: şifre penceresinden kullanıcı değişince bağlantı reddedilirdi.
        add(&["--expect", &format!("{}.{}", r.sid, r.client)]);
    }
    add(&["--language", &r.dil]);
    json!({ "command": p(kurulum::program_dir(kokpit_dir).join("vsp-baslat.exe")), "args": args })
}

fn env_values(r: &NewSystem) -> [(&'static str, String); 3] {
    [("SAP_URL", r.url.clone()), ("SAP_CLIENT", r.client.clone()), ("SAP_USER", r.kullanici.clone())]
}

fn env_text(r: &NewSystem, own: bool) -> String {
    let mut env = String::new();
    if !own {
        for (k, v) in env_values(r) {
            env += &format!("{k}={v}\n");
        }
        env += "SAP_INSECURE=true\n";
    }
    env + "SAP_READ_ONLY=true\nSAP_ALLOW_TRANSPORTABLE_EDITS=true\n"
}

pub fn write(path: &Path, text: &str) -> Result<(), String> {
    dosya::write_safe(path, text).map_err(|e| format!("{} yazılamadı: {e}", path.file_name().unwrap_or_default().to_string_lossy()))
}

pub fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default() + "\n"
}

pub fn copy_vsp(from: &Path, dir: &Path) -> Result<(), String> {
    let to = dir.join("tools").join("vsp");
    fs::create_dir_all(&to).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    fs::copy(from, to.join("vsp.exe")).map_err(|e| format!("vsp.exe kopyalanamadı: {e}"))?;
    let sums = from.with_file_name("checksums.txt");
    if sums.exists() {
        let _ = fs::copy(sums, to.join("checksums.txt"));
    }
    Ok(())
}

fn role_text(rol: &str) -> &'static str {
    match rol {
        "Prod" => "canlı sistem",
        "Test" => "test sistemi",
        _ => "geliştirme sistemi",
    }
}

fn rules_text(id: &str, server: &str, target: &str, r: &NewSystem, own: bool) -> String {
    let place = if own { "`.mcp.json` dosyasında" } else { "bu klasördeki `.env` dosyasında" };
    let last = if r.tur == musteri::RFC {
        format!("{RFC_LINE}\n")
    } else {
        format!("{PACKAGE_LINE}{}.\n", package_text(&r.paketler))
    };
    format!(
        "# {id}: Proje Kuralları\n\nBu dosya yalnızca bu sisteme özgü bilgileri içerir.\n\n\
         ## Sistem\n- Bağlantı: MCP sunucusu `{server}` ({}), client {}. Bağlantı bilgileri {place}; şifre Windows kasasında (`{target}`), SAP Kokpit'ten değiştirilir. Erişim için VPN gerekebilir.\n\
         {last}",
        role_text(&r.rol), r.client
    )
}

pub const RFC_LINE: &str = "- ADT'si olmayan sistem: bağlantı SOAP-RFC ile yalnızca okur, salt okunurdur.";
const PACKAGE_LINE: &str = "- İzin verilen paketler: ";
const SERVER_LINES: [&str; 2] = ["- Bağlantı: MCP sunucusu `", "- Ek bağlantı: MCP sunucusu `"];

fn package_text(packages: &[String]) -> String {
    if packages == [musteri::ALL_PACKAGES] {
        "tümü (paket kısıtı yok)".to_string()
    } else {
        packages.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")
    }
}

/// `CLAUDE.md` içinde Kokpit'in yazdığı bağlantı ve paket satırlarını bugünkü ayara göre yeniler.
pub fn refresh_rules(md: &str, c: &musteri::Customer) -> String {
    let adt: Vec<&musteri::System> = c.systems.iter().filter(|s| s.launcher == adt::LAUNCHER).collect();
    let main = adt.first().copied().or_else(|| c.systems.iter().find(|s| !s.live && s.read_only_source != "flag")).or_else(|| c.systems.first());
    let Some(main) = main else { return md.to_string() };
    let joined = format!("- Bağlantı: MCP sunucusu `{}`; sistemler `.sap-adt/config.json` dosyasındadır: {}.", adt::SERVER,
        adt.iter().map(|s| format!("`{}` (client {})", s.name, s.client)).collect::<Vec<_>>().join(", "));
    let mut written = false;
    md.split_inclusive('\n').filter_map(|line| {
        let text = line.trim_end_matches(['\r', '\n']);
        let eol = &line[text.len()..];
        // Yalnızca Kokpit'in biçimindeki paket satırı: elle yazılmış cümle kalır.
        if let Some(v) = text.strip_prefix(PACKAGE_LINE) {
            let ours = v.ends_with('.') && (v.starts_with('`') || v.starts_with(&package_text(&[musteri::ALL_PACKAGES.to_string()]))) && !main.packages.is_empty();
            return Some(if ours { format!("{PACKAGE_LINE}{}.{eol}", package_text(&main.packages)) } else { line.to_string() });
        }
        let name = SERVER_LINES.iter().find_map(|p| text.strip_prefix(p)).and_then(|r| r.split('`').next());
        // sap-adt müşterisinde kalmayan vsp sunucusunun satırı gider; yerine bir kez sap-adt satırı yazılır.
        match name {
            Some(n) if !adt.is_empty() && !c.systems.iter().any(|s| s.name == n && s.launcher != adt::LAUNCHER) => {
                (!std::mem::replace(&mut written, true)).then(|| format!("{joined}{eol}"))
            }
            Some(n) => Some(c.systems.iter().find(|s| s.name == n).map_or(line.to_string(), |s| with_client(line, &s.client))),
            None => Some(line.to_string()),
        }
    }).collect()
}

/// Kokpit'in yazdığı bağlantı satırındaki ilk `, client 100` değerini yeniler.
fn with_client(line: &str, client: &str) -> String {
    const KEY: &str = "), client ";
    let at = line.find(KEY).map(|i| i + KEY.len()).filter(|i| line.get(*i..i + 3).is_some_and(|x| x.bytes().all(|b| b.is_ascii_digit())));
    at.map_or(line.to_string(), |i| format!("{}{client}{}", &line[..i], &line[i + 3..]))
}

/// Var olan CLAUDE.md'de "## Sistem" bölümünün sonuna satır ekler; bölüm yoksa dosyanın sonuna.
pub fn insert_rule(md: &str, line: &str) -> String {
    let mut lines: Vec<&str> = md.lines().collect();
    let start = lines.iter().position(|l| l.trim() == "## Sistem");
    let mut at = match start {
        Some(s) => lines.iter().skip(s + 1).position(|l| l.starts_with("## ") || l.starts_with(crate::bilgi::START_KEY)).map_or(lines.len(), |n| s + 1 + n),
        None => lines.len(),
    };
    while at > 0 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    lines.insert(at, line);
    let eol = if md.contains("\r\n") { "\r\n" } else { "\n" };
    lines.join(eol) + eol
}

pub fn add(
    mcp_dir: &Path,
    kokpit_dir: &Path,
    req: &NewSystem,
    save_password: impl Fn(&str, &str, &str) -> Result<(), String>,
) -> Result<Added, String> {
    let r = validate(req)?;
    let all = musteri::scan(mcp_dir);
    // Elle açılmış klasörün adı Kokpit'in adlandırmasına uymayabilir (ör. boşluklu): önce olduğu gibi aranır.
    let exact = all.iter().find(|c| c.id == r.musteri.trim());
    let folder = if exact.is_some() { String::new() } else { folder_name(&r.musteri)? };
    let existing = exact.or_else(|| all.iter().find(|c| c.id.eq_ignore_ascii_case(&folder)));
    // Bağlantısı olmayan klasöre eklenen ilk sistem, yeni müşteri gibi kurulur.
    let yeni = existing.is_none_or(|c| c.systems.is_empty());
    let own_rules = existing.is_some_and(|c| c.has_rules);
    let (id, sistem) = match existing {
        Some(c) => (c.id.clone(), add_to_existing(mcp_dir, kokpit_dir, c, &r)?),
        None => {
            let colors: Vec<String> = all.iter().map(|c| c.color.to_lowercase()).collect();
            let sistem = create_folder(mcp_dir, kokpit_dir, &folder, &r, &colors)?;
            (folder, sistem)
        }
    };
    let uyari = if r.sifre.is_empty() {
        None
    } else {
        save_password(&kasa::target(&id, &sistem), &r.kullanici, &r.sifre).err()
    };
    Ok(Added { id, sistem, uyari, yeni, kendi_kurali: own_rules, notlar: vec![] })
}

fn create_folder(mcp_dir: &Path, kokpit_dir: &Path, id: &str, r: &NewSystem, used: &[String]) -> Result<String, String> {
    let dir = mcp_dir.join(id);
    if dir.exists() {
        return Err(format!("{id} adında bir klasör veya dosya var; başka bir müşteri adı yazın."));
    }
    let vsp = if r.tur == musteri::RFC { None } else { Some(find_vsp(mcp_dir).ok_or("vsp.exe hiçbir müşteri klasöründe bulunamadı.")?) };
    // Önce geçici klasörde kur: yarım kalan bir müşteri klasörü oluşmasın.
    let tmp = mcp_dir.join(format!(".{id}.kokpit-gecici"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp).map_err(|e| format!("Önceki yarım kurulum temizlenemedi: {e}"))?;
    }
    let result = fill_folder(&tmp, &dir, kokpit_dir, id, r, used, vsp.as_deref())
        .and_then(|s| fs::rename(&tmp, &dir).map(|_| s).map_err(|e| format!("Klasör oluşturulamadı: {e}")));
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result
}

fn fill_folder(tmp: &Path, dir: &Path, kokpit_dir: &Path, id: &str, r: &NewSystem, used: &[String], vsp: Option<&Path>) -> Result<String, String> {
    if let Some(vsp) = vsp {
        copy_vsp(vsp, tmp)?;
    }
    fs::create_dir_all(tmp.join(".claude")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    // Test ve canlı sistemler .env yerine bayraklarla, kilitli salt okunur tanımlanır.
    let rfc = r.tur == musteri::RFC;
    let own = rfc || r.rol != "Dev";
    let server = format!("SAP-{}", r.rol);
    let target = kasa::target(id, &server);

    if !rfc {
        write(&tmp.join(".env"), &env_text(r, own))?;
    }

    let mut servers = serde_json::Map::new();
    servers.insert(server.clone(), server_entry(kokpit_dir, dir, &target, r, own));
    write(&tmp.join(".mcp.json"), &pretty(&json!({ "mcpServers": servers })))?;
    write(
        &tmp.join(".claude").join("settings.local.json"),
        &pretty(&json!({ "enabledMcpjsonServers": [server], "enableAllProjectMcpServers": true })),
    )?;
    write(&tmp.join("CLAUDE.md"), &rules_text(id, &server, &target, r, own))?;
    if !rfc {
        write(&tmp.join("start-claude.ps1"), START_SCRIPT)?;
    }

    write_workspace(tmp, kokpit_dir, id, &r.musteri, used)?;
    Ok(server)
}

fn write_workspace(dir: &Path, kokpit_dir: &Path, id: &str, label: &str, used: &[String]) -> Result<(), String> {
    let color = random_color(&COLORS, used);
    let title = format!("[{}]", upper_tr(label).replace(['[', ']'], ""));
    let mut ws = json!({
        "folders": [{ "path": "." }],
        "settings": { "window.title": format!("{title} ${{activeEditorShort}}") }
    });
    apply_color(&mut ws, &color, ayar::painting(kokpit_dir));
    write(&dir.join(format!("{id}.code-workspace")), &pretty(&ws))
}

/// Workspace dosyası olmayan müşteriye yenisini yazar.
pub fn create_workspace(mcp_dir: &Path, kokpit_dir: &Path, id: &str) -> Result<(), String> {
    let dir = mcp_dir.join(id);
    if musteri::workspace_file(&dir).is_some() {
        return Ok(());
    }
    let used: Vec<String> = musteri::scan(mcp_dir).into_iter().map(|c| c.color).collect();
    write_workspace(&dir, kokpit_dir, id, id, &used)
}

fn add_to_existing(mcp_dir: &Path, kokpit_dir: &Path, c: &musteri::Customer, r: &NewSystem) -> Result<String, String> {
    if c.cloud.is_some() {
        return Err(format!("{} bir Public Cloud müşterisi; on-premise sistem için başka bir müşteri adı yazın.", c.id));
    }
    let rfc = r.tur == musteri::RFC;
    if !c.systems.is_empty() && musteri::is_rfc(c) != rfc {
        return Err(if rfc {
            format!("{} müşterisinin sistemlerine ADT ile bağlanılıyor; ADT'siz sistem için başka bir müşteri adı yazın.", c.id)
        } else {
            format!("{} ADT'siz (SOAP-RFC) bir müşteri; ADT ile bağlanılan sistem için başka bir müşteri adı yazın.", c.id)
        });
    }
    let same_host = |s: &&musteri::System| normalize_url(&s.url).is_ok_and(|u| u.eq_ignore_ascii_case(&r.url));
    if let Some(s) = c.systems.iter().filter(same_host).find(|s| s.client == r.client) {
        return Err(format!("Bu sistem zaten ekli: {} · {}", c.id, s.name));
    }
    // Canlı sistem o sunucuya eklenmez; vsp'de kilitli salt okunur durur.
    if r.rol != "Prod" && c.systems.iter().any(|s| s.launcher == adt::LAUNCHER) {
        return adt::add_system(mcp_dir, kokpit_dir, &c.id, &r.rol, &r.url, &r.client, &r.kullanici, &r.dil);
    }
    let dir = mcp_dir.join(&c.id);
    let mcp_path = dir.join(".mcp.json");
    let new_file = !mcp_path.exists();
    let text = if new_file { Some(r#"{"mcpServers":{}}"#.to_string()) } else { dosya::read_text(&mcp_path) };
    let mut mcp: Value = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(|v: &Value| v["mcpServers"].is_object())
        .ok_or_else(|| format!("{} klasöründeki .mcp.json okunamadı; önce o düzeltilmeli.", c.id))?;
    let servers = mcp["mcpServers"].as_object_mut().ok_or("mcpServers yok")?;

    let mut server = format!("SAP-{}", r.rol);
    if servers.contains_key(&server) {
        // Aynı sistemin başka client'ı client ile, başka bir sistem SID ile ayrılır.
        if c.systems.iter().any(|s| same_host(&s)) {
            server = format!("{server}-{}", r.client);
        } else if !r.sid.is_empty() {
            server = format!("{server}-{}", r.sid);
        }
    }
    let base = server.clone();
    let mut n = 2;
    while servers.contains_key(&server) {
        server = format!("{base}-{n}");
        n += 1;
    }

    // .env tek bir sistemi tanımlar: boşsa geliştirme sistemi oraya, diğerleri bayraklarla ve salt okunur eklenir.
    let env_path = dir.join(".env");
    let env = dosya::read_env(&env_path);
    let first = c.systems.is_empty();
    let new_env = !rfc && first && !env_path.exists();
    let own = rfc || r.rol != "Dev" || (!env_path.exists() && !first) || env.get("SAP_URL").is_some_and(|u| !u.is_empty());
    if !own && env.has_plain_password {
        return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
    }
    if !rfc && !dir.join("tools").join("vsp").join("vsp.exe").exists() {
        copy_vsp(&find_vsp(mcp_dir).ok_or("vsp.exe hiçbir müşteri klasöründe bulunamadı.")?, &dir)?;
    }
    let target = kasa::target(&c.id, &server);
    servers.insert(server.clone(), server_entry(kokpit_dir, &dir, &target, r, own));

    if !new_file {
        dosya::backup(kokpit_dir, &c.id, &mcp_path)?;
    }
    if new_env {
        write(&env_path, &env_text(r, own))?;
    } else if !own {
        dosya::backup(kokpit_dir, &c.id, &env_path)?;
        for (k, v) in env_values(r) {
            dosya::set_env_value(&env_path, k, &v)?;
        }
        dosya::set_env_value(&env_path, "SAP_INSECURE", "true")?;
        dosya::set_env_value(&env_path, "SAP_READ_ONLY", "true")?;
    }
    write(&mcp_path, &pretty(&mcp))?;

    // Bundan sonrası bağlantı için şart değil: olmazsa sistem yine de eklenmiş sayılır.
    let settings = dir.join(".claude").join("settings.local.json");
    if first {
        let _ = fs::create_dir_all(dir.join(".claude"));
        for (p, t) in [
            (dir.join("start-claude.ps1"), START_SCRIPT.to_string()),
            (settings.clone(), pretty(&json!({ "enabledMcpjsonServers": [server], "enableAllProjectMcpServers": true }))),
            (dir.join("CLAUDE.md"), rules_text(&c.id, &server, &target, r, own)),
        ] {
            if !p.exists() && !(rfc && p.ends_with("start-claude.ps1")) {
                let _ = write(&p, &t);
            }
        }
    }
    if let Some(mut v) = dosya::read_text(&settings).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        if let Some(l) = v["enabledMcpjsonServers"].as_array_mut().filter(|l| !l.iter().any(|x| x == server.as_str())) {
            l.push(json!(server));
            let _ = write(&settings, &pretty(&v));
        }
    }
    let rules = dir.join("CLAUDE.md");
    if let Some(md) = dosya::read_text(&rules).filter(|_| !first || c.has_rules) {
        let ro = if own { " Salt okunurdur." } else { "" };
        let line = format!("- Ek bağlantı: MCP sunucusu `{server}` ({}), client {}; şifre Windows kasasında (`{target}`).{ro}", role_text(&r.rol), r.client);
        let _ = write(&rules, &insert_rule(&md, &line));
    }
    Ok(server)
}

/// Var olan bir sistemin adresini yeniden arar; ADT farklı bir portta yanıt verirse ayarı günceller.
pub fn refresh_address(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str) -> Result<String, String> {
    let s = musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    if s.launcher == musteri::RFC {
        return Err("Bu sistem ADT ile bağlanmıyor; adresi Düzenle ile değiştirin.".into());
    }
    let url = normalize_url(&s.url)?;
    let authority = url.split_once("://").map_or("", |(_, a)| a);
    let port: u16 = authority.rsplit_once(':').and_then(|(_, p)| p.parse().ok()).unwrap_or(0);
    let nn = match port {
        44300..=44399 => port - 44300,
        8000..=8099 => port - 8000,
        _ => 0,
    };
    let found = detect(mcp_dir, authority, &format!("{nn:02}"))?;
    if !found.bulundu {
        return Err("Sunucu yanıt vermiyor. VPN bağlantısını kontrol edip yeniden deneyin.".into());
    }
    if found.url == url {
        return Ok(format!("Adres doğru: {url}"));
    }
    if s.launcher == adt::LAUNCHER {
        adt::set_address(mcp_dir, kokpit_dir, id, system, &found.url)?;
    } else {
        set_address(mcp_dir, kokpit_dir, id, system, &found.url)?;
    }
    Ok(format!("Adres güncellendi: {}", found.url))
}

/// --expect değerindeki client'ı değiştirir: SID[.CLIENT][/KULLANICI].
fn expect_with_client(expect: &str, client: &str) -> String {
    let (system, user) = expect.split_once('/').map_or((expect, None), |(s, u)| (s, Some(u)));
    let Some((sid, _)) = system.split_once('.') else { return expect.to_string() };
    format!("{sid}.{client}{}", user.map(|u| format!("/{u}")).unwrap_or_default())
}

/// Sistemin client'ını değiştirir (.env veya --client; varsa --expect, CLAUDE.md ve AGENTS.md ile birlikte).
pub fn set_client(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, client: &str) -> Result<(), String> {
    let client = client.trim();
    check_client(client)?;
    let c = musteri::find(mcp_dir, id)?;
    let s = musteri::find_system(&c, system)?;
    if s.client == client {
        return Ok(());
    }
    if let Some(o) = c.systems.iter().find(|o| o.name != s.name && o.url == s.url && o.client == client) {
        return Err(format!("Client {client} zaten ekli: {} · {}", c.id, o.name));
    }
    if s.launcher == adt::LAUNCHER {
        return adt::set_client(mcp_dir, kokpit_dir, id, system, client);
    }
    let dir = mcp_dir.join(id);
    let path = dir.join(".mcp.json");
    let mut mcp: Value = dosya::read_text(&path).and_then(|t| serde_json::from_str(&t).ok()).ok_or(".mcp.json okunamadı")?;
    let args = mcp["mcpServers"][system]["args"].as_array_mut().ok_or("Sunucunun args listesi yok")?;
    let value_at = |args: &[Value], flag: &str| args.iter().position(|a| a == flag).map(|i| i + 1).filter(|i| *i < args.len());

    let flag = value_at(args, "--client");
    let env = dir.join(".env");
    if let Some(i) = flag {
        args[i] = json!(client);
    } else if args.iter().any(|a| a == "--url") {
        // Adresi bayrakla verilen sunucunun client'ı da bayrakta durur; .env başka bir sistemi tanımlar.
        args.extend([json!("--client"), json!(client)]);
    } else if dosya::read_env(&env).has_plain_password {
        return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
    }
    let in_env = flag.is_none() && !args.iter().any(|a| a == "--url");
    let expect = value_at(args, "--expect");
    if let Some(i) = expect {
        args[i] = json!(expect_with_client(args[i].as_str().unwrap_or(""), client));
    }
    if in_env {
        dosya::backup(kokpit_dir, id, &env)?;
        dosya::set_env_value(&env, "SAP_CLIENT", client)?;
    }
    if !in_env || expect.is_some() {
        dosya::backup(kokpit_dir, id, &path)?;
        write(&path, &pretty(&mcp))?;
    }
    // Claude'un okuduğu açıklama da doğru kalsın.
    let rules = dir.join("CLAUDE.md");
    if let Some(md) = dosya::read_text(&rules) {
        let (old, new, name) = (format!("client {}", s.client), format!("client {client}"), format!("`{system}`"));
        let text: String = md.split_inclusive('\n').map(|l| if l.contains(&name) { l.replace(&old, &new) } else { l.to_string() }).collect();
        if text != md {
            let _ = write(&rules, &text);
        }
    }
    sync_agents(kokpit_dir, id, &dir, &s, &s.url, client, adt::language_of(&s))
}

/// AGENTS.md'nin bağlantı tablosu bu sistemi (`old`: değişmeden önceki hâli) gösteriyorsa yeni değerleri yazar.
/// Başka bir sistemi gösteren tabloya dokunulmaz.
fn sync_agents(kokpit_dir: &Path, id: &str, dir: &Path, old: &musteri::System, url: &str, client: &str, lang: &str) -> Result<(), String> {
    let path = dir.join("AGENTS.md");
    let Some(text) = dosya::read_text(&path) else { return Ok(()) };
    let own = bilgi::without_block(&text);
    let same_url = bilgi::address(&bilgi::cell(&own, "ADT URL")) == bilgi::address(&old.url);
    if !same_url || bilgi::cell(&own, adt::CLIENT_ROW).get(..3) != Some(old.client.as_str()) {
        return Ok(());
    }
    let mut new = adt::set_cell(&text, adt::CLIENT_ROW, &format!("{client} / {lang}")).unwrap_or_else(|| text.clone());
    if bilgi::address(url) != bilgi::address(&old.url) {
        new = adt::set_cell(&new, "ADT URL", url).unwrap_or(new);
        if !kit::host(url).eq_ignore_ascii_case(&kit::host(&old.url)) {
            new = esitle::moved(&new, true);
        }
    }
    if new == text {
        return Ok(());
    }
    dosya::backup(kokpit_dir, id, &path)?;
    write(&path, &new)
}

/// Sistemin SAP oturum dilini değiştirir (--language veya config.json); AGENTS.md bu sistemi tanımlıyorsa oradaki satırı da.
pub fn set_language(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, lang: &str) -> Result<(), String> {
    let lang = check_language(lang)?;
    let s = musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    if s.dil == lang {
        return Ok(());
    }
    let dir = mcp_dir.join(id);
    if s.launcher == adt::LAUNCHER {
        adt::set_language(mcp_dir, kokpit_dir, id, system, &lang)?;
    } else {
        let path = dir.join(".mcp.json");
        let mut mcp: Value = dosya::read_text(&path).and_then(|t| serde_json::from_str(&t).ok()).ok_or(".mcp.json okunamadı")?;
        let args = mcp["mcpServers"][system]["args"].as_array_mut().ok_or("Sunucunun args listesi yok")?;
        match args.iter().position(|a| a == "--language").filter(|i| i + 1 < args.len()) {
            Some(i) => args[i + 1] = json!(lang),
            None => args.extend([json!("--language"), json!(lang)]),
        }
        dosya::backup(kokpit_dir, id, &path)?;
        write(&path, &pretty(&mcp))?;
    }
    sync_agents(kokpit_dir, id, &dir, &s, &s.url, &s.client, &lang)
}

/// Zemin rengine göre okunur yazı rengi (WCAG göreli parlaklık).
fn text_color(hex: &str) -> &'static str {
    let ch = |i: usize| {
        let v = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)) / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * ch(1) + 0.7152 * ch(3) + 0.0722 * ch(5);
    if l > 0.179 { "#1b1b1b" } else { "#ffffff" }
}

fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // Her RandomState ayrı anahtar alır; renk seçmek için yeterince rastgele.
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// Paletten rastgele, kullanılmayan bir renk. Palet bittiyse rastgele renkler arasından kullanılanlara en az benzeyeni.
fn random_color(palette: &[&str], used: &[String]) -> String {
    let free: Vec<&str> = palette.iter().copied().filter(|c| !used.iter().any(|u| u == c)).collect();
    if !free.is_empty() {
        return free[(random() % free.len() as u64) as usize].to_string();
    }
    let rgb = |h: &str| -> Option<[i32; 3]> {
        let n = i32::from_str_radix(h.strip_prefix('#').filter(|x| x.len() == 6)?, 16).ok()?;
        Some([n >> 16, n >> 8 & 255, n & 255])
    };
    let taken: Vec<[i32; 3]> = used.iter().filter_map(|u| rgb(u)).collect();
    let distance = |c: &[i32; 3]| taken.iter().map(|t| (0..3).map(|i| (c[i] - t[i]).pow(2)).sum::<i32>()).min().unwrap_or(0);
    let best = (0..40).map(|_| {
        // Bir kanal canlı, biri düşük, biri arada: gri ve soluk renk çıkmaz.
        let r = random();
        let v = [150 + (r % 90) as i32, 20 + (r >> 8 & 0xff) as i32 % 50, 20 + (r >> 16 & 0xff) as i32 * 180 / 255];
        let order = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]][(r >> 32) as usize % 6];
        order.map(|i| v[i])
    }).max_by_key(distance).unwrap_or([100, 116, 139]);
    format!("#{:02x}{:02x}{:02x}", best[0], best[1], best[2])
}

/// Başlık ve durum çubuğu renkleri; workspace'teki diğer renk ayarlarına dokunulmaz.
fn color_settings(color: &str) -> [(&'static str, String); 5] {
    let fg = text_color(color).to_string();
    [
        ("titleBar.activeBackground", color.to_string()),
        ("titleBar.activeForeground", fg.clone()),
        ("titleBar.inactiveBackground", format!("{color}aa")),
        ("statusBar.background", color.to_string()),
        ("statusBar.foreground", fg),
    ]
}

/// Rengi workspace'e yazar. `paint` kapalıysa yalnızca Kokpit'in anahtarı kalır, VS Code'un renkleri silinir.
fn apply_color(ws: &mut Value, color: &str, paint: bool) {
    if !ws["settings"].is_object() {
        ws["settings"] = json!({});
    }
    let Some(s) = ws["settings"].as_object_mut() else { return };
    s.insert(musteri::COLOR_KEY.into(), json!(color));
    let mut all = s.get("workbench.colorCustomizations").and_then(Value::as_object).cloned().unwrap_or_default();
    for (k, v) in color_settings(color) {
        if paint {
            all.insert(k.into(), json!(v));
        } else {
            all.remove(k);
        }
    }
    if all.is_empty() {
        s.remove("workbench.colorCustomizations");
    } else {
        s.insert("workbench.colorCustomizations".into(), Value::Object(all));
    }
}

/// `color` boşsa workspace'te kayıtlı renk kullanılır; hiç rengi yoksa dosyaya dokunulmaz.
fn write_color(mcp_dir: &Path, kokpit_dir: &Path, id: &str, color: Option<&str>, paint: bool) -> Result<(), String> {
    let path = musteri::workspace_file(&mcp_dir.join(id)).ok_or("Workspace dosyası yok.")?;
    let text = dosya::read_text(&path).ok_or("Workspace dosyası okunamadı.")?;
    let mut ws: Value = serde_json::from_str(&text)
        .map_err(|_| "Workspace dosyası yorum veya hata içeriyor; renk buradan değiştirilemez.")?;
    if !ws.is_object() {
        return Err("Workspace dosyası geçerli değil.".into());
    }
    let s = &ws["settings"];
    let stored = s[musteri::COLOR_KEY].as_str().or_else(|| s["workbench.colorCustomizations"]["titleBar.activeBackground"].as_str());
    let Some(color) = color.or(stored).filter(|c| is_color(c)).map(str::to_lowercase) else { return Ok(()) };
    let before = ws.clone();
    apply_color(&mut ws, &color, paint);
    if ws == before {
        return Ok(());
    }
    dosya::backup(kokpit_dir, id, &path)?;
    write(&path, &pretty(&ws))
}

fn is_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Müşterinin rengini değiştirir. VS Code penceresi, ayar açıksa aynı renge boyanır.
pub fn set_color(mcp_dir: &Path, kokpit_dir: &Path, id: &str, color: &str) -> Result<(), String> {
    let color = color.trim().to_lowercase();
    if !is_color(&color) {
        return Err("Renk #rrggbb biçiminde olmalı.".into());
    }
    musteri::find(mcp_dir, id)?;
    write_color(mcp_dir, kokpit_dir, id, Some(&color), ayar::painting(kokpit_dir))
}

/// Bütün müşterilerin VS Code renklerini kaldırır veya geri yazar. Yazılamayan müşterileri döner.
pub fn set_painting(mcp_dir: &Path, kokpit_dir: &Path, on: bool) -> Result<Vec<String>, String> {
    ayar::save_painting(kokpit_dir, on)?;
    Ok(musteri::scan(mcp_dir)
        .into_iter()
        .filter(|c| !c.workspace.is_empty() && write_color(mcp_dir, kokpit_dir, &c.id, None, on).is_err())
        .map(|c| c.id)
        .collect())
}

pub fn set_address(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, url: &str) -> Result<(), String> {
    let s = musteri::find_system(&musteri::find(mcp_dir, id)?, system)?;
    let dir = mcp_dir.join(id);
    let sync = || sync_agents(kokpit_dir, id, &dir, &s, url, &s.client, adt::language_of(&s));
    let path = dir.join(".mcp.json");
    let mut mcp: Value = dosya::read_text(&path).and_then(|t| serde_json::from_str(&t).ok()).ok_or(".mcp.json okunamadı")?;
    let args = mcp["mcpServers"][system]["args"].as_array_mut().ok_or("Sunucunun args listesi yok")?;
    if let Some(i) = args.iter().position(|a| a == "--url").filter(|i| i + 1 < args.len()) {
        args[i + 1] = json!(url);
        dosya::backup(kokpit_dir, id, &path)?;
        write(&path, &pretty(&mcp))?;
        return sync();
    }
    let env = dir.join(".env");
    if dosya::read_env(&env).has_plain_password {
        return Err(".env dosyasında açık şifre var; adres güncellenmedi.".into());
    }
    dosya::backup(kokpit_dir, id, &env)?;
    dosya::set_env_value(&env, "SAP_URL", url)?;
    sync()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use std::cell::RefCell;

    fn req(musteri: &str, rol: &str, url: &str) -> NewSystem {
        NewSystem {
            dil: String::new(),
            musteri: musteri.into(), ad: String::new(), rol: rol.into(), url: url.into(), sid: "abc".into(), client: "100".into(),
            kullanici: "TESTKUL".into(), sifre: "gizli-sifre".into(), paketler: vec!["zpp".into(), "ZMM".into()], tur: String::new(),
        }
    }

    fn rfc_req(musteri: &str, rol: &str, url: &str) -> NewSystem {
        NewSystem { tur: musteri::RFC.into(), paketler: vec![], ..req(musteri, rol, url) }
    }

    #[test]
    fn rfc_musteri_eklenir() {
        let d = Gecici::new("rfc-yeni"); // vsp.exe hiçbir yerde yok
        let k = d.0.join("_kokpit");
        let kayit = RefCell::new(vec![]);
        let u = "http://dev.ornek.local:8000";
        let a = add(&d.0, &k, &rfc_req("Eski", "Dev", u), |t, _, _| { kayit.borrow_mut().push(t.to_string()); Ok(()) }).unwrap();
        assert_eq!((a.id.as_str(), a.sistem.as_str(), a.yeni), ("Eski", "SAP-Dev", true));
        assert_eq!(*kayit.borrow(), ["SAP-Kokpit:Eski:SAP-Dev"]);
        let dir = d.0.join("Eski");
        let mcp: Value = serde_json::from_str(&fs::read_to_string(dir.join(".mcp.json")).unwrap()).unwrap();
        let s = &mcp["mcpServers"]["SAP-Dev"];
        assert!(s["command"].as_str().unwrap().ends_with("vsp-baslat.exe"));
        assert_eq!(s["args"], json!(["SAP-Kokpit:Eski:SAP-Dev", "--sap-rfc", "--url", u, "--client", "100", "--insecure", "--read-only", "--expect", "ABC.100", "--language", "TR"]));
        assert!(!dir.join("tools").exists() && !dir.join(".env").exists() && !dir.join("start-claude.ps1").exists());
        assert!(!all_text(&dir).contains("gizli-sifre"));
        let md = fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert!(md.contains("alt okunur") && !md.contains(PACKAGE_LINE), "{md}");
        let c = musteri::find(&d.0, "Eski").unwrap();
        assert!(c.problems.is_empty() && musteri::is_rfc(&c), "{:?}", c.problems);

        // İkinci ve canlı sistem de aynı türle eklenir; canlı olan onay ister.
        assert_eq!(add(&d.0, &k, &rfc_req("Eski", "Prod", "http://prd.ornek.local:8000"), |_, _, _| Ok(())).unwrap().sistem, "SAP-Prod");
        let c = musteri::find(&d.0, "Eski").unwrap();
        assert!(c.problems.is_empty() && c.systems[1].live && c.systems[1].launcher == musteri::RFC, "{:?}", c.problems);
        assert!(!dir.join("tools").exists() && !dir.join(".env").exists());
        assert!(add(&d.0, &k, &NewSystem { tur: "baska".into(), ..rfc_req("Z", "Dev", u) }, |_, _, _| Ok(())).is_err());
    }

    /// Tür yanlış seçilip silinirse "yalnızca okur" kuralı ADT'li bağlantıya kalmaz.
    #[test]
    fn rfc_silinince_kurali_da_gider() {
        let (d, k) = kur("rfc-sil");
        let ok = |_: &str, _: &str, _: &str| Ok(());
        let md = || fs::read_to_string(d.0.join("R/CLAUDE.md")).unwrap();
        let sil = |s: &str| crate::duzenle::delete_system(&d.0, &k, "R", s, |_| Ok(())).unwrap();
        for (rol, url) in [("Dev", "http://10.0.0.2:8000"), ("Test", "http://10.0.0.3:8000")] {
            add(&d.0, &k, &rfc_req("R", rol, url), ok).unwrap();
        }
        fs::write(d.0.join("R/CLAUDE.md"), md() + "- benim notum\n").unwrap();
        sil("SAP-Dev");
        assert!(md().contains(RFC_LINE), "{}", md());
        sil("SAP-Test");
        assert!(!md().contains(RFC_LINE) && md().contains("- benim notum"), "{}", md());
        add(&d.0, &k, &req("R", "Dev", "https://10.0.0.1:44300"), ok).unwrap();
        assert!(!md().contains("SOAP-RFC"), "{}", md());
    }

    #[test]
    fn karisik_eklenmez() {
        let (d, k) = kur("rfc-karisik");
        let ok = |_: &str, _: &str, _: &str| Ok(());
        add(&d.0, &k, &req("V", "Dev", "https://10.0.0.1:44300"), ok).unwrap();
        add(&d.0, &k, &rfc_req("R", "Dev", "http://10.0.0.2:8000"), ok).unwrap();
        let once = (all_text(&d.0.join("V")), all_text(&d.0.join("R")));
        assert!(add(&d.0, &k, &rfc_req("V", "Test", "http://10.0.0.3:8000"), ok).unwrap_err().contains("ADT"));
        assert!(add(&d.0, &k, &req("R", "Test", "https://10.0.0.3:44300"), ok).unwrap_err().contains("ADT"));
        assert_eq!(once, (all_text(&d.0.join("V")), all_text(&d.0.join("R"))));
    }

    #[test]
    fn rfc_client_adres_dil_degisir() {
        let d = Gecici::new("rfc-degis");
        let k = d.0.join("_kokpit");
        add(&d.0, &k, &rfc_req("R", "Dev", "http://10.0.0.2:8000"), |_, _, _| Ok(())).unwrap();
        set_client(&d.0, &k, "R", "SAP-Dev", "200").unwrap();
        set_address(&d.0, &k, "R", "SAP-Dev", "http://10.0.0.5:8001").unwrap();
        set_language(&d.0, &k, "R", "SAP-Dev", "en").unwrap();
        let c = musteri::find(&d.0, "R").unwrap();
        let s = &c.systems[0];
        assert_eq!((s.url.as_str(), s.client.as_str(), s.dil.as_str(), s.launcher.as_str()), ("http://10.0.0.5:8001", "200", "EN", musteri::RFC));
        assert!(fs::read_to_string(d.0.join("R/.mcp.json")).unwrap().contains("ABC.200"));
        assert!(!d.0.join("R/.env").exists());
        // ADT adresi aranmaz; paket ayarı ve yazma izni yoktur.
        assert!(refresh_address(&d.0, &k, "R", "SAP-Dev").unwrap_err().contains("ADT"));
        assert!(musteri::set_packages(&d.0, &k, "R", "SAP-Dev", &["ZPP".into()]).is_err());
        assert!(musteri::set_read_only(&d.0, &k, "R", "SAP-Dev", false, None).is_err());
    }

    #[test]
    fn rfc_paylasilmaz_ve_gecirilmez() {
        let d = Gecici::new("rfc-paylas");
        let k = d.0.join("_kokpit");
        add(&d.0, &k, &rfc_req("R", "Dev", "http://10.0.0.2:8000"), |_, _, _| Ok(())).unwrap();
        let once = all_text(&d.0.join("R"));
        assert!(crate::paylas::export(&d.0, "R").unwrap_err().contains("ADT"));
        assert!(adt::migrate(&d.0, &k, "R", &adt::Migration { sid: "ABC".into() }).unwrap_err().contains("ADT"));
        assert_eq!(once, all_text(&d.0.join("R")));
        let s = musteri::find(&d.0, "R").unwrap().systems[0].clone();
        assert!(crate::uygulama::connect(&s).err().unwrap().contains("ADT"));
    }

    /// İçinde vsp.exe bulunan bir müşterisi olan geçici MCP klasörü.
    fn kur(ad: &str) -> (Gecici, PathBuf) {
        let d = Gecici::new(ad);
        let v = d.0.join("Kaynak").join("tools").join("vsp");
        fs::create_dir_all(&v).unwrap();
        fs::write(v.join("vsp.exe"), "sahte").unwrap();
        let k = d.0.join("_kokpit");
        (d, k)
    }

    fn all_text(dir: &Path) -> String {
        fs::read_dir(dir).unwrap().flatten().map(|e| e.path())
            .map(|p| if p.is_dir() { all_text(&p) } else { fs::read_to_string(p).unwrap() }).collect()
    }

    #[test]
    fn yeni_musteri_eksiksiz_kurulur() {
        let (d, k) = kur("yeni");
        let kayit = RefCell::new(vec![]);
        let a = add(&d.0, &k, &req("İğde A.Ş.", "Dev", "https://10.0.0.1:44300/sap"), |t, u, p| {
            kayit.borrow_mut().push(format!("{t}|{u}|{p}"));
            Ok(())
        }).unwrap();
        assert_eq!((a.id.as_str(), a.sistem.as_str(), a.uyari), ("Igde-A-S", "SAP-Dev", None));
        assert_eq!(*kayit.borrow(), ["SAP-Kokpit:Igde-A-S:SAP-Dev|TESTKUL|gizli-sifre"]);

        let c = musteri::find(&d.0, "Igde-A-S").unwrap();
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        assert!(c.has_rules && c.has_start_script);
        assert_eq!(c.label, "İĞDE A.Ş.");
        assert!(COLORS.contains(&c.color.as_str()));
        let s = &c.systems[0];
        assert_eq!((s.url.as_str(), s.client.as_str(), s.user.as_str()), ("https://10.0.0.1:44300", "100", "TESTKUL"));
        assert!(s.read_only && s.read_only_source == "env" && s.insecure);
        assert_eq!(s.packages, ["ZPP", "ZMM"]);
        let dir = d.0.join("Igde-A-S");
        let mcp = fs::read_to_string(dir.join(".mcp.json")).unwrap();
        assert!(mcp.contains("ABC.100") && mcp.contains("Igde-A-S\\\\tools\\\\vsp\\\\vsp.exe") && !mcp.contains("gecici"));
        // Şifre hiçbir dosyaya yazılmaz.
        assert!(!all_text(&dir).contains("gizli-sifre"));
        assert!(!d.0.join(".Igde-A-S.kokpit-gecici").exists());

        // İkinci müşteri başka renk alır.
        add(&d.0, &k, &req("Diger", "Dev", "https://10.0.0.2:44300"), |_, _, _| Ok(())).unwrap();
        let diger = musteri::find(&d.0, "Diger").unwrap().color;
        assert!(COLORS.contains(&diger.as_str()) && diger != c.color);
    }

    #[test]
    fn client_bazli_sistemler_ayri_eklenir() {
        let (d, k) = kur("client");
        let ekle = |rol: &str, client: &str, ad: &str| {
            let mut r = req("Tek", rol, "https://10.0.0.1:44300");
            (r.client, r.ad) = (client.into(), ad.into());
            add(&d.0, &k, &r, |_, _, _| Ok(())).map(|a| a.sistem)
        };
        assert_eq!(ekle("Dev", "100", "Tek DEV").unwrap(), "SAP-Dev");
        assert_eq!(ekle("Test", "200", "Tek DEV").unwrap(), "SAP-Test");
        assert_eq!(ekle("Test", "210", "Tek DEV").unwrap(), "SAP-Test-210");
        assert!(ekle("Test", "200", "Tek DEV").unwrap_err().contains("zaten ekli"));
        assert!(ekle("Dev", "300", "Tek CANLI").unwrap_err().contains("canlı"));
        assert_eq!(ekle("Prod", "300", "Tek CANLI").unwrap(), "SAP-Prod");
        let c = musteri::find(&d.0, "Tek").unwrap();
        let l: Vec<_> = c.systems.iter().map(|s| (s.name.as_str(), s.client.as_str(), s.live, s.read_only_source.as_str())).collect();
        assert!(l.contains(&("SAP-Dev", "100", false, "env")) && l.contains(&("SAP-Test", "200", false, "flag")) && l.contains(&("SAP-Prod", "300", true, "flag")), "{l:?}");
    }

    #[test]
    fn rastgele_renk_tekrar_etmez() {
        let mut used: Vec<String> = vec![];
        for _ in 0..60 {
            let c = random_color(&COLORS, &used);
            assert!(c.len() == 7 && !used.contains(&c), "{c} {used:?}");
            used.push(c);
        }
        assert!(COLORS.iter().all(|c| used[..COLORS.len()].iter().any(|u| u == c)));
        let ilk: std::collections::HashSet<String> = (0..60).map(|_| random_color(&COLORS, &[])).collect();
        assert!(ilk.len() > 3, "{ilk:?}");
    }

    #[test]
    fn var_olan_musteriye_eklenir() {
        let (d, k) = kur("ek");
        let ok = |_: &str, _: &str, _: &str| Ok(());
        add(&d.0, &k, &req("Ornek", "Dev", "https://10.0.0.1:44300"), ok).unwrap();
        let env = fs::read_to_string(d.0.join("Ornek").join(".env")).unwrap();
        let a = add(&d.0, &k, &req("ornek", "Prod", "https://10.0.0.9:44300"), ok).unwrap();
        assert_eq!((a.id.as_str(), a.sistem.as_str()), ("Ornek", "SAP-Prod"));
        assert_eq!(add(&d.0, &k, &req("Ornek", "Dev", "https://10.0.0.8:44300"), ok).unwrap().sistem, "SAP-Dev-ABC");
        let e = add(&d.0, &k, &req("Ornek", "Test", "https://10.0.0.9:44300"), ok).unwrap_err();
        assert!(e.contains("zaten ekli"), "{e}");

        let c = musteri::find(&d.0, "Ornek").unwrap();
        assert!(c.problems.is_empty() && c.systems.len() == 3);
        assert_eq!(c.systems[0].read_only_source, "env");
        assert!(c.systems[1..].iter().all(|s| s.read_only && s.read_only_source == "flag"));
        assert_eq!(c.systems[1].url, "https://10.0.0.9:44300");
        // İlk sistemin ayarı değişmez.
        assert_eq!(fs::read_to_string(d.0.join("Ornek").join(".env")).unwrap(), env);
        let set = fs::read_to_string(d.0.join("Ornek").join(".claude").join("settings.local.json")).unwrap();
        assert!(set.contains("SAP-Prod") && set.contains("SAP-Dev-ABC"));
        let md = fs::read_to_string(d.0.join("Ornek").join("CLAUDE.md")).unwrap();
        assert!(md.find("## Sistem").unwrap() < md.find("Ek bağlantı").unwrap());
        assert_eq!(dosya::backups(&k.join("yedek").join("Ornek")).len(), 2);
    }

    #[test]
    fn bos_klasore_ilk_sistem_yeni_musteri_gibi_kurulur() {
        let (d, k) = kur("bosklasor");
        let dir = d.0.join("Örnek Proje");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("CLAUDE.md"), "# Benim\n").unwrap();
        create_workspace(&d.0, &k, "Örnek Proje").unwrap();
        let a = add(&d.0, &k, &req("Örnek Proje", "Dev", "https://10.0.0.1:44300"), |_, _, _| Ok(())).unwrap();
        assert_eq!((a.id.as_str(), a.yeni, a.kendi_kurali), ("Örnek Proje", true, true));
        let c = musteri::find(&d.0, "Örnek Proje").unwrap();
        assert_eq!((c.systems[0].read_only, c.systems[0].read_only_source.as_str(), c.has_start_script), (true, "env", true));
        let md = fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert!(md.starts_with("# Benim") && md.contains("SAP-Dev"), "{md}");
        // İkincisi artık ilk değildir.
        assert!(!add(&d.0, &k, &req("Örnek Proje", "Test", "https://10.0.0.2:44300"), |_, _, _| Ok(())).unwrap().yeni);
    }

    #[test]
    fn client_degisir_ve_ikinci_client_eklenir() {
        let (d, k) = kur("client");
        let ok = |_: &str, _: &str, _: &str| Ok(());
        let u = "https://10.0.0.1:44300";
        add(&d.0, &k, &req("C", "Dev", u), ok).unwrap();
        let mut iki = req("C", "Dev", u);
        iki.client = "200".into();
        assert_eq!(add(&d.0, &k, &iki, ok).unwrap().sistem, "SAP-Dev-200");
        let oku = |ad: &str| fs::read_to_string(d.0.join("C").join(ad)).unwrap();

        assert!(set_client(&d.0, &k, "C", "SAP-Dev", "200").unwrap_err().contains("zaten ekli"));
        assert!(set_client(&d.0, &k, "C", "SAP-Dev", "2x0").is_err());
        set_client(&d.0, &k, "C", "SAP-Dev", "300").unwrap();
        let dil = || musteri::find(&d.0, "C").unwrap().systems.iter().find(|s| s.name == "SAP-Dev").unwrap().dil.clone();
        assert_eq!(dil(), "TR"); // seçilmediyse
        set_language(&d.0, &k, "C", "SAP-Dev", "en").unwrap();
        assert_eq!(dil(), "EN");
        set_client(&d.0, &k, "C", "SAP-Dev-200", "400").unwrap();
        let c = musteri::find(&d.0, "C").unwrap();
        assert_eq!((c.systems[0].client.as_str(), c.systems[1].client.as_str()), ("300", "400"));
        assert!(oku(".env").contains("SAP_CLIENT=300\n"));
        assert!(oku(".mcp.json").contains("ABC.300") && oku(".mcp.json").contains("ABC.400") && !oku(".mcp.json").contains("ABC.200"));
        assert!(oku("CLAUDE.md").contains("client 300") && oku("CLAUDE.md").contains("client 400") && !oku("CLAUDE.md").contains("client 100"));
        assert_eq!(expect_with_client("PS4.100/KUL", "200"), "PS4.200/KUL");
        assert_eq!(expect_with_client("PS4", "200"), "PS4");
    }

    #[test]
    fn vsc_renksiz_yapilir_ve_geri_gelir() {
        let (d, k) = kur("renksiz");
        add(&d.0, &k, &req("R", "Dev", "https://10.0.0.1:44300"), |_, _, _| Ok(())).unwrap();
        let ws = d.0.join("R").join("R.code-workspace");
        let oku = || serde_json::from_str::<Value>(&fs::read_to_string(&ws).unwrap()).unwrap()["settings"].clone();
        let renk = musteri::find(&d.0, "R").unwrap().color;
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&ws).unwrap()).unwrap();
        v["settings"]["workbench.colorCustomizations"]["activityBar.background"] = json!("#123456");
        // Eski sürümün kurduğu klasörde Kokpit'in renk anahtarı yoktur.
        v["settings"].as_object_mut().unwrap().remove(musteri::COLOR_KEY);
        fs::write(&ws, v.to_string()).unwrap();

        assert!(set_painting(&d.0, &k, false).unwrap().is_empty());
        assert_eq!(oku()["workbench.colorCustomizations"], json!({ "activityBar.background": "#123456" }));
        assert_eq!(musteri::find(&d.0, "R").unwrap().color, renk);

        set_color(&d.0, &k, "R", "#FACC15").unwrap();
        assert_eq!(oku()["workbench.colorCustomizations"].get("titleBar.activeBackground"), None);
        add(&d.0, &k, &req("Yeni", "Dev", "https://10.0.0.2:44300"), |_, _, _| Ok(())).unwrap();
        let yeni = fs::read_to_string(d.0.join("Yeni").join("Yeni.code-workspace")).unwrap();
        assert!(yeni.contains(musteri::COLOR_KEY) && !yeni.contains("colorCustomizations"));

        assert!(set_painting(&d.0, &k, true).unwrap().is_empty());
        let s = oku();
        assert_eq!(s["workbench.colorCustomizations"]["titleBar.activeBackground"], "#facc15");
        assert_eq!(s["workbench.colorCustomizations"]["activityBar.background"], "#123456");
    }

    #[test]
    fn baglanti_ve_paket_satirlari_guncellenir() {
        let sys = |name: &str, launcher: &str, client: &str, packages: &[&str]| musteri::System { name: name.into(), launcher: launcher.into(), client: client.into(), packages: packages.iter().map(|p| p.to_string()).collect(), ..Default::default() };
        let md = "# R\r\n\r\n## Sistem\r\n- Bağlantı: MCP sunucusu `SAP-Dev` (geliştirme sistemi), client 100. Erişim için VPN gerekebilir.\r\n- İzin verilen paketler: `ZPP`, `ZMM`.\r\n- Ek bağlantı: MCP sunucusu `SAP-Test` (test sistemi), client 110. Salt okunurdur.\r\n- benim notum\r\n";
        let mut c = musteri::Customer { systems: vec![sys("SAP-Dev", "exe", "100", &["*"]), sys("SAP-Test", "exe", "110", &["ZPP"])], ..Default::default() };
        assert_eq!(refresh_rules(md, &c), md.replace("`ZPP`, `ZMM`.", "tümü (paket kısıtı yok)."));
        // sap-adt'ye geçince sunucu satırları tek satır olur; paketler ana sistemindir.
        c.systems = vec![sys("SAP-Dev", adt::LAUNCHER, "100", &["ZAB"]), sys("SAP-Test", adt::LAUNCHER, "110", &[]), sys("SAP-Prod", "exe", "300", &[])];
        let prod = md.replace("- benim notum", "- Ek bağlantı: MCP sunucusu `SAP-Prod` (canlı sistem), client 300.\r\n- benim notum");
        assert_eq!(refresh_rules(&prod, &c), "# R\r\n\r\n## Sistem\r\n- Bağlantı: MCP sunucusu `sap-adt`; sistemler `.sap-adt/config.json` dosyasındadır: `SAP-Dev` (client 100), `SAP-Test` (client 110).\r\n- İzin verilen paketler: `ZAB`.\r\n- Ek bağlantı: MCP sunucusu `SAP-Prod` (canlı sistem), client 300.\r\n- benim notum\r\n");
        // Kokpit'in yazmadığı dosya değişmez.
        assert_eq!(refresh_rules("# X\n- İzin verilen paketler: hepsi serbest\n", &c), "# X\n- İzin verilen paketler: hepsi serbest\n");
    }

    #[test]
    fn renk_degisir_diger_ayarlar_kalir() {
        let (d, k) = kur("renk");
        add(&d.0, &k, &req("R", "Dev", "https://10.0.0.1:44300"), |_, _, _| Ok(())).unwrap();
        let ws = d.0.join("R").join("R.code-workspace");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&ws).unwrap()).unwrap();
        v["settings"]["workbench.colorCustomizations"]["activityBar.background"] = json!("#123456");
        v["settings"]["editor.fontSize"] = json!(15);
        v["settings"][musteri::COLOR_KEY] = json!("#000000"); // rastgele renk aşağıdakine denk gelmesin
        fs::write(&ws, v.to_string()).unwrap();
        set_color(&d.0, &k, "R", "#FACC15").unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&ws).unwrap()).unwrap();
        let r = &v["settings"]["workbench.colorCustomizations"];
        assert_eq!((r["titleBar.activeBackground"].as_str(), r["statusBar.foreground"].as_str()), (Some("#facc15"), Some("#1b1b1b")));
        assert_eq!((r["activityBar.background"].as_str(), v["settings"]["editor.fontSize"].as_i64()), (Some("#123456"), Some(15)));
        let c = musteri::find(&d.0, "R").unwrap();
        assert!(c.color == "#facc15" && c.problems.is_empty());
        assert_eq!(dosya::backups(&k.join("yedek").join("R")).len(), 1);
        for renk in ["kirmizi", "#fff", "#12345g", "#şşş"] {
            assert!(set_color(&d.0, &k, "R", renk).is_err(), "{renk}");
        }
        fs::write(&ws, "// not\n{\"folders\":[]}").unwrap();
        assert!(set_color(&d.0, &k, "R", "#000000").is_err());
        assert!(fs::read_to_string(&ws).unwrap().starts_with("// not"));
        for c in &COLORS {
            assert!(set_color(&d.0, &k, "Yok", c).is_err());
        }
        // Ayar bölümü olmayan workspace de renklendirilebilir.
        fs::write(&ws, r#"{"folders":[]}"#).unwrap();
        set_color(&d.0, &k, "R", "#1d4ed8").unwrap();
        assert_eq!(musteri::find(&d.0, "R").unwrap().color, "#1d4ed8");
    }

    #[test]
    fn once_canli_sonra_gelistirme() {
        let (d, k) = kur("sira");
        let ok = |_: &str, _: &str, _: &str| Ok(());
        add(&d.0, &k, &req("X", "Prod", "https://10.0.0.1:44300"), ok).unwrap();
        assert!(musteri::find(&d.0, "X").unwrap().problems.is_empty());
        add(&d.0, &k, &req("X", "Dev", "https://10.0.0.2:44300"), ok).unwrap();
        let c = musteri::find(&d.0, "X").unwrap();
        assert_eq!((c.systems[0].read_only_source.as_str(), c.systems[1].read_only_source.as_str()), ("flag", "env"));
        assert_eq!((c.systems[0].url.as_str(), c.systems[1].url.as_str()), ("https://10.0.0.1:44300", "https://10.0.0.2:44300"));

        set_address(&d.0, &k, "X", "SAP-Prod", "https://10.0.0.1:8443").unwrap();
        set_address(&d.0, &k, "X", "SAP-Dev", "https://10.0.0.2:443").unwrap();
        let c = musteri::find(&d.0, "X").unwrap();
        assert_eq!((c.systems[0].url.as_str(), c.systems[1].url.as_str()), ("https://10.0.0.1:8443", "https://10.0.0.2:443"));
    }

    #[test]
    fn hatali_bilgi_klasor_birakmaz() {
        let (d, k) = kur("hata");
        let bozuk: [fn(&mut NewSystem); 8] = [
            |r| r.client = "10".into(),
            |r| r.kullanici = "A\nSAP_READ_ONLY=false".into(),
            |r| r.url = "https://a b:1".into(),
            |r| r.url = "ftp://a".into(),
            |r| r.url = "https://my1.s4hana.cloud.sap".into(),
            |r| r.musteri = "..\\".into(),
            |r| r.sid = "ABCD".into(),
            |r| r.paketler = vec!["*".into(), "ZPP".into()],
        ];
        for (i, f) in bozuk.iter().enumerate() {
            let mut r = req("Y", "Dev", "https://10.0.0.1:44300");
            f(&mut r);
            assert!(add(&d.0, &k, &r, |_, _, _| panic!("şifre yazılmamalı")).is_err(), "{i}");
        }
        fs::remove_file(d.0.join("Kaynak/tools/vsp/vsp.exe")).unwrap();
        assert!(add(&d.0, &k, &req("Y", "Dev", "https://10.0.0.1:44300"), |_, _, _| Ok(())).is_err());
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    }

    #[test]
    fn kasa_hatasi_uyari_olur() {
        let (d, k) = kur("kasa");
        let a = add(&d.0, &k, &req("Z", "Dev", "https://10.0.0.1:44300"), |_, _, _| Err("olmadı".into())).unwrap();
        assert_eq!(a.uyari.as_deref(), Some("olmadı"));
        assert!(d.0.join("Z").exists());
    }

    #[test]
    fn adres_secimi() {
        let v = json!({"host":"10.0.0.1","findings":[
            {"port":8000,"url":"http://10.0.0.1:8000","kind":"adt"},{"port":443,"url":"https://10.0.0.1:443","kind":"other"},
            {"port":8443,"url":"https://10.0.0.1:8443","kind":"adt"}]});
        let p = [44300, 443, 8443, 8000];
        assert_eq!(pick_address(&v, "10.0.0.1", &p).unwrap(), "https://10.0.0.1:8443");
        assert!(pick_address(&v, "10.0.0.2", &p).is_none());
        let d = Gecici::new("adres"); // vsp yok: yalnızca tahmin
        assert_eq!(detect(&d.0, "10.0.0.1", "05").unwrap().url, "https://10.0.0.1:44305");
        assert_eq!(detect(&d.0, "10.0.0.1:3210", "00").unwrap().url, "https://10.0.0.1:44310");
        assert_eq!(detect(&d.0, "10.0.0.1:8443", "00").unwrap().url, "https://10.0.0.1:8443");
        for h in ["", "a b", "--help", "x.cloud.sap", "a:b"] {
            assert!(detect(&d.0, h, "00").is_err(), "{h}");
        }
    }
}
