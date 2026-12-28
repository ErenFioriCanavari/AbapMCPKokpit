//! Public Cloud müşterileri: VS Code eklentisinin ADT MCP sunucusu ayarları ve sorun giderme.

use crate::sistem::{pretty, write};
use crate::{dosya, musteri};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ROOT: &str = "abap:/repotree-v1/";

#[derive(Deserialize, Clone)]
pub struct EditCloud {
    pub port: u16,
    pub destination: String,
    pub paketler: Vec<String>,
}

fn workspace(mcp_dir: &Path, id: &str) -> Result<(PathBuf, Value), String> {
    if musteri::find(mcp_dir, id)?.cloud.is_none() {
        return Err("Bu bir Public Cloud müşterisi değil.".into());
    }
    let path = musteri::workspace_file(&mcp_dir.join(id)).ok_or("Workspace dosyası yok.")?;
    let v: Value = dosya::read_text(&path).and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("Workspace dosyası yorum veya hata içeriyor; önce o düzeltilmeli.")?;
    Ok((path, v))
}

pub fn update(mcp_dir: &Path, kokpit_dir: &Path, id: &str, r: &EditCloud) -> Result<(), String> {
    let dest = r.destination.trim();
    if dest.is_empty() || dest.len() > 60 || !dest.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) {
        return Err("Destination adı yalnızca harf, rakam, _ , - ve . içerebilir (ör. MUSTERI_80).".into());
    }
    if r.port < 1024 {
        return Err("Port 1024 ile 65535 arasında olmalı.".into());
    }
    if let Some(o) = musteri::scan(mcp_dir).iter().find(|c| c.id != id && c.cloud.as_ref().is_some_and(|x| x.port == r.port)) {
        return Err(format!("{} portunu {} kullanıyor.", r.port, o.id));
    }
    let packages = musteri::normalize_packages(&r.paketler)?;
    if packages == [musteri::ALL_PACKAGES] {
        return Err("Public Cloud'da tüm paketler seçilemez; paketleri tek tek yazın.".into());
    }
    let packages = packages.join(",");
    let (path, mut ws) = workspace(mcp_dir, id)?;
    let before = ws.clone();
    let old = ws["settings"]["adt.mcpServer.accessRestrictions"]["destinations"].as_str().unwrap_or("").to_string();
    // Destination klasörü de aynı sisteme bakmalı.
    if !old.is_empty() && old != dest {
        for f in ws["folders"].as_array_mut().into_iter().flatten().filter(|f| f["uri"] == format!("{ROOT}{old}")) {
            f["uri"] = json!(format!("{ROOT}{dest}"));
            if f["name"] == old.as_str() {
                f["name"] = json!(dest);
            }
        }
    }
    let s = &mut ws["settings"];
    s["adt.mcpServer.port"] = json!(r.port);
    s["adt.mcpServer.accessRestrictionsEnabled"] = json!(true);
    if !s["adt.mcpServer.accessRestrictions"].is_object() {
        s["adt.mcpServer.accessRestrictions"] = json!({});
    }
    s["adt.mcpServer.accessRestrictions"]["destinations"] = json!(dest);
    s["adt.mcpServer.accessRestrictions"]["packages-objectChanges"] = json!(packages);
    if ws == before {
        return Ok(());
    }
    dosya::backup(kokpit_dir, id, &path)?;
    write(&path, &pretty(&ws))
}

/// Sunucuyu kapatıp açar: girişten önce başlayan sunucu destination'ı göremez ("No ABAP project found").
/// Müşterinin VS Code penceresi açık olmalı; ayarı eklenti kendisi izler.
pub fn restart(mcp_dir: &Path, id: &str, wait: Duration) -> Result<(), String> {
    let set = |on: bool| {
        let (path, mut ws) = workspace(mcp_dir, id)?;
        ws["settings"]["adt.mcpServer.enabled"] = json!(on);
        write(&path, &pretty(&ws))
    };
    set(false)?;
    std::thread::sleep(wait);
    set(true).or_else(|_| set(true))
}

