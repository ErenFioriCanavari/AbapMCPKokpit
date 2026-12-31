//! Ajan kiti: ortak kurallar, ajanlar ve skill'ler. Kaynağı exe'nin içindedir (`sablon\kit`).
//!
//! Ana klasöre bir kez kurulur (`.ai-rules`, `.claude\agents`, `.claude\skills`), müşteri klasörleri oraya klasör
//! bağlantısıyla bakar; böylece bir düzeltme bütün müşterilere geçer. Müşteriye özel olanlar `.ai-rules\local`,
//! `AGENTS.md` ve `CLAUDE.md` dosyalarındadır: eksikleri tamamlanır, yazılmış olan değişmez.
//! İki sürümü vardır: sap-adt müşterileri `.ai-rules`, vsp müşterileri `.ai-rules-vsp` kullanır. vsp sunucularının
//! adı müşteriden müşteriye değiştiği için ajanları bağlantıyla değil, kopyalanarak kurulur.

use crate::musteri::{is_rfc, Customer, Problem, System, RFC};
use crate::{adt, bilgi, detay, dosya, guncelle, md, tasi, uygulama};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::SystemTime;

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
/// vsp sürümünün ana klasördeki yerleri ve müşteri bağlantıları. Ajanlar `.claude\agents` içine kopyalanır.
const VSP_PLACES: [(&str, &str); 2] = [("vsp/ai-rules/", ".ai-rules-vsp"), ("vsp/skills/", ".claude\\skills-vsp")];
const VSP_LINKS: [(&str, &str); 2] = [(".ai-rules\\shared", ".ai-rules-vsp"), (".claude\\skills", ".claude\\skills-vsp")];
const AGENTS: &str = ".claude\\agents";
/// Yalnızca `--mode focused` ile ayrı ayrı açılan vsp araçları: okuyanlar, her çağrıda izin isteyenler, yasaklar.
const VSP_READ: &[&str] = &["GetConnectionInfo", "GetSystemInfo", "SearchObject", "GetSource", "GrepObjects", "GrepPackages", "FindReferences",
    "GetRevisions", "GetRevisionSource", "CompareVersions", "SyntaxCheck", "ListTransports", "GetTransport", "GetTextElements", "GetMessages",
    "RunATCCheck", "RunUnitTests", "GetCallGraph", "GetClassInfo", "GetCDSDependencies", "GetTable", "GetTableContents", "GetPackage",
    "GetObjectStructure", "ListDumps", "GetDump", "PrettyPrint"];
const VSP_WRITE: &[&str] = &["EditSource", "WriteSource", "Activate", "ActivatePackage", "SetTextElements", "ImportFromFile", "CloneObject",
    "CreateTable", "CreatePackage"];
const VSP_ASK: &[&str] = &["RunQuery", "RunReport", "RunReportAsync", "SetBreakpoint", "DeleteBreakpoint", "DebuggerListen", "DebuggerAttach",
    "DebuggerGetStack", "DebuggerGetVariables", "DebuggerStep", "DebuggerDetach"];
const VSP_DENY: &[&str] = &["SAP", "CallRFC", "DeployZip", "InstallZADTVSP", "MoveObject"];
/// ADT'siz (SOAP-RFC) müşteride kitten yalnızca ortak kurallar ve bu ajan kurulur.
const RFC_AGENT: &str = "vsp/agents/sap-reviewer.md";
const RFC_TOOLS: [&str; 6] = ["read_source", "read_function", "read_class", "find_objects", "table_structure", "read_table"];
const NO_APP: &str = "henüz uygulama yok";
const DEPLOY: &str = "UI5 deploy aracı";

fn text(name: &str) -> String {
    FILES.iter().find(|f| f.0 == name).map(|f| f.1.replace("\r\n", "\n")).unwrap_or_default()
}

