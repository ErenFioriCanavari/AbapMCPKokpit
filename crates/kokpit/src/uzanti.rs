//! Müşteri klasöründe Claude Code plugin ve skill'lerini açıp kapatma (`.claude\settings.local.json`).
//! Kurulu plugin'leri ve müşterideki durumlarını `claude plugin list --json` söyler.

use crate::ayar::{self, Closed};
use crate::{dosya, kit, musteri};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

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
    /// claude.ai hesabından eşitlenen.
    pub eslenen: bool,
    /// Kokpit'in kendi skill'i; toplu kapatmada açık kalır.
    pub sistem: bool,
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

fn skills_in(dir: &Path, klasorde: bool, eslenen: bool) -> impl Iterator<Item = Skill> + '_ {
    entries(dir).filter_map(move |p| {
        let text = dosya::read_text(&p.join("SKILL.md"))?;
        let folder = p.file_name()?.to_string_lossy().to_string();
        let ad = front(&text, "name").map_or(folder, String::from);
        Some(Skill {
            // Ayar ada göre işler: aynı adlı kişisel skill kapatılsa Kokpit'inki de kapanırdı.
            sistem: kit::skill_names().any(|k| k == ad),
            ad,
            klasorde,
            eslenen,
            aciklama: front(&text, "description").unwrap_or("").to_string(),
            acik: true,
        })
    })
}

/// Müşteride geçerli bütün skill'ler. Eşitlenenler hesap başına ayrı klasördedir: `skills\synced\<hesap>\<skill>`.
fn skills(dir: &Path, home: &Path) -> Vec<Skill> {
    let own = home.join("skills");
    let mut l: Vec<Skill> = skills_in(&dir.join(".claude").join("skills"), true, false).chain(skills_in(&own, false, false)).collect();
    for account in entries(&own.join("synced")).filter(|p| p.is_dir()) {
        for s in skills_in(&account, false, true) {
            if !l.iter().any(|x| x.ad == s.ad) {
                l.push(s);
            }
        }
    }
    l
}

fn plugins(dir: &Path, claude: impl Fn(&Path) -> Result<String, String>) -> Result<Vec<Plugin>, String> {
    let l: Vec<Value> = serde_json::from_str(&claude(dir)?).map_err(|_| "Claude Code'un plugin listesi okunamadı.")?;
    Ok(l.iter().filter_map(plugin).collect())
}

fn settings_path(dir: &Path) -> PathBuf {
    dir.join(".claude").join("settings.local.json")
}

pub fn list(mcp_dir: &Path, id: &str, home: &Path, claude: impl Fn(&Path) -> Result<String, String>) -> Result<Uzantilar, String> {
    musteri::find(mcp_dir, id)?;
    let dir = mcp_dir.join(id);
    let (mut plugins, hata) = match plugins(&dir, claude) {
        Ok(l) => (l, None),
        Err(e) => (vec![], Some(e)),
    };
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    let own = dosya::read_text(&settings_path(&dir)).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or(Value::Null);
    let mut skills = skills(&dir, home);
    for s in &mut skills {
        s.acik = own["skillOverrides"][&s.ad] != "off";
    }
    skills.sort_by(|a, b| (!a.klasorde, &a.ad).cmp(&(!b.klasorde, &b.ad)));
    Ok(Uzantilar { plugins, skills, hata })
}