/// Claude Code kaydındaki adres ve token, VS Code'dakiyle aynı mı? Token değerleri hiçbir yerde gösterilmez.
pub fn check(mcp_dir: &Path, id: &str) -> Result<Vec<String>, String> {
    let read = |p: PathBuf| dosya::read_text(&p).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or(Value::Null);
    let env = |k: &str| PathBuf::from(std::env::var(k).unwrap_or_default());
    let claude = std::env::var("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| env("USERPROFILE")).join(".claude.json");
    let port = musteri::find(mcp_dir, id)?.cloud.ok_or("Bu bir Public Cloud müşterisi değil.")?.port;
    Ok(compare(&mcp_dir.join(id), port, &read(claude), &read(env("APPDATA").join("Code").join("User").join("settings.json"))))
}

fn compare(dir: &Path, port: u16, claude: &Value, code: &Value) -> Vec<String> {
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let wanted = norm(&dir.to_string_lossy());
    let token = code["adt.mcpServer.token"].as_str().unwrap_or("");
    let mut out = vec![];
    if token.is_empty() {
        out.push("VS Code'da token yok. Müşterinin VS Code penceresini açın; eklenti token'ı kendisi oluşturur.".to_string());
    }
    let mut found = false;
    let projects = claude["projects"].as_object();
    for (path, p) in projects.into_iter().flatten().filter(|(k, _)| norm(k) == wanted) {
        let s = &p["mcpServers"]["SAP-Dev"];
        if s.is_null() {
            continue;
        }
        found = true;
        // VS Code oturumu küçük harfli sürücüyü (c:/), terminal büyük harfli olanı kullanabilir.
        let who = if path.starts_with(|c: char| c.is_ascii_lowercase()) { "VS Code oturumlarının (c:/) kaydı" } else { "Terminal oturumlarının (C:/) kaydı" };
        if !s["url"].as_str().is_some_and(|u| u.contains(&format!(":{port}/"))) {
            out.push(format!("{who} başka bir porta bakıyor; {port} olmalı."));
        }
        let auth = s["headers"]["Authorization"].as_str().unwrap_or("");
        if !token.is_empty() && auth.strip_prefix("Bearer ").map(str::trim) != Some(token) {
            out.push(format!("{who} eski veya yanlış token kullanıyor."));
        }
    }
    if !found {
        out.push("Claude Code'da bu klasör için SAP-Dev kaydı yok.".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use std::fs;

    fn kur(d: &Gecici, id: &str, port: u16) {
        let ws = json!({"folders":[{"path":"."},{"name":"V_80","uri":"abap:/repotree-v1/V_80"}],"settings":{"window.title":"[V - MÜŞTERİ - CLOUD]",
            "adt.mcpServer.enabled":true,"adt.mcpServer.port":port,"adt.mcpServer.accessRestrictions":{"destinations":"V_80","packages-objectChanges":"Z*","baska":"kalir"}}});
        fs::create_dir_all(d.0.join(id)).unwrap();
        fs::write(d.0.join(id).join(format!("{id}.code-workspace")), ws.to_string()).unwrap();
    }

    #[test]
    fn cloud_ayarlari_degisir() {
        let d = Gecici::new("cloud");
        kur(&d, "V", 2234);
        kur(&d, "W", 2235);
        let k = d.0.join("_kokpit");
        let r = |port, destination: &str, p: &str| EditCloud { port, destination: destination.into(), paketler: vec![p.into()] };
        for (r, neden) in [(r(2235, "V_80", "Z*"), "W"), (r(80, "V_80", "Z*"), "1024"), (r(2236, "a b", "Z*"), "Destination"), (r(2236, "V_80", "*"), "tek tek")] {
            let e = update(&d.0, &k, "V", &r).unwrap_err();
            assert!(e.contains(neden), "{e}");
        }
        assert!(!k.exists());
        update(&d.0, &k, "V", &r(2236, "V_100", "zpp")).unwrap();
        let c = musteri::find(&d.0, "V").unwrap().cloud.unwrap();
        assert_eq!((c.port, c.destination.as_str(), c.packages.as_str(), c.enabled), (2236, "V_100", "ZPP", true));
        let t = fs::read_to_string(d.0.join("V/V.code-workspace")).unwrap();
        assert!(t.contains("abap:/repotree-v1/V_100") && !t.contains("V_80") && t.contains("kalir"));
        restart(&d.0, "V", Duration::ZERO).unwrap();
        assert!(musteri::find(&d.0, "V").unwrap().cloud.unwrap().enabled);
    }

    #[test]
    fn token_uyusmazligi_bulunur_ama_gosterilmez() {
        let kayit = |port: u16, t: &str| json!({"mcpServers":{"SAP-Dev":{"url":format!("http://localhost:{port}/mcp"),"headers":{"Authorization":format!("Bearer {t}")}}}});
        let code = json!({"adt.mcpServer.token":"DOGRU"});
        let dir = Path::new(r"C:\Mcp\V");
        let iyi = json!({"projects":{"C:/Mcp/V":kayit(2234,"DOGRU"),"c:/mcp/v":kayit(2234,"DOGRU"),"C:/Mcp/W":kayit(1,"X")}});
        assert!(compare(dir, 2234, &iyi, &code).is_empty());
        let kotu = json!({"projects":{"C:/Mcp/V":kayit(2234,"DOGRU"),"c:/Mcp/V":kayit(9,"YANLIS")}});
        let s = compare(dir, 2234, &kotu, &code);
        assert!(s.len() == 2 && s.iter().all(|m| m.contains("(c:/)") && !m.contains("YANLIS") && !m.contains("DOGRU")), "{s:?}");
        assert_eq!(compare(dir, 2234, &Value::Null, &Value::Null).len(), 2);
    }
}