/// Ana klasöre kurulan dosyalar: (ana klasöre göre yol, metin).
fn shared(places: &'static [(&str, &str)]) -> impl Iterator<Item = (String, String)> {
    FILES.iter().filter_map(move |(f, t)| {
        let (from, to) = places.iter().find(|p| f.starts_with(p.0))?;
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

fn vsp_manifest(kokpit: &Path) -> PathBuf {
    kokpit.join("kit-vsp.json")
}

/// Müşteriye kopyalanan vsp ajanlarının özetleri.
pub fn agent_manifest(kokpit: &Path, id: &str) -> PathBuf {
    kokpit.join("kit-vsp").join(format!("{id}.json"))
}

fn load_from(p: &Path) -> Installed {
    dosya::read_text(p).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn load(kokpit: &Path) -> Installed {
    load_from(&manifest(kokpit))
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
    put_files(root, &manifest(kokpit), shared(&PLACES).collect())?;
    templates(root, ".ai-rules")
}

fn install_vsp(root: &Path, kokpit: &Path) -> Result<(), String> {
    for (_, to) in VSP_PLACES {
        if fs::symlink_metadata(root.join(to)).is_ok_and(|m| !m.is_dir()) {
            return Err(format!("{} bir bağlantı veya dosya; ortak kurallar oraya kurulmaz.", root.join(to).display()));
        }
    }
    put_files(root, &vsp_manifest(kokpit), shared(&VSP_PLACES).collect())?;
    templates(root, ".ai-rules-vsp")
}

fn templates(root: &Path, rules: &str) -> Result<(), String> {
    for f in ["_TEMPLATE.md", "CHANGELOG.md"] {
        let p = root.join(rules).join(f);
        if !p.exists() {
            write(&p, &text(&format!("ortak/{f}")))?;
        }
    }
    Ok(())
}

/// `files`: (`root`'a göre yol, metin). Kurulanların özeti `manifest` dosyasında tutulur.
fn put_files(root: &Path, manifest: &Path, files: Vec<(String, String)>) -> Result<(), String> {
    let old = load_from(manifest);
    let mut new = old.clone();
    let current: Vec<String> = files.iter().map(|x| x.0.clone()).collect();
    for (rel, want) in files {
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
    if new != old {
        write(manifest, &(serde_json::to_string_pretty(&new).map_err(|e| e.to_string())? + "\n"))?;
    }
    Ok(())
}

/// Klasör yok, açılamıyor veya boş.
fn empty(p: &Path) -> bool {
    fs::read_dir(p).map_or(true, |mut d| d.next().is_none())
}

/// Bağlantı kurulu ama içi okunamıyor.
fn unreadable() -> &'static str {
    if guncelle::links_blocked() {
        "Bağlantılar kurulu, ama Windows bu açılışta Kokpit'in onları okumasını engelliyor. Kokpit'i kapatıp Başlat menüsünden yeniden açın."
    } else {
        "Bağlantılar kuruldu, ama ortak kurallar okunamıyor (AgentRules\\common.md yok)."
    }
}

/// Kitin müşteri klasöründeki klasörleri.
pub fn folders(c: &Customer) -> Vec<&'static str> {
    let links: &[(&'static str, &str)] = if is_vsp(c) { &VSP_LINKS } else if is_rfc(c) { &VSP_LINKS[..1] } else if c.systems.is_empty() { &[] } else { &LINKS };
    let mut l: Vec<_> = links.iter().map(|x| x.0).collect();
    if is_vsp(c) || is_rfc(c) {
        l.push(AGENTS);
    }
    l
}

/// Kitin müşterideki klasörü (`name`: `folders` öğesi) kurulu ve okunabilir mi? Değilse nedeni ve yeniden kurmanın düzeltip düzeltemeyeceği.
pub fn folder_state(root: &Path, c: &Customer, name: &str) -> Result<(), (String, bool)> {
    let p = root.join(&c.id).join(name);
    let copied = (is_vsp(c) || is_rfc(c)) && name == AGENTS;
    let Ok(m) = fs::symlink_metadata(&p) else { return Err((format!("{name} klasörü kurulmamış."), true)) };
    if m.is_dir() {
        return match (empty(&p), copied && agent_manifest(&root.join("_kokpit"), &c.id).is_file()) {
            (true, _) => Err((format!("{name} klasörü boş."), true)),
            (_, true) => Ok(()),
            _ => Err((format!("{name} müşterinin kendi klasörü; ortak olanlar kullanılmıyor. Ortak olanı isterseniz bu klasörü yeniden adlandırıp yeniden kurun."), false)),
        };
    }
    let links: &[(&str, &str)] = if is_vsp(c) || is_rfc(c) { &VSP_LINKS } else { &LINKS };
    let target = links.iter().find(|x| x.0 == name).and_then(|x| fs::canonicalize(root.join(x.1)).ok());
    match fs::canonicalize(&p).ok() {
        None => Err((format!("{name} bağlantısı kopuk."), true)),
        now if target.is_some() && now == target => if empty(&p) { Err((format!("{name} klasörü boş."), true)) } else { Ok(()) },
        _ if empty(&p) => Err((format!("{name} boş bir klasöre bağlı."), true)),
        _ => Err((format!("{name} başka bir klasöre bağlı; ortak olanlar kullanılmıyor."), false)),
    }
}

/// Ana klasördeki ortak dosyanın kitteki metni (`rel`: ana klasöre göre yol); kitte yoksa None.
pub fn shared_text(rel: &str) -> Option<String> {
    shared(&PLACES).chain(shared(&VSP_PLACES)).find(|f| f.0 == rel).map(|f| f.1)
}

/// Kokpit'in kendi skill'leri; toplu kapatmada açık kalırlar.
pub fn skill_names() -> impl Iterator<Item = &'static str> {
    FILES.iter().filter_map(|f| f.0.strip_prefix("skills/")?.split('/').next())
}

/// Ortak kural klasörlerinden birinin içindeki metin dosyası mı?
pub fn is_shared(rel: &str) -> bool {
    let inside = PLACES.iter().chain(&VSP_PLACES).any(|(_, to)| rel.strip_prefix(to).is_some_and(|r| r.starts_with('\\')));
    inside && !rel.contains([':', '/']) && Path::new(rel).components().all(|c| matches!(c, std::path::Component::Normal(_))) && tasi::is_text(&rel.to_lowercase())
}

/// Kitten farklı (elle değiştirilmiş veya eklenmiş) ortak dosyalar.
pub fn own_shared(root: &Path) -> Vec<(String, String)> {
    let kit: BTreeMap<String, String> = shared(&PLACES).chain(shared(&VSP_PLACES)).collect();
    let mut files = vec![];
    for (_, to) in PLACES.iter().chain(&VSP_PLACES) {
        tasi::text_files(&root.join(to), true, &mut files);
    }
    let rel = |p: PathBuf| Some((p.strip_prefix(root).ok()?.to_string_lossy().to_string(), dosya::read_text(&p)?));
    let ours = |r: &str| ["_TEMPLATE.md", "CHANGELOG.md"].iter().any(|f| r.ends_with(&format!("\\{f}")));
    files.into_iter().filter_map(rel).filter(|(r, t)| is_shared(r) && !ours(r) && kit.get(r) != Some(t)).collect()
}

/// Kiti yeniden kurar. `kural::sync`'in aksine, kurulamayan parçanın nedenini döndürür.
pub fn repair(root: &Path, kokpit: &Path, c: &Customer) -> Result<(), String> {
    if is_vsp(c) {
        return vsp_customer(root, kokpit, c);
    }
    if is_rfc(c) {
        return rfc_customer(root, kokpit, c);
    }
    if c.systems.is_empty() {
        return Ok(()); // Public Cloud ve VS Code eklentisi: kit yok
    }
    install(root, kokpit)?;
    let warn = customer(root, kokpit, c)?;
    if warn.is_empty() { Ok(()) } else { Err(warn.join(" ")) }
}

/// Elle değiştirilmiş ortak dosyaların yerine yeni sürümlerini koyar; eskiler `yedek\_ortak` altına alınır.
pub fn accept_new(root: &Path, kokpit: &Path) -> Result<usize, String> {
    let mut n = 0;
    for rel in load(kokpit).bekleyen {
        let (p, side) = (root.join(&rel), root.join(format!("{rel}.yeni")));
        if !side.is_file() {
            continue;
        }
        if p.is_file() {
            dosya::backup(kokpit, "_ortak", &p)?;
        }
        fs::rename(&side, &p).map_err(|e| err(&p, e))?;
        n += 1;
    }
    install(root, kokpit)?;
    Ok(n)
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
            // Boş bir klasörü gösteren bağlantı işe yaramaz; yenisiyle değiştirilir.
            if same || !empty(link) {
                return if same { Ok(()) } else { Err(format!("{} başka bir klasöre bağlı ({}); değiştirilmedi.", link.display(), now.display().to_string().trim_start_matches(r"\\?\"))) };
            }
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
pub fn problems(root: &Path, c: &Customer, out: &mut Vec<Problem>) {
    let dir = &root.join(&c.id);
    if is_vsp(c) {
        if let Err(e) = blocked(root, &root.join("_kokpit"), c, &VSP_LINKS).and_then(|_| focused_mcp(dir, c).map(drop)) {
            let old = e.contains("ajan kiti kurulur");
            out.push(Problem { duzelt: old.then_some("vsp"), ..format!("Ajan kiti kurulmadı: {e}").into() });
        }
        return;
    }
    if is_rfc(c) {
        if let Err(e) = blocked(root, &root.join("_kokpit"), c, &VSP_LINKS[..1]) {
            out.push(format!("Ajan kiti kurulmadı: {e}").into());
        }
        return;
    }
    if c.systems.iter().all(|s| s.launcher != adt::LAUNCHER) {
        return;
    }
    if root.join(FOREIGN).is_file() {
        out.push(FOREIGN_TEXT.into());
        return;
    }
    let installed = manifest(&root.join("_kokpit")).is_file();
    let broken: Vec<&str> = LINKS.iter().filter(|(l, to)| installed && root.join(to).is_dir() && empty(&dir.join(l))).map(|x| x.0).collect();
    if !broken.is_empty() {
        out.push(Problem::fix(format!("{} ortak klasöre bağlı değil; yapay zekâ oradaki kuralları okuyamaz.", broken.join(", ")), "kurallar"));
    }
    let n = load(&root.join("_kokpit")).bekleyen.iter().filter(|r| root.join(format!("{r}.yeni")).is_file()).count();
    if n > 0 {
        out.push(Problem::fix(format!("Ortak kuralların {n} dosyası elle değiştirilmiş; yeni sürümleri yanlarında .yeni uzantısıyla duruyor. Birleştirip .yeni dosyasını silin."), "ortak"));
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

/// Tabloların anlattığı sistem; kit kullanmayan müşteride yok.
pub fn main_of(c: &Customer) -> Option<&System> {
    main_system(c).or_else(|| vsp_main(c).filter(|_| is_vsp(c)))
}

pub fn system_type(i: &bilgi::Info) -> String {
    if i.urun.starts_with("S/4HANA") { format!("S/4HANA on-premise ({})", i.urun.trim_start_matches("S/4HANA").trim()) } else { i.urun.clone() }
}

/// Sistemden okunan profil: (etiket, değer). Bilinmeyen boş kalır.
fn profile(dir: &Path, main: &System, apps: &[uygulama::App]) -> Vec<(&'static str, String)> {
    let i = main.bilgi.clone().unwrap_or_default();
    let kind = system_type(&i);
    let deploy = if apps.is_empty() { NO_APP.into() } else { detay::deploy_tool(dir, apps) };
    vec![("Sistem tipi", kind), ("ABAP release (SAP_BASIS)", i.release), ("SAPUI5 sürümü (sistem)", i.ui5), (DEPLOY, deploy)]
}

pub fn host(url: &str) -> String {
    let h = url.split_once("://").map_or(url, |x| x.1);
    h.split([':', '/']).next().unwrap_or("").to_string()
}

/// `prefix`: sap-adt için boş, vsp için `vsp/`.
fn agents_template(prefix: &str, id: &str, dir: &Path, c: &Customer, main: &System, sid: &str, apps: &[uygulama::App]) -> String {
    let vsp = !prefix.is_empty();
    let find = |f: &dyn Fn(&&System) -> bool| c.systems.iter().find(|s| s.name != main.name && f(s)).map(|s| host(&s.url)).unwrap_or_default();
    let mut packages = main.packages.clone();
    packages.extend(apps.iter().map(|a| a.paket.clone()).filter(|p| !p.is_empty()));
    packages.sort();
    packages.dedup();
    if main.packages == [crate::musteri::ALL_PACKAGES] {
        packages = vec!["tümü (paket kısıtı yok)".into()];
    }
    let p = profile(dir, main, apps);
    let mut t = text(&format!("{prefix}musteri/AGENTS.md"));
    for (k, v) in [
        ("MUSTERI", id.to_string()), ("BAGLANTI", main.name.clone()), ("BAGLANTI_ID", if vsp { main.name.clone() } else { main.name.to_lowercase() }), ("SID", or(sid, "<SID>")),
        ("ABAP_URL", main.url.clone()), ("CLIENT", main.client.clone()), ("DIL", adt::language_of(main).into()), ("MCP_SUNUCU", if vsp { main.name.clone() } else { adt::SERVER.into() }),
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

fn agents(prefix: &str, t: &str, id: &str, dir: &Path, c: &Customer, main: &System, apps: &[uygulama::App]) -> String {
    let sid = Some(bilgi::cell(&bilgi::without_block(t), "SID")).filter(|s| !s.is_empty())
        .or(main.bilgi.as_ref().map(|i| i.sid.clone())).unwrap_or_default();
    let template = agents_template(prefix, id, dir, c, main, &sid, apps);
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
    if own { md::put_auto(&t, "PLATFORM", "Müşteri profili", &text(&format!("{prefix}musteri/platform-gui.md"))) } else { t }
}

fn claude(prefix: &str, t: &str) -> String {
    let template = text(&format!("{prefix}musteri/CLAUDE.md"));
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
    let was_vsp = agent_manifest(kokpit, id).is_file();
    if was_vsp {
        leave_vsp(root, kokpit, &dir, id)?;
    }
    let warn: Vec<String> = LINKS.iter().filter_map(|(l, to)| link(&dir.join(l), &root.join(to)).err()).collect();
    if !dir.join(".ai-rules\\shared\\AgentRules\\common.md").is_file() {
        return Err(if warn.is_empty() { unreadable().into() } else { warn.join(" ") });
    }
    base_folders(&dir)?;
    let apps = uygulama::list(&dir);
    // vsp'den geçişte, değiştirilmemiş vsp bölümlerinin yerini sap-adt'ninkiler alır.
    let fresh = |t: &str, f: &str| if was_vsp { drop_same(t, &text(&format!("vsp/musteri/{f}"))) } else { t.to_string() };
    edit(kokpit, id, &dir.join("AGENTS.md"), |t| {
        let mut t = fresh(t, "AGENTS.md");
        if was_vsp {
            // Geçiş tabloyu yerinde güncellediği için bölümü şablonla aynı değildir: cümlesi ve bağlantı kimliği kalırdı.
            let note = |f: &str| text(f).lines().find(|l| l.starts_with("Ajanlar ")).map(String::from);
            if let (Some(old), Some(new)) = (note("vsp/musteri/AGENTS.md"), note("musteri/AGENTS.md")) {
                t = t.replace(&old, &new);
            }
            t = adt::set_cell(&t, "MCP bağlantı kimliği", &main.name.to_lowercase()).unwrap_or(t);
        }
        agents("", &t, id, &dir, c, main, &apps)
    })?;
    edit(kokpit, id, &dir.join("CLAUDE.md"), |t| claude("", &fresh(t, "CLAUDE.md")))?;
    settings(&dir)?;
    uygulama::write_table(&dir)?;
    Ok(warn)
}

/// Müşteri klasörünün kite özel olmayan kısmı.
fn base_folders(dir: &Path) -> Result<(), String> {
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
    Ok(())
}

/// Bölüm bölüm karşılaştırır; `template` ile aynı kalan (elle değiştirilmemiş) bölümleri çıkarır.
fn drop_same(t: &str, template: &str) -> String {
    let mut out = t.replace("\r\n", "\n");
    let template = template.replace("\r\n", "\n");
    let words = |x: &str| x.split_whitespace().map(String::from).collect::<Vec<_>>();
    for title in template.lines().filter_map(|l| l.strip_prefix("## ")) {
        if let (Some((a, b)), Some((x, y))) = (md::section(&out, title.trim()), md::section(&template, title.trim())) {
            if words(&out[a..b]) == words(&template[x..y]) {
                out.replace_range(a..b, "");
            }
        }
    }
    out
}

/// Kokpit'in vsp ile bağlanan müşterisi mi (Public Cloud ve yalnızca VS Code eklentisi değil).
pub fn is_vsp(c: &Customer) -> bool {
    c.cloud.is_none() && !c.systems.is_empty() && c.systems.iter().all(|s| ![adt::LAUNCHER, RFC].contains(&s.launcher.as_str()))
}

fn vsp_main(c: &Customer) -> Option<&System> {
    let l = || c.systems.iter();
    l().find(|s| !s.live && s.read_only_source != "flag").or_else(|| l().find(|s| !s.live)).or_else(|| l().next())
}

/// Bağlantı kurulabilir mi: yok, boş klasör, hedefi gösteriyor veya `ours` içindeki bir Kokpit hedefini gösteriyor.
fn free(link: &Path, to: &Path, ours: &[PathBuf]) -> bool {
    let Ok(m) = fs::symlink_metadata(link) else { return true };
    if m.is_dir() {
        return fs::read_dir(link).is_ok_and(|mut d| d.next().is_none());
    }
    fs::canonicalize(link).is_ok_and(|now| std::iter::once(to.to_path_buf()).chain(ours.iter().cloned()).any(|t| fs::canonicalize(t).is_ok_and(|t| t == now)))
}

/// Kokpit'in sap-adt kurulumunun ana klasördeki hedefi; kullanıcının elle kurduğu klasörler sayılmaz.
fn adt_targets(root: &Path, kokpit: &Path) -> Vec<PathBuf> {
    let installed = load(kokpit).dosyalar;
    PLACES.iter().filter(|p| installed.keys().any(|k| k.starts_with(&format!("{}\\", p.1)))).map(|p| root.join(p.1)).collect()
}

/// `links` bağlantılarının ve kopyalanan ajanların kurulmasına engel olan şey. Hiçbir şeyi değiştirmez.
fn blocked(root: &Path, kokpit: &Path, c: &Customer, links: &[(&str, &str)]) -> Result<(), String> {
    let dir = root.join(&c.id);
    let ours = adt_targets(root, kokpit);
    for (l, to) in links {
        if !free(&dir.join(l), &root.join(to), &ours) {
            return Err(format!("{l} klasörü dolu veya başka yere bağlı."));
        }
    }
    let agents = dir.join(AGENTS);
    if !agent_manifest(kokpit, &c.id).is_file() && !free(&agents, &root.join(AGENTS), &ours) {
        return Err(format!("{AGENTS} klasöründe başka ajanlar var."));
    }
    Ok(())
}

/// Bu vsp `--mode focused` bayrağını tanıyor mu; hiç çalışmayan dosya "eski" sayılmaz. Müşteri listesi sık okunduğu için cevap dosya değişene dek saklanır.
fn knows_focused(exe: &Path) -> bool {
    static SEEN: Mutex<BTreeMap<(PathBuf, u64, Option<SystemTime>), bool>> = Mutex::new(BTreeMap::new());
    let Ok(m) = fs::metadata(exe) else { return false };
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()).entry((exe.to_path_buf(), m.len(), m.modified().ok())).or_insert_with(|| {
        let help = Command::new(exe).arg("--help").creation_flags(0x0800_0000).output();
        help.map_or(true, |o| String::from_utf8_lossy(&o.stdout).contains("focused"))
    })
}

/// `--mode focused` eklenmiş `.mcp.json`; değişecek bir şey yoksa `None`. Hiçbir şeyi değiştirmez.
fn focused_mcp(dir: &Path, c: &Customer) -> Result<Option<Value>, String> {
    let mut v: Value = dosya::read_text(&dir.join(".mcp.json")).and_then(|t| serde_json::from_str(&t).ok()).ok_or(".mcp.json okunamadı veya yorum içeriyor.")?;
    let mut changed = false;
    for s in &c.systems {
        let command = v["mcpServers"][&s.name]["command"].as_str().unwrap_or_default().to_string();
        let Some(args) = v["mcpServers"][&s.name]["args"].as_array_mut() else { continue };
        if args.iter().any(|a| a == "--mode") {
            continue;
        }
        // Eski vsp bu bayrağı tanımaz ve hiç açılmaz.
        let exe = args.iter().filter_map(Value::as_str).chain([command.as_str()]).find(|a| a.to_lowercase().ends_with("vsp.exe")).map(|e| dir.join(e));
        if let Some(e) = exe.filter(|e| e.is_file() && !knows_focused(e)) {
            return Err(format!("{} eski bir sürüm; güncellenince ajan kiti kurulur.", e.display()));
        }
        args.extend([json!("--mode"), json!("focused")]);
        changed = true;
    }
    Ok(changed.then_some(v))
}

/// `.mcp.json` içindeki vsp sunucularına `--mode focused` ekler.
fn focused(kokpit: &Path, id: &str, dir: &Path, c: &Customer) -> Result<(), String> {
    if let Some(v) = focused_mcp(dir, c)? {
        let p = dir.join(".mcp.json");
        dosya::backup(kokpit, id, &p)?;
        write(&p, &(serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n"))?;
    }
    Ok(())
}

/// Ajan dosyasındaki `vsp:<Araç>` adlarını müşterinin sunucularına açar. Yazma araçları yalnızca yazılabilen sunucuda.
fn expand_tools(t: &str, c: &Customer) -> String {
    let line = |l: &str| {
        let tools: Vec<String> = l["tools: ".len()..].split(", ").flat_map(|x| match x.strip_prefix("vsp:") {
            None => vec![x.to_string()],
            Some(n) => c.systems.iter().filter(|s| !VSP_WRITE.contains(&n) || (!s.live && s.read_only_source != "flag"))
                .map(|s| format!("mcp__{}__{n}", s.name)).collect(),
        }).collect();
        format!("tools: {}", tools.join(", "))
    };
    t.split('\n').map(|l| if l.starts_with("tools: ") { line(l) } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

/// `.claude\settings.json`: her sunucunun izinleri bir kez eklenir; var olan izin değişmez.
fn vsp_settings(dir: &Path, c: &Customer) -> Result<(), String> {
    let p = dir.join(".claude").join("settings.json");
    let want: Value = serde_json::from_str(&text("vsp/musteri/settings.json")).map_err(|e| e.to_string())?;
    let mut v = if p.exists() {
        dosya::read_text(&p).and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_object)
            .ok_or(".claude\\settings.json geçerli JSON değil; önce o düzeltilmeli.")?
    } else {
        json!({})
    };
    let before = v.clone();
    let lists = ["allow", "ask", "deny"];
    let known: Vec<String> = lists.iter().flat_map(|k| v["permissions"][k].as_array().cloned().unwrap_or_default())
        .filter_map(|x| x.as_str().map(String::from)).collect();
    let new: Vec<&System> = c.systems.iter().filter(|s| !known.iter().any(|k| k.starts_with(&format!("mcp__{}__", s.name)))).collect();
    if new.is_empty() {
        return Ok(());
    }
    let mut add: [Vec<Value>; 3] = lists.map(|k| want["permissions"][k].as_array().cloned().unwrap_or_default());
    for s in &new {
        let names = |l: &[&str]| l.iter().map(|t| json!(format!("mcp__{}__{t}", s.name))).collect::<Vec<_>>();
        // Canlı sistemden okuma da sorulur; yazılamayan sistemde yazma aracı yasaktır.
        add[usize::from(s.live)].extend(names(VSP_READ));
        add[if s.live || s.read_only_source == "flag" { 2 } else { 1 }].extend(names(VSP_WRITE));
        add[1].extend(names(VSP_ASK));
        add[2].extend(names(VSP_DENY));
    }
    for k in ["agent", "env"] {
        if v[k].is_null() && !want[k].is_null() {
            v[k] = want[k].clone();
        }
    }
    if !v["permissions"].is_object() {
        v["permissions"] = json!({});
    }
    for (k, add) in lists.iter().zip(add) {
        let mut l = v["permissions"][k].as_array().cloned().unwrap_or_default();
        for x in add {
            if !l.contains(&x) {
                l.push(x);
            }
        }
        v["permissions"][k] = Value::Array(l);
    }
    if v == before {
        return Ok(());
    }
    write(&p, &(serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n"))
}

/// vsp müşterisinin ajan dosyaları: (müşteri klasörüne göre yol, metin).
fn vsp_agents(c: &Customer) -> Vec<(String, String)> {
    FILES.iter().filter_map(|f| f.0.strip_prefix("vsp/agents/").map(|n| (format!("{AGENTS}\\{n}"), expand_tools(&f.1.replace("\r\n", "\n"), c)))).collect()
}

/// ADT'siz müşterinin reviewer'ı: kitteki metin, `vsp:` araçlarının yerinde SOAP-RFC okuma araçlarıyla.
fn rfc_agents(c: &Customer) -> Vec<(String, String)> {
    let names = || c.systems.iter().flat_map(|s| RFC_TOOLS.iter().map(move |t| format!("mcp__{}__{t}", s.name)));
    let line = |l: &str| {
        let mut tools: Vec<String> = vec![];
        for x in l["tools: ".len()..].split(", ") {
            if !x.starts_with("vsp:") {
                tools.push(x.into());
            } else if !tools.iter().any(|t| t.starts_with("mcp__")) {
                tools.extend(names());
            }
        }
        format!("tools: {}", tools.join(", "))
    };
    let t = text(RFC_AGENT).split('\n').map(|l| if l.starts_with("tools: ") { line(l) } else { l.to_string() }).collect::<Vec<_>>().join("\n");
    vec![(format!("{AGENTS}\\{}", RFC_AGENT.rsplit('/').next().unwrap_or_default()), t)]
}

/// ADT'siz müşteriye ortak kuralları ve reviewer'ı kurar. Bir engel varsa hiçbir şey değişmeden hata döner.
pub fn rfc_customer(root: &Path, kokpit: &Path, c: &Customer) -> Result<(), String> {
    let dir = root.join(&c.id);
    blocked(root, kokpit, c, &VSP_LINKS[..1])?;
    install_vsp(root, kokpit)?;
    link(&dir.join(VSP_LINKS[0].0), &root.join(VSP_LINKS[0].1))?;
    put_files(&dir, &agent_manifest(kokpit, &c.id), rfc_agents(c))
}

/// Müşteriye kopyalanıp elle değiştirilmiş ajanlar: (yol, kitteki metin). sap-adt ajanları ortak klasördedir.
pub fn changed_agents(root: &Path, kokpit: &Path, c: &Customer) -> Vec<(String, String)> {
    if !(is_vsp(c) || is_rfc(c)) || !agent_manifest(kokpit, &c.id).is_file() {
        return vec![];
    }
    let dir = root.join(&c.id);
    let agents = if is_rfc(c) { rfc_agents(c) } else { vsp_agents(c) };
    agents.into_iter().filter(|(rel, want)| dosya::read_text(&dir.join(rel)).is_some_and(|t| t != *want)).collect()
}

/// vsp müşterisine kiti kurar. Bir engel varsa hiçbir şey değişmeden hata döner.
pub fn vsp_customer(root: &Path, kokpit: &Path, c: &Customer) -> Result<(), String> {
    let (id, dir) = (c.id.as_str(), root.join(&c.id));
    let main = vsp_main(c).ok_or("vsp sistemi yok.")?;
    blocked(root, kokpit, c, &VSP_LINKS)?;
    install_vsp(root, kokpit)?;
    focused(kokpit, id, &dir, c)?;
    // sap-adt'den geri dönüş (yedekten): Kokpit'in eski bağlantıları kaldırılır.
    for (l, _) in LINKS {
        let p = dir.join(l);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) && adt_targets(root, kokpit).iter().any(|t| fs::canonicalize(t).ok() == fs::canonicalize(&p).ok()) {
            fs::remove_dir(&p).map_err(|e| format!("{} bağlantısı kaldırılamadı: {e}", p.display()))?;
        }
    }
    for (l, to) in VSP_LINKS {
        link(&dir.join(l), &root.join(to))?;
    }
    base_folders(&dir)?;
    put_files(&dir, &agent_manifest(kokpit, id), vsp_agents(c))?;
    let apps = uygulama::list(&dir);
    edit(kokpit, id, &dir.join("AGENTS.md"), |t| agents("vsp/", t, id, &dir, c, main, &apps))?;
    edit(kokpit, id, &dir.join("CLAUDE.md"), |t| claude("vsp/", t))?;
    vsp_settings(&dir, c)?;
    uygulama::write_table(&dir)
}

/// sap-adt'ye geçerken vsp kitinin müşterideki parçaları kaldırılır; elle değiştirilen ajan kalır.
fn leave_vsp(root: &Path, kokpit: &Path, dir: &Path, id: &str) -> Result<(), String> {
    for (l, to) in VSP_LINKS {
        let p = dir.join(l);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) && fs::canonicalize(&p).ok() == fs::canonicalize(root.join(to)).ok() {
            fs::remove_dir(&p).map_err(|e| format!("{} bağlantısı kaldırılamadı: {e}", p.display()))?;
        }
    }
    let m = agent_manifest(kokpit, id);
    put_files(dir, &m, vec![])?;
    let _ = fs::remove_dir(dir.join(AGENTS)); // yalnızca boşsa silinir
    fs::remove_file(&m).map_err(|e| format!("{} silinemedi: {e}", m.display()))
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
        fs::remove_file(a.join("tools/vsp/vsp.exe")).unwrap(); // sahte dosya "eski sürüm" sayılırdı
        kural::sync(&d.0, &k, "Yeni").unwrap();
        assert!(oku(a.join(".claude/agents/sap-developer.md")).contains("mcp__SAP-Dev__EditSource") && !d.0.join(".ai-rules").exists());

        adt::migrate_with(&d.0, &k, "Yeni", &adt::Migration { sid: "ABC".into() }, |_| Ok(Some(adt::tests::sert()))).unwrap();
        kural::sync(&d.0, &k, "Yeni").unwrap();
        let ag = oku(a.join("AGENTS.md"));
        assert!(ag.starts_with("# Yeni — AI") && ag.contains("| SID | ABC |") && ag.matches("## Sistem ve bağlantı").count() == 1, "{ag}");
        assert!(ag.contains("| UI5 deploy aracı | henüz uygulama yok |") && !a.join(".ai-rules/kokpit").exists());
        assert!(a.join(".ai-rules/local/Overrides/kokpit.md").is_file() && !oku(a.join("CLAUDE.md")).contains("## Yazma onayı"));
        // vsp kitinden kalan bir şey yok: ajanlar ve ortak kurallar sap-adt'ninkiler.
        let cl = oku(a.join("CLAUDE.md"));
        assert!(oku(a.join(".claude/agents/sap-developer.md")).contains("mcp__sap-adt__") && oku(a.join(".ai-rules/shared/AgentRules/common.md")).contains("sap-adt"));
        assert!(cl.contains("`sap-adt`") && !cl.contains("Sunucu: vsp") && !ag.contains("bu klasörün MCP sunucularını") && ag.contains("| MCP bağlantı kimliği | sap-dev |"), "{cl}\n{ag}");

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

    /// vsp ile bağlı müşteri: yazılabilir geliştirme, kilitli salt okunur test sistemi.
    fn kur_vsp(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{
            "SAP-Dev":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:Ornek:SAP-Dev","yok/vsp.exe","--url","https://dev.ornek.local","--client","100","--allowed-packages","ZPP"]},
            "SAP-Test":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:Ornek:SAP-Test","yok/vsp.exe","--url","https://qas.ornek.local","--client","200","--read-only"]}}}"#).unwrap();
        (d, k, a)
    }

    #[test]
    fn vsp_musterisine_ajanlar_kurulur() {
        let (d, k, a) = kur_vsp("kit-vsp");
        kural::sync(&d.0, &k, "Ornek").unwrap();

        let ajan = |n: &str| oku(a.join(".claude/agents").join(format!("{n}.md")));
        let dev = ajan("sap-developer");
        assert!(dev.contains("mcp__SAP-Dev__EditSource") && dev.contains("mcp__SAP-Test__GetSource") && !dev.contains("mcp__SAP-Test__EditSource") && !dev.contains("vsp:"), "{dev}");
        for n in ["sap-explorer", "sap-reviewer", "sap-documenter"] {
            let t = ajan(n);
            assert!(t.contains("mcp__SAP-Dev__GetSource") && !t.contains("__EditSource") && !t.contains("__WriteSource") && !t.contains("__Activate"), "{t}");
        }
        assert!(a.join(".ai-rules/shared/AgentRules/common.md").is_file() && a.join(".claude/skills/deploy/SKILL.md").is_file());
        assert!(d.0.join(".ai-rules-vsp").is_dir() && !d.0.join(".ai-rules").exists() && !d.0.join(".claude/agents").exists());

        let mcp: Value = serde_json::from_str(&oku(a.join(".mcp.json"))).unwrap();
        for s in ["SAP-Dev", "SAP-Test"] {
            let l = mcp["mcpServers"][s]["args"].as_array().unwrap();
            assert_eq!((l.iter().filter(|x| *x == "--mode").count(), l.last().unwrap()), (1, &json!("focused")), "{s}");
        }
        let s: Value = serde_json::from_str(&oku(a.join(".claude/settings.json"))).unwrap();
        let var = |k: &str, x: &str| s["permissions"][k].as_array().unwrap().contains(&json!(x));
        assert!(s["agent"] == "sap-developer" && var("allow", "mcp__SAP-Dev__GetSource") && var("ask", "mcp__SAP-Dev__EditSource") && var("ask", "mcp__SAP-Dev__Activate"));
        assert!(var("deny", "mcp__SAP-Dev__SAP") && var("deny", "mcp__SAP-Test__EditSource") && !var("allow", "mcp__SAP-Dev__EditSource"));
        for f in ["AGENTS.md", "CLAUDE.md"] {
            let t = oku(a.join(f));
            assert!(!t.contains("sap-adt") && !t.contains("set_work_plan") && !t.contains("{{"), "{f}\n{t}");
        }
        assert!(oku(a.join("AGENTS.md")).contains("| MCP sunucusu | `SAP-Dev` → .mcp.json |"));
        assert!(musteri::find(&d.0, "Ornek").unwrap().problems.iter().all(|p| !p.contains("kural") && !p.contains("Ajan")));

        // İkinci kez hiçbir dosya değişmez; elle değiştirilen ajan ezilmez.
        let once = hepsi(&a);
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert!(hepsi(&a) == once);
        fs::write(a.join(".claude/agents/sap-reviewer.md"), "benim").unwrap();
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert_eq!(ajan("sap-reviewer"), "benim");

        // Müşteri silinince ortak klasör kalır.
        unlink(&a).unwrap();
        assert!(d.0.join(".ai-rules-vsp/AgentRules/common.md").is_file());
    }

    /// ADT'siz (SOAP-RFC) iki sistemi olan müşteri.
    fn kur_rfc(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Eski"));
        fs::create_dir_all(&a).unwrap();
        let s = |ad: &str, url: &str| json!({ "command": "vsp-baslat.exe", "args": [format!("SAP-Kokpit:_YokRfc:{ad}"), "--sap-rfc", "--url", url, "--client", "100", "--insecure", "--read-only", "--language", "TR"] });
        fs::write(a.join(".mcp.json"), json!({ "mcpServers": { "SAP-Dev": s("SAP-Dev", "http://dev.ornek.local:8000"), "SAP-Test": s("SAP-Test", "http://qas.ornek.local:8000") } }).to_string()).unwrap();
        fs::write(a.join("Eski.code-workspace"), "{}").unwrap();
        (d, k, a)
    }

    #[test]
    fn rfc_kurulumu() {
        let (d, k, a) = kur_rfc("kit-rfc");
        let mcp = oku(a.join(".mcp.json"));
        let l = kural::sync(&d.0, &k, "Eski").unwrap();
        let yol = |n: &str| l.iter().any(|f| f.yol == format!(".ai-rules/kokpit/{n}"));
        assert!(yol("rfc.md") && yol("temel.md") && yol("kod.md") && !yol("yazma.md") && !yol("test.md") && !yol("debug.md"));
        let ag = oku(a.join("AGENTS.md"));
        assert!(ag.contains("`.ai-rules/kokpit/rfc.md`") && oku(a.join(".ai-rules/kokpit/rfc.md")).contains("SE38"), "{ag}");

        // Yalnızca kitteki reviewer; `tools` satırı dışında kitteki metnin aynısı.
        let ajanlar: Vec<_> = fs::read_dir(a.join(AGENTS)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(ajanlar, ["sap-reviewer.md"]);
        let r = oku(a.join(".claude/agents/sap-reviewer.md"));
        let tools = |t: &str| t.lines().find(|l| l.starts_with("tools: ")).unwrap().to_string();
        assert!(tools(&r).starts_with("tools: Read, Grep, Glob, Bash, mcp__SAP-Dev__read_source, ") && tools(&r).contains("mcp__SAP-Test__read_table") && tools(&r).ends_with(", ToolSearch"), "{}", tools(&r));
        assert!(!r.contains("vsp:"));
        let kit = text("vsp/agents/sap-reviewer.md");
        assert_eq!(r.replace(&tools(&r), ""), kit.replace(&tools(&kit), ""));
        assert!(a.join(".ai-rules/shared/AgentRules/common.md").is_file() && a.join(".ai-rules/shared/ReviewChecklists/abap-review.md").is_file());
        assert_eq!(oku(a.join(".mcp.json")), mcp);
        assert!(!a.join(".claude/skills").exists());

        kural::wired(&a).unwrap();
        let c = musteri::find(&d.0, "Eski").unwrap();
        assert!(c.problems.is_empty() && !is_vsp(&c), "{:?}", c.problems);
        assert_eq!(folders(&c), [".ai-rules\\shared", AGENTS]);
        for f in folders(&c) {
            assert_eq!(folder_state(&d.0, &c, f), Ok(()), "{f}");
        }
        repair(&d.0, &k, &c).unwrap();
        // İkinci kez hiçbir dosya değişmez.
        let once = hepsi(&a);
        kural::sync(&d.0, &k, "Eski").unwrap();
        assert!(hepsi(&a) == once);
        unlink(&a).unwrap();
        assert!(d.0.join(".ai-rules-vsp/AgentRules/common.md").is_file());
    }

    #[test]
    fn elle_degisen_reviewer_korunur() {
        let (d, k, a) = kur_rfc("kit-rfc-elle");
        kural::sync(&d.0, &k, "Eski").unwrap();
        fs::write(a.join(".claude/agents/sap-reviewer.md"), "benim").unwrap();
        kural::sync(&d.0, &k, "Eski").unwrap();
        assert_eq!(oku(a.join(".claude/agents/sap-reviewer.md")), "benim");
        assert_eq!(changed_agents(&d.0, &k, &musteri::find(&d.0, "Eski").unwrap()).len(), 1);

        // Kendi ajanları olan klasöre dokunulmaz; kurallar yine yazılır ve neden söylenir.
        let (d, k, a) = kur_rfc("kit-rfc-kendi");
        fs::create_dir_all(a.join(AGENTS)).unwrap();
        fs::write(a.join(".claude/agents/benim.md"), "x").unwrap();
        kural::sync(&d.0, &k, "Eski").unwrap();
        assert!(a.join(".ai-rules/kokpit/rfc.md").is_file() && !a.join(".claude/agents/sap-reviewer.md").exists());
        assert!(musteri::find(&d.0, "Eski").unwrap().problems.iter().any(|p| p.starts_with("Ajan kiti kurulmadı")));
    }

    #[test]
    fn vsp_kiti_degismez() {
        let (d, k, a) = kur_vsp("kit-vsp-ayni");
        let l = kural::sync(&d.0, &k, "Ornek").unwrap();
        let mut ajanlar: Vec<_> = fs::read_dir(a.join(AGENTS)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        ajanlar.sort();
        assert_eq!(ajanlar, ["sap-developer.md", "sap-documenter.md", "sap-explorer.md", "sap-reviewer.md"]);
        assert!(!l.iter().any(|f| f.yol.ends_with("/rfc.md")));
    }

    #[test]
    fn kendi_ajani_olan_vsp_musterisine_dokunulmaz() {
        let (d, k, a) = kur_vsp("kit-vsp-kendi");
        fs::create_dir_all(a.join(".claude/agents")).unwrap();
        fs::write(a.join(".claude/agents/benim.md"), "x").unwrap();
        let mcp = oku(a.join(".mcp.json"));
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert_eq!(oku(a.join(".mcp.json")), mcp);
        assert!(a.join(".ai-rules/kokpit/temel.md").is_file() && !a.join(".ai-rules/shared").exists() && !a.join(".claude/agents/sap-developer.md").exists());
        assert!(musteri::find(&d.0, "Ornek").unwrap().problems.iter().any(|p| p.starts_with("Ajan kiti kurulmadı")));
    }

    #[test]
    fn eski_vsp_li_musteri_uyarilir() {
        let (d, k, a) = kur_vsp("kit-vsp-eski");
        fs::create_dir_all(a.join("yok")).unwrap();
        fs::copy(r"C:\Windows\System32\whoami.exe", a.join("yok/vsp.exe")).unwrap(); // --help çıktısında "focused" yok
        let mcp = oku(a.join(".mcp.json"));
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert_eq!(oku(a.join(".mcp.json")), mcp);
        assert!(!a.join(".claude/agents/sap-developer.md").exists());
        let p = musteri::find(&d.0, "Ornek").unwrap().problems;
        assert!(p.iter().any(|p| p.starts_with("Ajan kiti kurulmadı") && p.contains("eski bir sürüm")), "{p:?}");
    }

    #[test]
    fn kit_eksiksiz() {
        for f in ["musteri/AGENTS.md", "musteri/CLAUDE.md", "musteri/settings.json", "musteri/ai-state.md", "musteri/platform-gui.md", "ortak/CHANGELOG.md", "ortak/_TEMPLATE.md"] {
            assert!(!text(f).is_empty(), "{f}");
        }
        assert!(covers("OBJECT_NAMING") && covers("CLIENT") && !covers("YOK"));
        assert!(shared(&PLACES).count() > 45 && shared(&VSP_PLACES).count() > 40);
    }
}
