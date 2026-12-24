//! Müşteri klasörlerini okuma ve yönetilebilir ayarları (paketler, salt okunur) değiştirme.

use crate::dosya;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Customer {
    pub id: String,
    pub label: String,
    pub color: String,
    pub is_customer: bool,
    /// "onprem" | "cloud" | "bilinmiyor"
    pub kind: String,
    pub summary: String,
    pub has_start_script: bool,
    pub has_rules: bool,
    pub workspace: String,
    pub systems: Vec<System>,
    pub cloud: Option<Cloud>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub name: String,
    pub url: String,
    pub client: String,
    /// vsp'nin gerçekten kullanacağı kullanıcı (bkz. `effective_user`).
    pub user: String,
    /// Kullanıcı .mcp.json'da --user ile sabit; kasadaki kullanıcı adı kullanılmaz.
    pub user_locked: bool,
    pub read_only: bool,
    /// Salt okunur ayarının kaynağı: "env" (.env, kokpitten değiştirilebilir) | "flag" (--read-only, kilitli)
    pub read_only_source: String,
    pub packages: Vec<String>,
    pub cred_target: Option<String>,
    pub cred_saved: bool,
    pub cred_user: String,
    pub plain_password: bool,
    /// "exe" (vsp-baslat.exe) | "node" (eski vsp-baslat.js) | "dogrudan" (vsp.exe, kasasız)
    pub launcher: String,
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
            return t.trim_start_matches('-').trim().replace("**", "").replace('`', "");
        }
    }
    String::new()
}

/// .mcp.json'daki bir sunucunun başlatıcı biçimini çözer: (kasa kaydı, vsp argümanları, başlatıcı türü)
fn split_launcher(command: &str, args: &[String]) -> Option<(Option<String>, Vec<String>, &'static str)> {
    let cmd = command.to_lowercase();
    if cmd.ends_with("vsp-baslat.exe") && args.len() >= 2 {
        return Some((Some(args[0].clone()), args[2..].to_vec(), "exe"));
    }
    if args.len() >= 3 && args[0].to_lowercase().ends_with("vsp-baslat.js") {
        return Some((Some(args[1].clone()), args[3..].to_vec(), "node"));
    }
    if cmd.ends_with("vsp.exe") {
        return Some((None, args.to_vec(), "dogrudan"));
    }
    None
}

pub fn workspace_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().map(|x| x == "code-workspace").unwrap_or(false))
}

