//! Ajan kiti: ortak kurallar, ajanlar ve skill'ler. Kaynağı exe'nin içindedir (`sablon\kit`).
//!
//! Ana klasöre bir kez kurulur (`.ai-rules`, `.claude\agents`, `.claude\skills`), müşteri klasörleri oraya klasör
//! bağlantısıyla bakar; böylece bir düzeltme bütün müşterilere geçer. Müşteriye özel olanlar `.ai-rules\local`,
//! `AGENTS.md` ve `CLAUDE.md` dosyalarındadır: eksikleri tamamlanır, yazılmış olan değişmez.
//! Yalnızca sap-adt ile çalışan müşterilerde kullanılır; ajanların araçları o sunucunundur.

use crate::musteri::{Customer, System};
use crate::{adt, bilgi, detay, dosya, guncelle, md, tasi, uygulama};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const FILES: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/kit.rs"));
/// Ana klasördeki yerler: kitteki klasör -> kurulduğu yer.
const PLACES: [(&str, &str); 3] = [("ai-rules/", ".ai-rules"), ("agents/", ".claude\\agents"), ("skills/", ".claude\\skills")];
/// Müşteri klasöründeki bağlantılar -> ana klasördeki hedefleri.
pub const LINKS: [(&str, &str); 3] = [(".ai-rules\\shared", ".ai-rules"), (".claude\\agents", ".claude\\agents"), (".claude\\skills", ".claude\\skills")];
const LOCAL: [(&str, &str); 3] = [
    ("Ui5Architecture", "Bu müşterinin UI5 mimarisi: BaseController yardımcıları, login/userInfo modeli, fragment yapısı, controller isimlendirmesi."),
    ("SapProcess", "Bu müşterinin iş süreçleri: süreç adımları, kullanılan BAPI/FM'ler, zorunlu alanlar ve bilinen tuzaklar."),
    ("Overrides", "Ortak kurallardan (.ai-rules/shared) sapmalar. Her madde hangi ortak kuralı neden ezdiğini belirtir."),
];
const APP_NOTE: &str = "- Amaç: <uygulamanın iş amacı>\n- Backend: <SEGW projesi, DPC_EXT, iş mantığı sınıfları, kullanılan BAPI/FM>\n- Ekranlar: <route/view, amaç>\n- Özel kurallar: <bu uygulamaya özel kurallar, bilinen kısıtlar>";
/// VS Code eklentisi için yazılmış kitin dosyası; üzerine kurulursa iki sunucunun kuralları karışırdı.
const FOREIGN: &str = ".ai-rules\\AbapRules\\abapfs-write-flow.md";
const FOREIGN_TEXT: &str = "Ana klasördeki .ai-rules VS Code eklentisine (ABAP FS) göre yazılmış; sap-adt kuralları üzerine kurulmadı.";
const NO_APP: &str = "henüz uygulama yok";
const DEPLOY: &str = "UI5 deploy aracı";

fn text(name: &str) -> String {
    FILES.iter().find(|f| f.0 == name).map(|f| f.1.replace("\r\n", "\n")).unwrap_or_default()
}

/// Ana klasöre kurulan dosyalar: (ana klasöre göre yol, metin).
fn shared() -> impl Iterator<Item = (String, String)> {
    FILES.iter().filter_map(|(f, t)| {
        let (from, to) = PLACES.iter().find(|p| f.starts_with(p.0))?;
        Some((format!("{to}\\{}", f[from.len()..].replace('/', "\\")), t.replace("\r\n", "\n")))
    })
}

#[derive(Serialize, Deserialize, Default, PartialEq, Clone)]
struct Installed {
    /// Kokpit'in en son yazdığı (veya önerdiği) sürümün özeti.
    #[serde(default)]
    dosyalar: BTreeMap<String, String>,
    /// Elle değiştirildiği için yeni sürümü yanına `.yeni` olarak konanlar.
    #[serde(default)]
    bekleyen: Vec<String>,
}

fn manifest(kokpit: &Path) -> PathBuf {
    kokpit.join("kit.json")
}

