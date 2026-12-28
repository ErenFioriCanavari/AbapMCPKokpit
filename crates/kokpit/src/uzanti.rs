//! Müşteri klasöründe Claude Code plugin ve skill'lerini açıp kapatma (`.claude\settings.local.json`).
//! Kurulu plugin'leri ve müşterideki durumlarını `claude plugin list --json` söyler.

use crate::{dosya, musteri};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize)]
pub struct Plugin {
    /// `ad@pazar`; ayar dosyasındaki anahtar.
    pub id: String,
    pub ad: String,
    pub acik: bool,
    pub skill: usize,
    pub ajan: usize,
    pub hook: bool,
}

#[derive(Serialize)]
pub struct Skill {
    pub ad: String,
    /// Müşteri klasöründeki mi, kullanıcının kendi klasöründeki mi.
    pub klasorde: bool,
    pub aciklama: String,
    pub acik: bool,
}

#[derive(Serialize)]
pub struct Uzantilar {
    pub plugins: Vec<Plugin>,
    pub skills: Vec<Skill>,
    /// Plugin listesi alınamadıysa nedeni; skill'ler yine listelenir.
    pub hata: Option<String>,
}

/// Kullanıcının Claude klasörü.
pub fn claude_home() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude"))
}

/// `claude plugin list --json`, müşteri klasöründe. `cmd` üzerinden: kurulum .exe de .cmd de olabilir.
pub fn ask_claude(dir: &Path) -> Result<String, String> {
    let out = Command::new("cmd").args(["/d", "/c", "claude", "plugin", "list", "--json"])
        .current_dir(dir).creation_flags(CREATE_NO_WINDOW).output();
    match out {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => Err("Plugin listesi alınamadı. Claude Code kurulu ve güncel olmalı.".into()),
    }
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

fn plugin(v: &Value) -> Option<Plugin> {
    let id = v["id"].as_str()?.to_string();
    let path = v["installPath"].as_str().map(PathBuf::from).unwrap_or_default();
    let has = !path.as_os_str().is_empty();
    Some(Plugin {
        ad: id.split('@').next().unwrap_or("").to_string(),
        acik: v["enabled"].as_bool().unwrap_or(false),
        skill: if has { entries(&path.join("skills")).filter(|p| p.join("SKILL.md").is_file()).count() } else { 0 },
        ajan: if has { entries(&path.join("agents")).filter(|p| p.extension().is_some_and(|x| x == "md")).count() } else { 0 },
        hook: has && path.join("hooks").join("hooks.json").is_file(),
        id,
    })
}

/// SKILL.md başındaki `ad: değer` satırı.
fn front<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines();
    if lines.next()?.trim_start_matches('\u{feff}').trim() != "---" {
        return None;
    }
    lines.take_while(|l| l.trim() != "---")
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(|v| v.trim().trim_matches(['"', '\'']))
        .filter(|v| !v.is_empty() && !v.starts_with(['|', '>']))
}

fn skills_in(dir: &Path, klasorde: bool) -> impl Iterator<Item = Skill> + '_ {
    entries(dir).filter_map(move |p| {
        let text = dosya::read_text(&p.join("SKILL.md"))?;
        let folder = p.file_name()?.to_string_lossy().to_string();
        Some(Skill {
            ad: front(&text, "name").map_or(folder, String::from),
            klasorde,
            aciklama: front(&text, "description").unwrap_or("").to_string(),
            acik: true,
        })
    })
}

fn settings_path(dir: &Path) -> PathBuf {
    dir.join(".claude").join("settings.local.json")
}

pub fn list(mcp_dir: &Path, id: &str, home: &Path, claude: impl Fn(&Path) -> Result<String, String>) -> Result<Uzantilar, String> {
    musteri::find(mcp_dir, id)?;
    let dir = mcp_dir.join(id);
    let (mut plugins, hata) = match claude(&dir).and_then(|t| {
        serde_json::from_str::<Vec<Value>>(&t).map_err(|_| "Claude Code'un plugin listesi okunamadı.".into())
    }) {
        Ok(l) => (l.iter().filter_map(plugin).collect::<Vec<_>>(), None),
        Err(e) => (vec![], Some(e)),
    };
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    let own = dosya::read_text(&settings_path(&dir)).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or(Value::Null);
    let mut skills: Vec<Skill> = skills_in(&dir.join(".claude").join("skills"), true)
        .chain(skills_in(&home.join("skills"), false))
        .collect();
    for s in &mut skills {
        s.acik = own["skillOverrides"][&s.ad] != "off";
    }
    skills.sort_by(|a, b| (!a.klasorde, &a.ad).cmp(&(!b.klasorde, &b.ad)));
    Ok(Uzantilar { plugins, skills, hata })
}