pub fn scan(mcp_dir: &Path) -> Vec<Customer> {
    let vault: HashMap<String, String> = kasa::list(&format!("{}*", kasa::PREFIX)).into_iter().collect();
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(mcp_dir) else { return list };
    for ent in entries.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        let dir = ent.path();
        if !dir.is_dir() || name.starts_with('_') || name.starts_with('.') {
            continue;
        }
        let Some(ws_path) = workspace_file(&dir) else { continue };
        let ws = dosya::read_text(&ws_path).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or(Value::Null);
        let s = &ws["settings"];
        let title = s["window.title"].as_str().unwrap_or("");
        let label = title
            .split_once('[')
            .and_then(|(_, r)| r.split_once(']'))
            .map(|(l, _)| l.to_string())
            .unwrap_or_else(|| name.clone());
        let color = s["workbench.colorCustomizations"]["titleBar.activeBackground"]
            .as_str()
            .unwrap_or("#64748b")
            .to_string();
        let md = dosya::read_text(&dir.join("CLAUDE.md"));

        let mut c = Customer {
            id: name.clone(),
            label,
            color,
            is_customer: title.to_uppercase().contains("MÜŞTERİ") || title.to_uppercase().contains("MUSTERI"),
            kind: "bilinmiyor".into(),
            summary: md.as_deref().map(system_summary).unwrap_or_default(),
            has_start_script: dir.join("start-claude.ps1").exists(),
            has_rules: md.is_some(),
            workspace: ws_path.file_name().unwrap().to_string_lossy().to_string(),
            systems: vec![],
            cloud: None,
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

        if let Some(mcp) = dosya::read_text(&dir.join(".mcp.json")).and_then(|t| dosya::parse_jsonc(&t)) {
            if c.kind == "bilinmiyor" {
                c.kind = "onprem".into();
            }
            let env = dosya::read_env(&dir.join(".env"));
            if let Some(servers) = mcp["mcpServers"].as_object() {
                for (sname, srv) in servers {
                    let command = srv["command"].as_str().unwrap_or("");
                    let raw_args: Vec<String> = srv["args"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    let Some((cred_target, args, launcher)) = split_launcher(command, &raw_args) else { continue };
                    let own_url = arg_value(&args, "--url");
                    let from_env = |k: &str| if own_url.is_some() { String::new() } else { env.get(k).unwrap_or("").to_string() };
                    let flag_ro = args.iter().any(|a| a == "--read-only");
                    let env_ro = own_url.is_none() && env.get("SAP_READ_ONLY").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
                    let cred_saved = cred_target.as_ref().map(|t| vault.contains_key(t)).unwrap_or(false);
                    let cred_user = cred_target.as_ref().and_then(|t| vault.get(t)).cloned().unwrap_or_default();
                    let user_flag = arg_value(&args, "--user");
                    let user = effective_user(user_flag.as_deref(), &cred_user, &from_env("SAP_USER"));
                    c.systems.push(System {
                        name: sname.clone(),
                        url: own_url.clone().unwrap_or_else(|| env.get("SAP_URL").unwrap_or("").to_string()),
                        client: arg_value(&args, "--client").unwrap_or_else(|| from_env("SAP_CLIENT")),
                        user,
                        user_locked: user_flag.is_some(),
                        read_only: flag_ro || env_ro,
                        read_only_source: if flag_ro || own_url.is_some() { "flag".into() } else { "env".into() },
                        packages: arg_value(&args, "--allowed-packages")
                            .map(|p| p.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
                            .unwrap_or_default(),
                        cred_target,
                        cred_saved,
                        cred_user,
                        plain_password: own_url.is_none() && env.has_plain_password,
                        launcher: launcher.into(),
                    });
                }
            }
        }
        list.push(c);
    }
    // Önce şirket içi sistemler, sonra müşteriler; kendi içinde alfabetik.
    list.sort_by(|a, b| a.is_customer.cmp(&b.is_customer).then(a.id.to_lowercase().cmp(&b.id.to_lowercase())));
    list
}

pub fn find(mcp_dir: &Path, id: &str) -> Result<Customer, String> {
    scan(mcp_dir).into_iter().find(|c| c.id == id).ok_or_else(|| format!("Müşteri bulunamadı: {id}"))
}

pub fn find_system(c: &Customer, system: &str) -> Result<System, String> {
    c.systems.iter().find(|s| s.name == system).cloned().ok_or_else(|| format!("Sistem bulunamadı: {system}"))
}

/// SAP paket adı: harf, rakam, _, /, $ ve * (joker). Boş liste ve tek başına `*` kabul edilmez
/// (kısıtsız erişim anlamına gelir).
pub fn normalize_packages(packages: &[String]) -> Result<Vec<String>, String> {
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
    find_system(&c, system)?;
    let pk = normalize_packages(packages)?;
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

/// .env'deki SAP_READ_ONLY değerini değiştirir (önce yedek alır). --read-only bayraklı sunucular kilitlidir.
pub fn set_read_only(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, value: bool) -> Result<(), String> {
    let c = find(mcp_dir, id)?;
    let s = find_system(&c, system)?;
    if s.read_only_source != "env" {
        return Err(format!("{system} için salt okunur ayarı .mcp.json'da sabit; kokpitten değiştirilemez."));
    }
    let file = mcp_dir.join(id).join(".env");
    if s.plain_password {
        // Yedek, şifrenin bir kopyasını daha oluştururdu.
        return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
    }
    dosya::backup(kokpit_dir, id, &file)?;
    dosya::set_env_value(&file, "SAP_READ_ONLY", if value { "true" } else { "false" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(user: &str, user_locked: bool) -> System {
        System {
            name: "SAP-Prod".into(),
            url: String::new(),
            client: String::new(),
            user: user.into(),
            user_locked,
            read_only: true,
            read_only_source: "flag".into(),
            packages: vec![],
            cred_target: None,
            cred_saved: false,
            cred_user: String::new(),
            plain_password: false,
            launcher: "exe".into(),
        }
    }

    fn paketler(l: &[&str]) -> Result<Vec<String>, String> {
        normalize_packages(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn paket_adlari_duzeltilir() {
        assert_eq!(paketler(&[" zpp ", "ZPP", "", "z*", "$tmp", "/ABC/X"]).unwrap(), ["ZPP", "Z*", "$TMP", "/ABC/X"]);
    }

    #[test]
    fn kisitsiz_veya_gecersiz_paket_reddedilir() {
        for l in [&[][..], &["", " "], &["*"], &["ZPP", "**"], &["ZPP,ZMM"], &["Z-X"]] {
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