fn load(kokpit: &Path) -> Installed {
    dosya::read_text(&manifest(kokpit)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn err(p: &Path, e: impl std::fmt::Display) -> String {
    format!("{} yazılamadı: {e}", p.display())
}

fn write(p: &Path, t: &str) -> Result<(), String> {
    p.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| dosya::write_safe(p, t)).map_err(|e| err(p, e))
}

/// Ortak dosyaları ana klasöre kurar ve günceller. Elle değiştirilmiş dosyaya dokunulmaz.
pub fn install(root: &Path, kokpit: &Path) -> Result<(), String> {
    for (_, to) in PLACES {
        if fs::symlink_metadata(root.join(to)).is_ok_and(|m| !m.is_dir()) {
            return Err(format!("{} bir bağlantı veya dosya; ortak kurallar oraya kurulmaz.", root.join(to).display()));
        }
    }
    if root.join(FOREIGN).is_file() {
        return Err(FOREIGN_TEXT.into());
    }
    let old = load(kokpit);
    let mut new = old.clone();
    for (rel, want) in shared() {
        let p = root.join(&rel);
        let hash = guncelle::text_hash(&want)?;
        let known = old.dosyalar.get(&rel);
        let now = dosya::read_text(&p);
        let side = root.join(format!("{rel}.yeni"));
        match &now {
            None if p.exists() => return Err(format!("{} okunamadı.", p.display())),
            Some(t) if *t == want => {}
            Some(t) if known != Some(&guncelle::text_hash(t)?) => {
                // Elle değiştirilmiş: yeni sürüm yalnızca değiştiğinde ve yanına konur.
                if known != Some(&hash) {
                    write(&side, &want)?;
                    if !new.bekleyen.contains(&rel) {
                        new.bekleyen.push(rel.clone());
                    }
                    new.dosyalar.insert(rel, hash);
                }
                continue;
            }
            _ => write(&p, &want)?,
        }
        new.dosyalar.insert(rel, hash);
    }
    // Kitten çıkan dosya, değiştirilmemişse kaldırılır.
    let current: Vec<String> = shared().map(|x| x.0).collect();
    for (rel, hash) in &old.dosyalar {
        if !current.contains(rel) {
            let p = root.join(rel);
            if dosya::read_text(&p).is_some_and(|t| guncelle::text_hash(&t).is_ok_and(|h| h == *hash)) {
                fs::remove_file(&p).map_err(|e| err(&p, e))?;
            }
            new.dosyalar.remove(rel);
        }
    }
    new.bekleyen.retain(|r| root.join(format!("{r}.yeni")).is_file());
    for f in ["_TEMPLATE.md", "CHANGELOG.md"] {
        let p = root.join(".ai-rules").join(f);
        if !p.exists() {
            write(&p, &text(&format!("ortak/{f}")))?;
        }
    }
    if new != old {
        write(&manifest(kokpit), &(serde_json::to_string_pretty(&new).map_err(|e| e.to_string())? + "\n"))?;
    }
    Ok(())
}

/// Klasör bağlantısını kurar. Dolu klasöre ve başka yeri gösteren bağlantıya dokunulmaz.
fn link(link: &Path, to: &Path) -> Result<(), String> {
    if let Ok(m) = fs::symlink_metadata(link) {
        if m.is_dir() {
            if fs::read_dir(link).is_ok_and(|mut d| d.next().is_some()) {
                return Err(format!("{} dolu bir klasör; ortak klasöre bağlanmadı.", link.display()));
            }
        } else if let Ok(now) = fs::canonicalize(link) {
            let same = fs::canonicalize(to).is_ok_and(|t| t == now);
            return if same { Ok(()) } else { Err(format!("{} başka bir klasöre bağlı ({}); değiştirilmedi.", link.display(), now.display().to_string().trim_start_matches(r"\\?\"))) };
        }
    }
    link.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| tasi::junction(link, to))
        .map_err(|e| format!("{} bağlantısı kurulamadı: {e}", link.display()))
}

/// Müşteri silinmeden önce: bağlantılar kaldırılır ki ortak klasörün içi de silinmesin.
pub fn unlink(dir: &Path) -> Result<(), String> {
    for (l, _) in LINKS {
        let p = dir.join(l);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            fs::remove_dir(&p).map_err(|e| format!("{} bağlantısı kaldırılamadı: {e}", p.display()))?;
        }
    }
    Ok(())
}

/// Müşteri kartındaki uyarılar.
pub fn problems(root: &Path, dir: &Path, out: &mut Vec<String>) {
    if root.join(FOREIGN).is_file() {
        out.push(FOREIGN_TEXT.into());
        return;
    }
    for (l, to) in LINKS {
        if manifest(&root.join("_kokpit")).is_file() && root.join(to).is_dir() && fs::read_dir(dir.join(l)).map_or(true, |mut d| d.next().is_none()) {
            out.push(format!("{l} ortak klasöre bağlı değil; yapay zekâ oradaki kuralları okuyamaz."));
        }
    }
    let n = load(&root.join("_kokpit")).bekleyen.iter().filter(|r| root.join(format!("{r}.yeni")).is_file()).count();
    if n > 0 {
        out.push(format!("Ortak kuralların {n} dosyası elle değiştirilmiş; yeni sürümleri yanlarında .yeni uzantısıyla duruyor. Birleştirip .yeni dosyasını silin."));
    }
}

/// Ana sistem: config.json'daki `defaultSystem`.
fn main_system(c: &Customer) -> Option<&System> {
    let adt = || c.systems.iter().filter(|s| s.launcher == adt::LAUNCHER);
    adt().find(|s| s.read_only_source == "config").or_else(|| adt().next())
}

fn or(v: &str, empty: &str) -> String {
    if v.is_empty() { empty.into() } else { v.replace('|', "/") }
}

/// Sistemden okunan profil: (etiket, değer). Bilinmeyen boş kalır.
fn profile(dir: &Path, main: &System, apps: &[uygulama::App]) -> Vec<(&'static str, String)> {
    let i = main.bilgi.clone().unwrap_or_default();
    let kind = if i.urun.starts_with("S/4HANA") { format!("S/4HANA on-premise ({})", i.urun.trim_start_matches("S/4HANA").trim()) } else { i.urun };
    let deploy = if apps.is_empty() { NO_APP.into() } else { detay::deploy_tool(dir, apps) };
    vec![("Sistem tipi", kind), ("ABAP release (SAP_BASIS)", i.release), ("SAPUI5 sürümü (sistem)", i.ui5), (DEPLOY, deploy)]
}

fn host(url: &str) -> String {
    let h = url.split_once("://").map_or(url, |x| x.1);
    h.split([':', '/']).next().unwrap_or("").to_string()
}

fn agents_template(id: &str, dir: &Path, c: &Customer, main: &System, sid: &str, apps: &[uygulama::App]) -> String {
    let find = |f: &dyn Fn(&&System) -> bool| c.systems.iter().find(|s| s.name != main.name && f(s)).map(|s| host(&s.url)).unwrap_or_default();
    let mut packages = main.packages.clone();
    packages.extend(apps.iter().map(|a| a.paket.clone()).filter(|p| !p.is_empty()));
    packages.sort();
    packages.dedup();
    let p = profile(dir, main, apps);
    let mut t = text("musteri/AGENTS.md");
    for (k, v) in [
        ("MUSTERI", id.to_string()), ("BAGLANTI", main.name.clone()), ("BAGLANTI_ID", main.name.to_lowercase()), ("SID", or(sid, "<SID>")),
        ("ABAP_URL", main.url.clone()), ("CLIENT", main.client.clone()), ("DIL", "TR".into()), ("MCP_SUNUCU", adt::SERVER.into()),
        ("DEV_HOST", host(&main.url)), ("QA_HOST", or(&find(&|s| !s.live), "<host>")), ("PRD_HOST", or(&find(&|s| s.live), "<host>")),
        ("SISTEM_TIPI", or(&p[0].1, "<S/4HANA on-premise ...>")), ("RELEASE", or(&p[1].1, "<755 / 758 ...>")), ("UI5", or(&p[2].1, "<1.96 / 1.108 ...>")),
        ("DEPLOY", or(&p[3].1, "<fiori deploy / nwabap-deployer / ...>")),
        ("PAKETLER", or(&packages.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", "), "<ZPM: bakım uygulamaları ...>")),
    ] {
        t = t.replace(&format!("{{{{{k}}}}}"), &v);
    }
    t
}

/// Metinde yalnızca Kokpit'in yazdıkları mı var (başlık, işaretli bölümler, bağlantı tablosu)?
fn only_ours(t: &str, id: &str, main: &System, sid: &str) -> bool {
    let mut t = t.replace("\r\n", "\n");
    for (a, b) in [("<!-- KOKPIT:KURAL:START", "<!-- KOKPIT:KURAL:END -->"), ("<!-- KOKPIT:SISTEM:START", "<!-- KOKPIT:SISTEM:END -->"), ("<!-- AUTO:UYGULAMALAR:START", "<!-- AUTO:UYGULAMALAR:END -->")] {
        if let Some((x, y)) = t.find(a).and_then(|x| Some((x, x + t[x..].find(b)? + b.len()))) {
            t.replace_range(x..y, "");
        }
    }
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    let rest = words(&t.replace("\n## Uygulamalar\n", "\n"));
    let title = words(&format!("# {id}"));
    rest == title || rest == [title, words(&adt::agents_section(main, sid))].concat()
}

/// `f` metni değiştirirse yedek alıp yazar. Dosya yoksa `f` boş metinle çağrılır.
fn edit(kokpit: &Path, id: &str, p: &Path, f: impl Fn(&str) -> String) -> Result<(), String> {
    let old = dosya::read_text(p);
    if old.is_none() && p.exists() {
        return Err(format!("{} okunamadı.", p.display()));
    }
    let new = md::keep_eol(old.as_deref().unwrap_or(""), f);
    if old.as_deref() == Some(new.as_str()) {
        return Ok(());
    }
    if old.is_some() {
        dosya::backup(kokpit, id, p)?;
    }
    write(p, &new)
}

fn agents(t: &str, id: &str, dir: &Path, c: &Customer, main: &System, apps: &[uygulama::App]) -> String {
    let sid = Some(bilgi::cell(&bilgi::without_block(t), "SID")).filter(|s| !s.is_empty())
        .or(main.bilgi.as_ref().map(|i| i.sid.clone())).unwrap_or_default();
    let template = agents_template(id, dir, c, main, &sid, apps);
    let mut t = if t.trim().is_empty() || only_ours(t, id, main, &sid) { template } else { md::add_missing(t, &template) };
    for a in apps {
        t = md::add_sub(&t, "Uygulama notları", &a.klasor, APP_NOTE);
    }
    // Yalnızca boş bırakılmış (`<...>`) alanlar doldurulur.
    for (label, value) in profile(dir, main, apps).into_iter().filter(|x| !x.1.is_empty()) {
        let now = bilgi::cell(&t, label);
        if now.is_empty() || (label == DEPLOY && now == NO_APP) {
            t = adt::set_cell(&t, label, &value).unwrap_or(t);
        }
    }
    // Platformu kullanıcı elle yazmış olabilir; ikinci bir satır eklenmez.
    let own = t.contains("<!-- AUTO:PLATFORM:START") || !t.lines().any(|l| l.starts_with("Platform kodu:"));
    if own { md::put_auto(&t, "PLATFORM", "Müşteri profili", &text("musteri/platform-gui.md")) } else { t }
}

fn claude(t: &str) -> String {
    let template = text("musteri/CLAUDE.md");
    if t.trim().is_empty() {
        return template;
    }
    let t = t.replace(&format!("\n{}", adt::APPROVAL), ""); // geçişte eklenen kısa bölümün yerini şablonunki alır
    let t = if t.lines().any(|l| l.trim() == "@AGENTS.md") { t } else { format!("@AGENTS.md\n\n{t}") };
    md::add_missing(&t, &template)
}

/// `.claude\settings.json`: yoksa yazılır, varsa ilk seferde eksik izinler eklenir. Var olan izin değişmez.
fn settings(dir: &Path) -> Result<(), String> {
    let p = dir.join(".claude").join("settings.json");
    let mut want: Value = serde_json::from_str(&text("musteri/settings.json")).map_err(|e| e.to_string())?;
    if !dir.join(".claude\\agents\\sap-developer.md").is_file() {
        want.as_object_mut().map(|o| o.shift_remove("agent")); // olmayan ajanla Claude açılmaz
    }
    let mut v = if p.exists() {
        dosya::read_text(&p).and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_object)
            .ok_or(".claude\\settings.json geçerli JSON değil; önce o düzeltilmeli.")?
    } else {
        json!({})
    };
    if v["enabledMcpjsonServers"].as_array().is_some_and(|l| l.iter().any(|x| x == adt::SERVER)) {
        return Ok(()); // daha önce eklendi; kullanıcının sonradan sildiği izin geri gelmesin
    }
    for k in ["agent", "env"] {
        if v[k].is_null() && !want[k].is_null() {
            v[k] = want[k].clone();
        }
    }
    let servers = v["enabledMcpjsonServers"].as_array().cloned().unwrap_or_default();
    v["enabledMcpjsonServers"] = Value::Array(servers.into_iter().chain([json!(adt::SERVER)]).collect());
    if !v["permissions"].is_object() {
        v["permissions"] = json!({});
    }
    let lists = ["allow", "ask", "deny"];
    let known: Vec<Value> = lists.iter().flat_map(|k| v["permissions"][k].as_array().cloned().unwrap_or_default()).collect();
    for k in lists {
        let add = want["permissions"][k].as_array().cloned().unwrap_or_default().into_iter().filter(|x| !known.contains(x));
        let l: Vec<Value> = v["permissions"][k].as_array().cloned().unwrap_or_default().into_iter().chain(add).collect();
        v["permissions"][k] = Value::Array(l);
    }
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null());
    }
    write(&p, &(serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n"))
}

/// Müşteri klasörünü kite göre kurar veya eksiklerini tamamlar. Kurulamayan bağlantıların uyarılarını döndürür.
pub fn customer(root: &Path, kokpit: &Path, c: &Customer) -> Result<Vec<String>, String> {
    let (id, dir) = (c.id.as_str(), root.join(&c.id));
    let main = main_system(c).ok_or("sap-adt sistemi yok.")?;
    let warn: Vec<String> = LINKS.iter().filter_map(|(l, to)| link(&dir.join(l), &root.join(to)).err()).collect();
    if !dir.join(".ai-rules\\shared\\AgentRules\\common.md").is_file() {
        return Err(warn.join(" "));
    }
    for (name, about) in LOCAL {
        let p = dir.join(".ai-rules\\local").join(name).join("README.md");
        if !p.exists() {
            write(&p, &format!("# {name}\n\n{about}\n"))?;
        }
    }
    let state = dir.join(".ai-state");
    for d in ["tmp", "backups", "apps"] {
        fs::create_dir_all(state.join(d)).map_err(|e| err(&state, e))?;
    }
    if !state.join("README.md").exists() {
        write(&state.join("README.md"), &text("musteri/ai-state.md"))?;
    }
    let apps = uygulama::list(&dir);
    edit(kokpit, id, &dir.join("AGENTS.md"), |t| agents(t, id, &dir, c, main, &apps))?;
    edit(kokpit, id, &dir.join("CLAUDE.md"), claude)?;
    settings(&dir)?;
    uygulama::write_table(&dir)?;
    Ok(warn)
}

/// Sunucunun denetlediği kurallardan, kitin bir dosyasında anlatılanlar (`enforced_by`).
pub fn covers(rule: &str) -> bool {
    FILES.iter().filter_map(|f| f.1.lines().take(12).find_map(|l| l.strip_prefix("enforced_by:")))
        .any(|l| l.trim().trim_matches(['[', ']']).split(',').any(|x| x.trim() == rule))
}

/// Müşterinin okuduğu ortak kural dosyaları: (müşteri klasörüne göre yol, metin).
pub fn rule_files(dir: &Path) -> Vec<(String, String)> {
    let mut l: Vec<(String, String)> = FILES.iter().filter_map(|f| f.0.strip_prefix("ai-rules/").filter(|f| f.ends_with(".md")))
        .filter_map(|f| Some((format!(".ai-rules/shared/{f}"), dosya::read_text(&dir.join(".ai-rules\\shared").join(f))?))).collect();
    l.sort_by_key(|x| !x.0.contains("/AgentRules/")); // ajanların ortak kuralları başta
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use crate::{ayar, kural, musteri};

    /// sap-adt ile bağlı, başka dosyası olmayan müşteri.
    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        for (p, t) in [
            (a.join(".mcp.json"), r#"{"mcpServers":{"sap-adt":{"command":"vsp-baslat.exe","args":["--sap-adt","Ornek","s.mjs","c.json"]}}}"#),
            (a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local:44300","client":"100","user":"U","password":"env:X"},"SAP-Test":{"host":"https://qas.ornek.local","client":"200","user":"U","password":"env:Y"}},"packages":{"allow":["ZPP"]}}"#),
            (a.join(".kokpit/sistemler.json"), r#"{"sistemler":[{"url":"https://dev.ornek.local:44300","client":"100","sid":"ABC","urun":"S/4HANA 2023 SP 2","release":"758","ui5":"1.120.7"}]}"#),
            (a.join("uyg/webapp/manifest.json"), r#"{"sap.app":{"id":"com.x.uyg","dataSources":{"m":{"uri":"/sap/opu/odata/sap/ZPP_SRV/"}}}}"#),
            (a.join("uyg/package.json"), r#"{"scripts":{"deploy":"fiori deploy"}}"#),
        ] {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        }
        (d, k, a)
    }

    fn oku(p: impl AsRef<Path>) -> String {
        fs::read_to_string(p).unwrap()
    }

    /// Müşteri klasöründeki dosyalar ve içerikleri (bağlantıların içi hariç).
    fn hepsi(dir: &Path) -> BTreeMap<PathBuf, String> {
        let mut out = BTreeMap::new();
        for e in fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() { out.extend(hepsi(&e.path())) } else if e.path().is_file() { out.insert(e.path(), oku(e.path())); }
        }
        out
    }

    #[test]
    fn yeni_musteri_kite_gore_kurulur() {
        let (d, k, a) = kur("kit-yeni");
        ayar::set_developer(&k, "ayilmaz").unwrap();
        ayar::set_rule(&k, Some("Ornek"), "SELECT_STAR", false).unwrap();
        let l = kural::sync(&d.0, &k, "Ornek").unwrap();
        assert!(l.len() > 40 && l[0].yol.ends_with("kokpit.md") && l[1].yol.contains("AgentRules"));

        let ag = oku(a.join("AGENTS.md"));
        for x in ["# Ornek — AI", "| MCP bağlantı kimliği | sap-dev |", "| SID | ABC |", "| ADT URL | https://dev.ornek.local:44300 |", "| Client / dil | 100 / TR |",
            "| Sistem tipi | S/4HANA on-premise (2023 SP 2) |", "| ABAP release (SAP_BASIS) | 758 |", "| SAPUI5 sürümü (sistem) | 1.120.7 |", "| UI5 deploy aracı | fiori deploy |",
            "| QA | qas.ornek.local |", "| PRD | <host> |", "amaçlı):** `ZPP`", "\nPlatform kodu: gui\n", "| `uyg/` | `com.x.uyg` |", "### uyg\n\n- Amaç: <", "`.ai-state/apps/<klasör>.md`"] {
            assert!(ag.contains(x), "{x}\n{ag}");
        }
        assert!(!ag.contains("{{") && !ag.contains(".ai-rules/kokpit/"));
        // Tablodaki her kural dosyası müşteri klasöründen okunur.
        let yollar: Vec<&str> = ag.lines().filter(|l| l.starts_with("| ")).filter_map(|l| l.split('`').nth(1)).filter(|p| p.starts_with(".ai-rules/")).collect();
        assert_eq!(yollar[..3], [".ai-rules/shared/AgentRules/common.md", ".ai-rules/local/Overrides/kokpit.md", ".ai-rules/shared/AgentRules/rule-map.md"]);
        assert!(yollar.len() == 4 && yollar.iter().all(|p| a.join(p).is_file()), "{yollar:?}");
        // Haritadaki her dosya da.
        for f in ["AbapRules/working-mode.md", "AbapTemplates/report-skeleton.md", "Ui5Rules/coding.md", "tools/ui5-sync.mjs", "validator.json"] {
            assert!(a.join(".ai-rules/shared").join(f).is_file(), "{f}");
        }
        assert!(a.join(".claude/agents/sap-developer.md").is_file() && a.join(".claude/skills/deploy/SKILL.md").is_file());
        for f in [".ai-rules/local/SapProcess/README.md", ".ai-state/README.md", ".ai-state/tmp", ".ai-state/backups", ".ai-state/apps/uyg.md", "GEMINI.md"] {
            assert!(a.join(f).exists(), "{f}");
        }
        assert!(!a.join(".ai-rules/kokpit").exists());
        assert!(oku(a.join("CLAUDE.md")).starts_with("@AGENTS.md\n\n# Claude Code'a özel"));
        let s: Value = serde_json::from_str(&oku(a.join(".claude/settings.json"))).unwrap();
        assert!(s["permissions"]["allow"].as_array().unwrap().contains(&json!("Read(//**/.ai-rules/**)")));
        assert!(s["agent"] == "sap-developer" && s["permissions"]["ask"].as_array().unwrap().contains(&json!("mcp__sap-adt__set_work_plan")));
        let o = oku(a.join(".ai-rules/local/Overrides/kokpit.md"));
        assert!(o.contains("`AYILMAZ`") && o.contains("## Kapalı kurallar") && !o.contains("- **Kod yazılmadan"), "{o}");
        assert!(musteri::find(&d.0, "Ornek").unwrap().problems.iter().all(|p| !p.contains("kural")));

        // İkinci kez hiçbir dosya değişmez.
        let once = hepsi(&a);
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert!(hepsi(&a) == once);

        // Bağlantılar kalkınca ortak klasör durur.
        unlink(&a).unwrap();
        assert!(!a.join(".ai-rules/shared").exists() && d.0.join(".ai-rules/AgentRules/common.md").is_file());
        assert!(musteri::find(&d.0, "Ornek").unwrap().problems.iter().any(|p| p.contains("bağlı değil")));
    }

    /// vsp ile eklenen müşteri sap-adt'ye geçince konu dosyaları gider, şablon tam kurulur.
    #[test]
    fn vsp_den_gecen_musteri_kite_kavusur() {
        let d = Gecici::new("kit-gecis");
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Yeni"));
        for f in ["bin/sap-adt-mcp.mjs", "tools/vsp/vsp.exe"] {
            fs::create_dir_all(k.join(f).parent().unwrap()).unwrap();
            fs::write(k.join(f), "x").unwrap();
        }
        let ekle = |rol: &str, client: &str| crate::sistem::add(&d.0, &k, &serde_json::from_value(json!({"musteri":"Yeni","rol":rol,"url":"https://dev.ornek.local:44300","sid":"ABC","client":client,"kullanici":"U","sifre":"","paketler":["ZPP"]})).unwrap(), |_, _, _| Ok(()));
        assert!(ekle("Dev", "100").unwrap().yeni);
        kural::sync(&d.0, &k, "Yeni").unwrap();
        assert!(a.join(".ai-rules/kokpit/temel.md").is_file() && !d.0.join(".ai-rules").exists());

        adt::migrate_with(&d.0, &k, "Yeni", &adt::Migration { sid: "ABC".into() }, |_| Ok(Some(adt::tests::sert()))).unwrap();
        kural::sync(&d.0, &k, "Yeni").unwrap();
        let ag = oku(a.join("AGENTS.md"));
        assert!(ag.starts_with("# Yeni — AI") && ag.contains("| SID | ABC |") && ag.matches("## Sistem ve bağlantı").count() == 1, "{ag}");
        assert!(ag.contains("| UI5 deploy aracı | henüz uygulama yok |") && !a.join(".ai-rules/kokpit").exists());
        assert!(a.join(".ai-rules/local/Overrides/kokpit.md").is_file() && !oku(a.join("CLAUDE.md")).contains("## Yazma onayı"));

        // Sonradan eklenenler: test sistemi sap-adt'ye, canlı sistem vsp'de kilitli.
        let t = ekle("Test", "200").unwrap();
        let p = ekle("Prod", "300").unwrap();
        assert!(!t.yeni && !p.yeni);
        let c = musteri::find(&d.0, "Yeni").unwrap();
        let s = |n: &str| musteri::find_system(&c, n).unwrap();
        assert!(s(&t.sistem).launcher == adt::LAUNCHER && s(&p.sistem).launcher != adt::LAUNCHER && s(&p.sistem).read_only_source == "flag" && s(&p.sistem).live);
        kural::sync(&d.0, &k, "Yeni").unwrap();

        // Silinince ortak klasör kalır.
        crate::duzenle::delete_customer(&d.0, &k, "Yeni", &[], |p| fs::remove_dir_all(p).map_err(|e| e.to_string()), |_| Ok(())).unwrap();
        assert!(d.0.join(".claude/agents/sap-developer.md").is_file());
    }

    #[test]
    fn elle_yazilanlar_kalir_eksikler_tamamlanir() {
        let (d, k, a) = kur("kit-elle");
        fs::create_dir_all(a.join(".claude/agents")).unwrap();
        fs::create_dir_all(a.join(".ai-rules/shared")).unwrap(); // boş klasör bağlantıya döner
        fs::write(a.join(".claude/agents/benim.md"), "x").unwrap();
        fs::write(a.join(".claude/settings.json"), r#"{"model":"opus","permissions":{"allow":["Bash(npm install*)"]}}"#).unwrap();
        fs::write(a.join("CLAUDE.md"), format!("# Ornek\r\n\r\nkuralım\r\n\r\n{}", adt::APPROVAL.replace('\n', "\r\n"))).unwrap();
        fs::write(a.join("AGENTS.md"), "# Benim\n\n## Müşteri profili\n\n| Sistem tipi | özel |\n| ABAP release (SAP_BASIS) | <755> |\n\n## Uygulama notları\n\n### uyg\n\nyazdım\n").unwrap();
        kural::sync(&d.0, &k, "Ornek").unwrap();
        let ag = oku(a.join("AGENTS.md"));
        assert!(ag.starts_with("# Benim\n\n<!-- KOKPIT:KURAL") && ag.contains("| Sistem tipi | özel |") && ag.contains("| ABAP release (SAP_BASIS) | 758 |"));
        assert!(ag.contains("### uyg\n\nyazdım\n") && !ag.contains("- Amaç: <") && ag.contains("## Sistem ve bağlantı"));
        for b in ["## Müşteri profili", "## Uygulama notları", "## Uygulamalar"] {
            assert_eq!(ag.matches(&format!("\n{b}\n")).count(), 1, "{b}");
        }
        let md = oku(a.join("CLAUDE.md"));
        assert!(md.contains("kuralım\r\n") && md.contains("## Onay kapısı") && !md.contains("## Yazma onayı") && !md.replace("\r\n", "").contains('\n'));
        // Dolu ajan klasörü ellenmez; olmayan ajan varsayılan yapılmaz.
        assert_eq!(oku(a.join(".claude/agents/benim.md")), "x");
        let s: Value = serde_json::from_str(&oku(a.join(".claude/settings.json"))).unwrap();
        assert!(s["agent"].is_null() && s["model"] == "opus");
        let (allow, ask) = (s["permissions"]["allow"].as_array().unwrap(), s["permissions"]["ask"].as_array().unwrap());
        assert!(allow.contains(&json!("mcp__sap-adt")) && allow[0] == "Bash(npm install*)" && !ask.contains(&json!("Bash(npm install*)")));
        assert!(a.join(".ai-rules/shared/AgentRules/common.md").is_file());
    }

    #[test]
    fn ortak_dosyada_elle_degisiklik_ezilmez() {
        let d = Gecici::new("kit-ortak");
        let k = d.0.join("_kokpit");
        install(&d.0, &k).unwrap();
        let (cds, rap) = (d.0.join(".ai-rules/AbapRules/cds.md"), d.0.join(".ai-rules/AbapRules/rap.md"));
        let kit = oku(&cds);
        // Önceki sürümün dosyası: değiştirilmemişse güncellenir, değiştirilmişse yanına .yeni konur.
        let mut m = load(&k);
        for p in [&cds, &rap] {
            fs::write(p, "eski").unwrap();
        }
        for f in ["cds", "rap"] {
            m.dosyalar.insert(format!(".ai-rules\\AbapRules\\{f}.md"), guncelle::text_hash("eski").unwrap());
        }
        m.dosyalar.insert(".ai-rules\\cikan.md".into(), guncelle::text_hash("c").unwrap());
        fs::write(d.0.join(".ai-rules/cikan.md"), "c").unwrap();
        fs::write(manifest(&k), serde_json::to_string(&m).unwrap()).unwrap();
        fs::write(&rap, "benim").unwrap();
        install(&d.0, &k).unwrap();
        let yeni = rap.with_extension("md.yeni");
        assert_eq!((oku(&cds), oku(&rap), yeni.is_file()), (kit, "benim".into(), true));
        assert!(!d.0.join(".ai-rules/cikan.md").exists() && load(&k).bekleyen.len() == 1);
        // Kullanıcı birleştirip .yeni'yi silince bir daha yazılmaz.
        fs::remove_file(&yeni).unwrap();
        install(&d.0, &k).unwrap();
        assert!(!yeni.exists() && oku(&rap) == "benim" && load(&k).bekleyen.is_empty());

        fs::write(d.0.join(FOREIGN), "x").unwrap();
        assert!(install(&d.0, &k).unwrap_err().contains("ABAP FS"));
    }

    #[test]
    fn kit_eksiksiz() {
        for f in ["musteri/AGENTS.md", "musteri/CLAUDE.md", "musteri/settings.json", "musteri/ai-state.md", "musteri/platform-gui.md", "ortak/CHANGELOG.md", "ortak/_TEMPLATE.md"] {
            assert!(!text(f).is_empty(), "{f}");
        }
        assert!(covers("OBJECT_NAMING") && covers("CLIENT") && !covers("YOK"));
        assert!(shared().count() > 45);
    }
}