/// `plugin` ise `enabledPlugins`, değilse `skillOverrides` değişir; dosyanın diğer ayarları kalır.
pub fn set(mcp_dir: &Path, kokpit_dir: &Path, id: &str, plugin: bool, name: &str, on: bool) -> Result<(), String> {
    musteri::find(mcp_dir, id)?;
    if name.is_empty() {
        return Err("Ad boş olamaz.".into());
    }
    let path = settings_path(&mcp_dir.join(id));
    let exists = path.exists();
    let mut v: Value = if exists {
        dosya::read_text(&path)
            .and_then(|t| serde_json::from_str(&t).ok())
            .filter(Value::is_object)
            .ok_or("settings.local.json yorum veya hata içeriyor; buradan değiştirilemez.")?
    } else {
        json!({})
    };
    let key = if plugin { "enabledPlugins" } else { "skillOverrides" };
    if !v[key].is_object() {
        v[key] = json!({});
    }
    let Some(map) = v[key].as_object_mut() else { return Err("Ayar yazılamadı.".into()) };
    if plugin {
        map.insert(name.into(), json!(on));
    } else if on {
        map.remove(name);
    } else {
        map.insert(name.into(), json!("off"));
    }
    if map.is_empty() {
        v.as_object_mut().map(|o| o.remove(key));
    }
    if exists {
        dosya::backup(kokpit_dir, id, &path)?;
    } else {
        fs::create_dir_all(mcp_dir.join(id).join(".claude")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&path, &text).map_err(|e| format!("settings.local.json yazılamadı: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use crate::yedek;

    fn yaz(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        yaz(d.0.join("A/A.code-workspace"), r#"{"folders":[{"path":"."}]}"#);
        let k = d.0.join("_kokpit");
        let home = d.0.join(".ev");
        (d, k, home)
    }

    #[test]
    fn plugin_ve_skiller_durumlariyla_listelenir() {
        let (d, k, home) = kur("uzanti-liste");
        yaz(d.0.join("A/.claude/skills/deploy/SKILL.md"), "---\nname: deploy\ndescription: Yayınlar\n---\n");
        yaz(home.join("skills/kisisel/SKILL.md"), "gövde");
        let p = d.0.join("kurulu");
        yaz(p.join("skills/x/SKILL.md"), "");
        yaz(p.join("hooks/hooks.json"), "{}");
        let cikti = json!([{ "id": "super@synced", "enabled": true, "installPath": p }]).to_string();
        set(&d.0, &k, "A", false, "deploy", false).unwrap();

        let u = list(&d.0, "A", &home, |_| Ok(cikti.clone())).unwrap();
        let pl = &u.plugins[0];
        assert_eq!((pl.ad.as_str(), pl.acik, pl.skill, pl.ajan, pl.hook), ("super", true, 1, 0, true));
        let s: Vec<_> = u.skills.iter().map(|s| (s.ad.as_str(), s.klasorde, s.acik, s.aciklama.as_str())).collect();
        assert_eq!(s, [("deploy", true, false, "Yayınlar"), ("kisisel", false, true, "")]);

        // Claude yoksa skill'ler yine listelenir.
        let u = list(&d.0, "A", &home, |_| Err("yok".into())).unwrap();
        assert!(u.plugins.is_empty() && u.hata.as_deref() == Some("yok") && u.skills.len() == 2);
    }

    #[test]
    fn secim_diger_ayarlari_korur_ve_yedekten_doner() {
        let (d, k, _) = kur("uzanti-yaz");
        let yol = d.0.join("A/.claude/settings.local.json");
        yaz(yol.clone(), r#"{"permissions":{"allow":["x"]}}"#);
        let oku = || serde_json::from_str::<Value>(&fs::read_to_string(&yol).unwrap()).unwrap();

        set(&d.0, &k, "A", true, "super@synced", false).unwrap();
        set(&d.0, &k, "A", false, "deploy", false).unwrap();
        assert_eq!(oku(), json!({ "permissions": { "allow": ["x"] }, "enabledPlugins": { "super@synced": false }, "skillOverrides": { "deploy": "off" } }));
        set(&d.0, &k, "A", false, "deploy", true).unwrap();
        assert_eq!(oku().get("skillOverrides"), None);

        let ilk = yedek::list(&k, "A").pop().unwrap();
        assert_eq!(ilk.dosya, "settings.local.json");
        yedek::restore(&d.0, &k, "A", &ilk.ad).unwrap();
        assert_eq!(oku(), json!({ "permissions": { "allow": ["x"] } }));

        fs::write(&yol, "{ // yorum\n}").unwrap();
        assert!(set(&d.0, &k, "A", true, "super@synced", true).is_err());
        assert_eq!(fs::read_to_string(&yol).unwrap(), "{ // yorum\n}");
    }
}