/// `settings.local.json` içindeki iki listeyi (`enabledPlugins`, `skillOverrides`) değiştirir; dosyanın diğer ayarları kalır.
/// Değişiklik yoksa dosyaya dokunulmaz, varsa önce yedeklenir.
fn edit(mcp_dir: &Path, kokpit_dir: &Path, id: &str, f: impl FnOnce(&mut Map<String, Value>, &mut Map<String, Value>)) -> Result<(), String> {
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
    let old = v.clone();
    let get = |key: &str| old[key].as_object().cloned().unwrap_or_default();
    let (mut plugins, mut skills) = (get("enabledPlugins"), get("skillOverrides"));
    f(&mut plugins, &mut skills);
    let Some(root) = v.as_object_mut() else { return Err("Ayar yazılamadı.".into()) };
    for (key, map) in [("enabledPlugins", plugins), ("skillOverrides", skills)] {
        if map.is_empty() {
            root.shift_remove(key);
        } else {
            root.insert(key.into(), Value::Object(map));
        }
    }
    if v == old {
        return Ok(());
    }
    if exists {
        dosya::backup(kokpit_dir, id, &path)?;
    } else {
        fs::create_dir_all(mcp_dir.join(id).join(".claude")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&path, &text).map_err(|e| format!("settings.local.json yazılamadı: {e}"))
}

/// Tek bir plugin'i veya skill'i açar, kapatır.
pub fn set(mcp_dir: &Path, kokpit_dir: &Path, id: &str, plugin: bool, name: &str, on: bool) -> Result<(), String> {
    let _guard = lock();
    musteri::find(mcp_dir, id)?;
    if name.is_empty() {
        return Err("Ad boş olamaz.".into());
    }
    edit(mcp_dir, kokpit_dir, id, |plugins, skills| {
        if plugin {
            plugins.insert(name.into(), json!(on));
        } else if on {
            skills.shift_remove(name);
        } else {
            skills.insert(name.into(), json!("off"));
        }
    })?;
    // Elle yapılan seçim varsayılandan önce gelir: kapatılan, varsayılan geri alınınca açılmaz; açılan yeniden kapatılmaz.
    let (off, mut applied) = ayar::extensions(kokpit_dir)?;
    let mut c = applied.remove(id).unwrap_or_default();
    let list = if plugin { &mut c.plugins } else { &mut c.skills };
    list.retain(|x| x != name);
    if on && off {
        list.push(name.into());
    }
    remember(kokpit_dir, id, c)
}

fn remember(kokpit_dir: &Path, id: &str, c: Closed) -> Result<(), String> {
    ayar::set_closed(kokpit_dir, id, Some(c).filter(|c| *c != Closed::default()))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Kapatilan {
    pub adet: usize,
    /// Plugin listesi alınamadıysa nedeni; skill'ler yine kapatılır.
    pub hata: Option<String>,
}

/// Müşteride açık olan bütün plugin'leri ve Kokpit'e ait olmayan skill'leri kapatır.
pub fn close_all(mcp_dir: &Path, kokpit_dir: &Path, id: &str, home: &Path, claude: impl Fn(&Path) -> Result<String, String>) -> Result<Kapatilan, String> {
    let _guard = lock();
    let u = list(mcp_dir, id, home, claude)?;
    let p: Vec<String> = u.plugins.into_iter().filter(|p| p.acik).map(|p| p.id).collect();
    let s: Vec<String> = u.skills.into_iter().filter(|s| s.acik && !s.sistem).map(|s| s.ad).collect();
    edit(mcp_dir, kokpit_dir, id, |plugins, skills| {
        plugins.extend(p.iter().map(|x| (x.clone(), json!(false))));
        skills.extend(s.iter().map(|x| (x.clone(), json!("off"))));
    })?;
    let mut c = ayar::extensions(kokpit_dir)?.1.remove(id).unwrap_or_default();
    c.plugins.retain(|x| !p.contains(x));
    c.skills.retain(|x| !s.contains(x));
    remember(kokpit_dir, id, c)?;
    Ok(Kapatilan { adet: p.len() + s.len(), hata: u.hata })
}

static WRITING: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// "Varsayılan olarak kapalı" ayarını bütün müşterilere uygular; ayar kapalıysa daha önce kapattıklarını geri açar.
/// Müşteride seçimi yapılmış olana dokunmaz. Uygulanamayanları döner.
pub fn sync(mcp_dir: &Path, kokpit_dir: &Path, home: &Path, claude: impl Fn(&Path) -> Result<String, String>) -> Vec<String> {
    let _guard = lock();
    let (off, mut applied) = match ayar::extensions(kokpit_dir) {
        Ok(x) => x,
        Err(e) => return vec![e],
    };
    if !off && applied.is_empty() {
        return vec![];
    }
    let mut warn = vec![];
    let installed = if off { plugins(mcp_dir, claude).unwrap_or_else(|e| { warn.push(e); vec![] }) } else { vec![] };
    for c in musteri::scan(mcp_dir) {
        let id = c.id;
        let mut done = applied.remove(&id).unwrap_or_default();
        let mut result = if off {
            let names: Vec<String> = skills(&mcp_dir.join(&id), home).into_iter().filter(|s| !s.sistem).map(|s| s.ad).collect();
            edit(mcp_dir, kokpit_dir, &id, |plugins, skills| {
                for p in &installed {
                    if !plugins.contains_key(&p.id) && !done.plugins.contains(&p.id) {
                        plugins.insert(p.id.clone(), json!(false));
                        done.plugins.push(p.id.clone());
                    }
                }
                for s in names {
                    if !skills.contains_key(&s) && !done.skills.contains(&s) {
                        skills.insert(s.clone(), json!("off"));
                        done.skills.push(s);
                    }
                }
            })
        } else {
            let r = edit(mcp_dir, kokpit_dir, &id, |plugins, skills| {
                plugins.retain(|k, v| *v != json!(false) || !done.plugins.contains(k));
                skills.retain(|k, v| *v != json!("off") || !done.skills.contains(k));
            });
            if r.is_ok() {
                done = Closed::default();
            }
            r
        };
        // Yazılamayan müşterinin kaydı değişmez; sonraki açılışta yeniden denenir.
        if result.is_ok() {
            result = remember(kokpit_dir, &id, done);
        }
        if let Err(e) = result {
            warn.push(format!("{id}: {e}"));
        }
    }
    warn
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

    const IKI: &str = r#"[{"id":"p1@x","enabled":true},{"id":"p2@x","enabled":false}]"#;

    fn hazir(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let (d, k, home) = kur(ad);
        yaz(d.0.join("B/B.code-workspace"), r#"{"folders":[{"path":"."}]}"#);
        yaz(d.0.join("A/.claude/skills/deploy/SKILL.md"), "x");
        yaz(d.0.join("A/.claude/skills/benim/SKILL.md"), "x");
        yaz(home.join("skills/kisisel/SKILL.md"), "x");
        yaz(home.join("skills/synced/hesap/docx/SKILL.md"), "---\nname: docx\n---\n");
        yaz(home.join("skills/synced/hesap/manifest.json"), "{}");
        (d, k, home)
    }

    fn ayar_oku(d: &Gecici, id: &str) -> Value {
        fs::read_to_string(settings_path(&d.0.join(id))).map_or(Value::Null, |t| serde_json::from_str(&t).unwrap())
    }

    #[test]
    fn tumunu_kapat_kokpitin_skillini_acik_birakir() {
        let (d, k, home) = hazir("uzanti-hepsi");
        let r = close_all(&d.0, &k, "A", &home, |_| Ok(IKI.into())).unwrap();
        assert_eq!(r, Kapatilan { adet: 4, hata: None });
        assert_eq!(ayar_oku(&d, "A"), json!({ "enabledPlugins": { "p1@x": false }, "skillOverrides": { "benim": "off", "kisisel": "off", "docx": "off" } }));
        let u = list(&d.0, "A", &home, |_| Ok("[]".into())).unwrap();
        assert_eq!(u.skills.iter().filter(|s| s.acik).map(|s| (s.ad.as_str(), s.sistem)).collect::<Vec<_>>(), [("deploy", true)]);
        assert!(u.skills.iter().any(|s| s.ad == "docx" && s.eslenen));
        // Plugin listesi alınamazsa skill'ler yine kapanır; kapalı olanlar yeniden sayılmaz.
        assert_eq!(close_all(&d.0, &k, "B", &home, |_| Err("yok".into())).unwrap(), Kapatilan { adet: 2, hata: Some("yok".into()) });
        assert_eq!(close_all(&d.0, &k, "B", &home, |_| Ok("[]".into())).unwrap().adet, 0);
    }

    #[test]
    fn varsayilan_kapali_uygulanir_ve_geri_alinir() {
        let (d, k, home) = hazir("uzanti-varsayilan");
        let esitle = |l: &'static str| sync(&d.0, &k, &home, |_| Ok(l.into()));
        // Ayar açılmadan hiçbir şeye dokunulmaz.
        assert!(esitle(IKI).is_empty() && ayar_oku(&d, "B").is_null());
        set(&d.0, &k, "A", false, "benim", false).unwrap(); // kullanıcının kendi seçimi
        ayar::set_extensions_off(&k, true).unwrap();
        assert!(esitle(IKI).is_empty());
        assert_eq!(ayar_oku(&d, "B"), json!({ "enabledPlugins": { "p1@x": false, "p2@x": false }, "skillOverrides": { "kisisel": "off", "docx": "off" } }));
        assert_eq!(ayar_oku(&d, "A")["skillOverrides"].get("deploy"), None);

        // Müşteride elle açılanlar sonraki açılışta kapanmaz; sonradan kurulan plugin kapanır.
        set(&d.0, &k, "B", false, "kisisel", true).unwrap();
        set(&d.0, &k, "B", true, "p1@x", true).unwrap();
        assert!(esitle(r#"[{"id":"p1@x"},{"id":"p2@x"},{"id":"yeni@x"}]"#).is_empty());
        assert_eq!(ayar_oku(&d, "B"), json!({ "enabledPlugins": { "p1@x": true, "p2@x": false, "yeni@x": false }, "skillOverrides": { "docx": "off" } }));

        // Kayıt, adı değişen müşteriyle taşınır.
        ayar::move_customer(&k, "B", Some("C")).unwrap();
        fs::rename(d.0.join("B"), d.0.join("C")).unwrap();

        // Geri alınınca yalnızca varsayılanın kapattıkları açılır.
        ayar::set_extensions_off(&k, false).unwrap();
        assert!(esitle(IKI).is_empty());
        assert_eq!((ayar_oku(&d, "A"), ayar_oku(&d, "C")), (json!({ "skillOverrides": { "benim": "off" } }), json!({ "enabledPlugins": { "p1@x": true } })));
        assert_eq!(ayar::extensions(&k).unwrap(), (false, Default::default()));
    }

    #[test]
    fn bozuk_ayar_dosyasi_digerlerini_engellemez() {
        let (d, k, home) = hazir("uzanti-bozuk");
        yaz(settings_path(&d.0.join("A")), "{ // yorum\n}");
        ayar::set_extensions_off(&k, true).unwrap();
        let w = sync(&d.0, &k, &home, |_| Ok(IKI.into()));
        assert!(w.len() == 1 && w[0].starts_with("A: "));
        assert_eq!(ayar_oku(&d, "B")["enabledPlugins"]["p1@x"], false);
        assert!(!ayar::extensions(&k).unwrap().1.contains_key("A"));
    }
}
