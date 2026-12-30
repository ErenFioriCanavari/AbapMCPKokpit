//! Müşteri klasöründeki kurallar: konu başına bir dosya, yolları `AGENTS.md` içinde.
//!
//! sap-adt ve vsp ile çalışan müşteriler ajan kitini kullanır (`kit.rs`): ortak kurallar `.ai-rules\shared`, Kokpit'in
//! ayarları `.ai-rules\local\Overrides\kokpit.md`. Kit kurulamayanlara (Public Cloud, klasöründe başka ajanlar olan)
//! Kokpit'in konu dosyaları `.ai-rules\kokpit` altına yazılır.
//!
//! Klasörde hangi yapay zekâ çalışırsa çalışsın `AGENTS.md`'den başlar, işe uyan dosyaları okur. Claude Code onu
//! `CLAUDE.md`, Gemini `GEMINI.md` içindeki `@AGENTS.md` satırıyla yükler. Dosyalar müşteri klasörünün içindedir:
//! üst klasördekini araçlar ya okuyamaz ya da onay sorar. Kodun yanlış yere yazılması ayrıca
//! `.claude\settings.local.json` içindeki yasakla engellenir.

use crate::{adt, ayar, bilgi, dosya, esitle, kit, musteri, sistem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const RULES: &str = ".ai-rules";
const DIR: &str = "kokpit";
/// Ajan kitini kullanan müşteride Kokpit'in ayarlarından üretilen tek dosya.
const KIT_FILE: &str = ".ai-rules/local/Overrides/kokpit.md";
/// Dosyanın Kokpit'e ait olduğunu gösteren satır; olmayan dosyaya dokunulmaz.
const OWNER: &str = "yazan: SAP Kokpit, elle değiştirmeyin";
const IMPORT: &str = "@AGENTS.md";
const START: &str = "<!-- KOKPIT:KURAL:START";
const END: &str = "<!-- KOKPIT:KURAL:END -->";
/// Önceki sürümün tek parça kural dosyası.
const OLD_FILE: &str = "KURALLAR.md";
const OLD_MARK: &str = "<!-- SAP Kokpit yazar; elle değiştirmeyin. -->";
const OLD_LINES: [&str; 2] = ["Uyulacak kurallar ve arşivin yeri: aşağıdaki dosya her işten önce geçerlidir.", "@KURALLAR.md"];
/// Arşiv yalnızca `docs` altındadır; Claude'un dosya araçları buralara yazamaz.
const DENY: [&str; 4] = ["Edit(**/*.abap)", "Edit(**/arşiv/**)", "Edit(**/arsiv/**)", "Edit(**/Arşiv/**)"];

/// Yalnızca sap-adt sunucusunun iç denetimi olan kurallar; başka araçta karşılığı yoktur ve yazılırsa işi boş yere durdurur.
const SERVER_ONLY: [&str; 4] = ["SYSTEM_MATCH", "READ_ONLY_DEFAULT", "TLS_VERIFY", "AUDIT_LOG"];

const TOPICS: &str = include_str!("../sablon/kurallar/dizin.json");
const BASE: &str = include_str!("../sablon/kurallar/temel.md");
const ARCHIVE: &str = include_str!("../sablon/kurallar/arsiv.md");
const RFC: &str = include_str!("../sablon/kurallar/rfc.md");
/// SOAP-RFC yalnızca okur: yazma, denetim ve debug kurallarının bu bağlantıda karşılığı yoktur.
const RFC_SKIP: [&str; 3] = ["yazma.md", "test.md", "debug.md"];
const INDEX: &str = include_str!("../sablon/kurallar/AGENTS.md");
const KIT_INDEX: &str = include_str!("../sablon/kurallar/AGENTS-kit.md");

#[derive(Deserialize)]
struct Topic {
    dosya: String,
    baslik: String,
    ne_zaman: String,
    kategoriler: Vec<String>,
}

/// Bir kural dosyası; Talimatlar sekmesinde de gösterilir.
#[derive(Serialize)]
pub struct RuleFile {
    /// Müşteri klasörüne göre yol.
    pub yol: String,
    pub ne_zaman: String,
    pub metin: String,
}

/// Kuralın somut biçimi. Sunucudaki `src/policy/validator.js` ve `validator.json` ile aynı olmalı.
fn detail(id: &str, dev: &str) -> String {
    match id {
        "VAR_PREFIX" => " Değişken `LV_` `GV_` `MV_`, iç tablo `LT_` `GT_` `MT_`, yapı `LS_` `GS_` `MS_`, referans `LO_` `GO_` `MO_`, range `LR_` `GR_` `MR_`, sabit `LC_` `GC_`, field-symbol `<LS_...>`, parametre `P_`, select-option `S_`.".into(),
        "OBJECT_NAMING" => " `PP` yerine modül kodu gelir: program `ZPP_R_` `ZPP_P_` `ZPP_M_`, sınıf `ZPP_CL_`, exception sınıfı `ZPP_CX_`, interface `ZPP_IF_`, fonksiyon grubu `ZPP_FG_`, CDS `ZPP_I_` `ZPP_C_`. Var olan nesnenin adı değiştirilmez.".into(),
        "REVISION_NOTE" => format!(" Biçimi: `* Tarih: GG.AA.YYYY Kullanıcı Adı: {} Açıklama: ...`", if dev.is_empty() { "<GELİŞTİRİCİ>" } else { dev }),
        _ => String::new(),
    }
}

/// Açık kurallardan üretilen dosyalar. Bütün kuralları kapalı olan konunun dosyası olmaz.
fn files(s: &ayar::Settings, id: &str, adt: bool) -> Vec<RuleFile> {
    let off = s.off_for(id);
    let str = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
    let mut rules = s.katalog["rules"].as_array().cloned().unwrap_or_default();
    rules.retain(|r| adt || !SERVER_ONLY.iter().any(|x| r["id"] == *x));
    let topics: Vec<Topic> = serde_json::from_str(TOPICS).unwrap_or_default();
    topics.into_iter().filter_map(|t| {
        let on: String = rules.iter().filter(|r| t.kategoriler.iter().any(|c| r["category"] == *c) && !off.contains(&str(r, "id")))
            .map(|r| format!("- **{}:** {}.{}\n", str(r, "title"), str(r, "description").trim_end_matches('.'), detail(&str(r, "id"), &s.gelistirici))).collect();
        let body = match t.dosya.as_str() {
            "temel.md" => {
                let closed: Vec<String> = rules.iter().filter(|r| off.contains(&str(r, "id"))).map(|r| str(r, "title")).collect();
                let closed = if closed.is_empty() { String::new() } else { format!("\n## Kapalı kurallar\nKullanıcı bunları kapattı; uygulanmaz: {}.\n", closed.join(", ")) };
                format!("{}{closed}", BASE.replace("\r\n", "\n"))
            }
            "arsiv.md" => format!("{on}\n{}", ARCHIVE.replace("\r\n", "\n")),
            "request.md" => {
                let dev = if s.gelistirici.is_empty() {
                    "- Geliştirici adı girilmemiş: request'e yazılmaz. Kullanıcı SAP Kokpit'te **Ayarlar > Genel** sayfasına yönlendirilir.\n".to_string()
                } else {
                    format!("- Geliştirici adı: `{}`. Bu ad, kalıptaki yerinde geçmeyen request'e yazılmaz.\n", s.gelistirici)
                };
                format!("- Request açıklaması kalıbı: `{}`\n{dev}{on}", s.request_kalibi)
            }
            _ if on.is_empty() => return None,
            _ => on,
        };
        let when = t.ne_zaman.replace("**", "");
        let metin = format!("---\ndescription: {}\nne_zaman: {when}\n{OWNER}\n---\n\n# {}\n\n{}\n", t.baslik, t.baslik, body.trim());
        Some(RuleFile { yol: format!("{RULES}/{DIR}/{}", t.dosya), ne_zaman: t.ne_zaman, metin })
    }).collect()
}

/// ADT'siz (SOAP-RFC) müşterinin kuralları: konu dosyaları ve bu bağlantıyla nasıl çalışılacağı.
fn rfc_files(s: &ayar::Settings, id: &str) -> Vec<RuleFile> {
    let mut l = files(s, id, false);
    l.retain(|f| !RFC_SKIP.iter().any(|n| f.yol.ends_with(&format!("/{n}"))));
    let title = "ADT'siz sistemde çalışma";
    l.insert(0, RuleFile {
        yol: format!("{RULES}/{DIR}/rfc.md"),
        ne_zaman: "**Her iş**: ADT'siz sistem, bağlantı yalnızca okur".into(),
        metin: format!("---\ndescription: {title}\nne_zaman: Her iş\n{OWNER}\n---\n\n# {title}\n\n{}\n", RFC.replace("\r\n", "\n").trim()),
    });
    l
}

/// Ajan kitiyle çalışan müşteri için: geliştirici, request kalıbı, kapalı kurallar ve kitte anlatılmayan kurallar.
fn kit_file(s: &ayar::Settings, id: &str) -> RuleFile {
    let off = s.off_for(id);
    let str = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
    let rules = s.katalog["rules"].as_array().cloned().unwrap_or_default();
    let line = |r: &Value| format!("- **{}:** {}.{}\n", str(r, "title"), str(r, "description").trim_end_matches('.'), detail(&str(r, "id"), &s.gelistirici));
    let (closed, open): (Vec<Value>, Vec<Value>) = rules.into_iter().partition(|r| off.contains(&str(r, "id")));
    let extra: String = open.iter().filter(|r| !kit::covers(&str(r, "id")) && !SERVER_ONLY.iter().any(|x| r["id"] == *x)).map(line).collect();
    let dev = if s.gelistirici.is_empty() {
        "- Geliştirici adı girilmemiş: request'e yazılmaz. Kullanıcı SAP Kokpit'te **Ayarlar > Genel** sayfasına yönlendirilir.\n".to_string()
    } else {
        format!("- Geliştirici adı: `{0}`. Şablonlardaki `<GELİŞTİRİCİ>` yerine bu yazılır. Bu ad, kalıptaki yerinde geçmeyen request'e yazılmaz.\n", s.gelistirici)
    };
    let mut t = format!("---\ndescription: SAP Kokpit ayarları (geliştirici adı, request kalıbı, ek ve kapalı kurallar)\n{OWNER}\n---\n\n# Kokpit ayarları\n\nSAP Kokpit'in Ayarlar sayfasından üretilir ve ortak kurallara üstündür.\n\n## Geliştirici ve request\n\n{dev}- Request açıklaması kalıbı: `{}`\n", s.request_kalibi);
    if !extra.is_empty() {
        t += &format!("\n## Ek kurallar\n\n{extra}");
    }
    if !closed.is_empty() {
        t += &format!("\n## Kapalı kurallar\n\nKullanıcı bunları kapattı; ortak kural dosyalarında geçse de uygulanmaz: {}.\n", closed.iter().map(|r| str(r, "title")).collect::<Vec<_>>().join(", "));
    }
    RuleFile { yol: KIT_FILE.into(), ne_zaman: "**Her iş**: geliştirici adı, request kalıbı, ek ve kapalı kurallar".into(), metin: t }
}

/// Kokpit'in yazmadığı kural dosyaları (müşteriye özel olanlar, ortak kural bağlantısı): (yol, açıklama).
fn others(dir: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, rel: &str, depth: u8, out: &mut Vec<(String, String)>) {
        // Kendi iş → dosya haritası olan kural setinde harita yeter; dosyalarını o seçtirir.
        let map = "AgentRules/rule-map.md";
        if dir.join(map).is_file() {
            for f in ["AgentRules/common.md", map] {
                if let Some(t) = dosya::read_text(&dir.join(f)) {
                    out.push((format!("{rel}/{f}"), describe(&t)));
                }
            }
            return;
        }
        let mut l: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
        l.sort_by_key(|e| e.file_name());
        for e in l {
            let (name, p) = (e.file_name().to_string_lossy().to_string(), e.path());
            let r = format!("{rel}/{name}");
            if p.is_dir() {
                if depth > 0 && r != format!("{RULES}/{DIR}") {
                    walk(&p, &r, depth - 1, out);
                }
            } else if name.ends_with(".md") && !["README.md", "CHANGELOG.md"].contains(&name.as_str()) {
                out.push((r, describe(&dosya::read_text(&p).unwrap_or_default())));
            }
        }
    }
    let mut out = vec![];
    walk(&dir.join(RULES), RULES, 4, &mut out);
    out
}

/// Dosyanın ne için olduğu: `description` satırı, yoksa ilk başlığı.
fn describe(t: &str) -> String {
    let head = t.trim_start_matches('\u{feff}').strip_prefix("---").and_then(|r| r.split_once("\n---")).map_or("", |x| x.0);
    let d = head.lines().find_map(|l| l.strip_prefix("description:")).or_else(|| t.lines().find_map(|l| l.strip_prefix("# "))).unwrap_or("");
    d.trim().trim_matches(['"', '\'']).replace('|', "/")
}

/// `AGENTS.md` içindeki bölüm: hangi işte hangi dosya.
fn index(mcp: &Path, dir: &Path, own: &[RuleFile], with_kit: bool) -> String {
    let mut rows: Vec<String> = own.iter().map(|f| format!("| {} | `{}` |", f.ne_zaman, f.yol)).collect();
    let fixed = [
        ("**Her iş**: ortak çalışma kuralları, yasaklar, dönüş biçimi", ".ai-rules/shared/AgentRules/common.md"),
        ("**SAP veya kod işi**: hangi işte hangi dosyanın okunacağı", ".ai-rules/shared/AgentRules/rule-map.md"),
        ("Arşivleme, kodu veya işi belgeleme", ".ai-rules/shared/AbapTemplates/code-doc.md"),
    ];
    if with_kit {
        rows.splice(0..0, [format!("| {} | `{}` |", fixed[0].0, fixed[0].1)]);
        rows.extend(fixed[1..].iter().map(|f| format!("| {} | `{}` |", f.0, f.1)));
    }
    for (p, d) in others(dir) {
        if own.iter().any(|f| f.yol == p) || (with_kit && fixed.iter().any(|f| f.1 == p)) {
            continue;
        }
        let when = if d.is_empty() { "Konusu işe uyuyorsa".to_string() } else { d };
        rows.push(format!("| {when} | `{p}` |"));
    }
    if mcp.join("GENEL_KURALLAR.md").is_file() {
        rows.push("| **Her iş**: kullanıcının ortak kuralları | `../GENEL_KURALLAR.md` |".into());
    }
    let text = if with_kit { KIT_INDEX } else { INDEX };
    text.replace("\r\n", "\n").trim_end().replace("{TABLO}", &rows.join("\n"))
}

/// Bölümü yerinde yeniler; yoksa başlığın altına koyar. Kalan metin değişmez.
fn with_index(md: &str, block: &str) -> String {
    let nl = if md.contains("\r\n") { "\r\n" } else { "\n" };
    let block = block.replace('\n', nl);
    if let Some((a, b)) = md.find(START).and_then(|a| Some((a, a + md[a..].find(END)? + END.len()))) {
        return format!("{}{block}{}", &md[..a], &md[b..]);
    }
    under_title(md, &block, nl)
}

fn under_title(md: &str, text: &str, nl: &str) -> String {
    let first = md.split_inclusive('\n').next().unwrap_or("");
    let (title, rest) = if first.starts_with("# ") { (format!("{}{nl}{nl}", first.trim_end()), &md[first.len()..]) } else { (String::new(), md) };
    let rest = rest.trim_start_matches(['\r', '\n']);
    if rest.is_empty() { format!("{title}{text}{nl}") } else { format!("{title}{text}{nl}{nl}{rest}") }
}

/// `@AGENTS.md` satırını ekler, önceki sürümün satırlarını kaldırır.
fn with_import(md: &str) -> String {
    let nl = if md.contains("\r\n") { "\r\n" } else { "\n" };
    let mut md = md.to_string();
    if md.lines().any(|l| l.trim() == OLD_LINES[1]) {
        for l in OLD_LINES {
            md = md.replace(&format!("{l}{nl}{nl}"), "").replace(&format!("{l}{nl}"), "");
        }
    }
    let md = md.replace("Genel kurallar (`MCP\\GENEL_KURALLAR.md`) geçerlidir. ", "");
    if md.lines().any(|l| l.trim() == IMPORT) { md } else { under_title(&md, IMPORT, nl) }
}

/// Yasakları ekler. Dosya okunamıyorsa dokunulmaz: Claude Code da onu geçersiz sayar, kullanıcı uyarılır.
fn deny(dir: &Path) -> Result<(), String> {
    let p = dir.join(".claude").join("settings.local.json");
    let mut v: Value = if p.exists() {
        dosya::read_text(&p).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object)
            .ok_or(".claude\\settings.local.json geçerli JSON değil; önce o düzeltilmeli.")?
    } else {
        json!({})
    };
    let before = v.clone();
    if !v["permissions"].is_object() {
        v["permissions"] = json!({});
    }
    let list = &mut v["permissions"]["deny"];
    if !list.is_array() {
        *list = json!([]);
    }
    if let Some(l) = list.as_array_mut() {
        for d in DENY {
            if !l.iter().any(|x| x == d) {
                l.push(json!(d));
            }
        }
    }
    if v == before {
        return Ok(());
    }
    std::fs::create_dir_all(dir.join(".claude")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&p, &text).map_err(|e| format!("settings.local.json yazılamadı: {e}"))
}

/// Metni `f` ile değiştirir; var olan dosyanın önce yedeği alınır. Aynıysa dokunulmaz.
fn update(kokpit: &Path, id: &str, dir: &Path, name: &str, f: impl Fn(&str) -> String) -> Result<(), String> {
    let p = dir.join(name);
    let old = dosya::read_text(&p);
    if old.is_none() && p.exists() {
        return Err(format!("{name} okunamadı."));
    }
    let new = f(&old.clone().unwrap_or_else(|| format!("# {id}\n")));
    if old.as_deref() == Some(new.as_str()) {
        return Ok(());
    }
    if old.is_some() {
        dosya::backup(kokpit, id, &p)?;
    }
    dosya::write_safe(&p, &new).map_err(|e| format!("{name} yazılamadı: {e}"))
}

/// Kural dosyalarını yazar; artık olmayan konunun dosyası silinir. Kokpit'in yazmadığı dosyaya dokunulmaz.
fn write_files(dir: &Path, list: &[RuleFile]) -> Result<(), String> {
    let to = dir.join(RULES).join(DIR);
    // Bağlantıysa başka müşterilerin veya kullanıcının ortak klasörüne yazılırdı.
    for p in [dir.join(RULES), to.clone(), dir.join(RULES).join("local"), dir.join(RULES).join("local").join("Overrides")] {
        if fs::symlink_metadata(&p).is_ok_and(|m| !m.is_dir()) {
            return Err(format!("{} bir bağlantı veya dosya; kurallar oraya yazılmaz.", p.display()));
        }
    }
    let ours = |p: &Path| dosya::read_text(p).is_some_and(|t| t.lines().take(6).any(|l| l == OWNER));
    if let Some(f) = list.iter().find(|f| dir.join(&f.yol).exists() && !ours(&dir.join(&f.yol))) {
        return Err(format!("{} Kokpit'in dosyası değil; adını değiştirin, kurallar yazılamadı.", f.yol));
    }
    for f in list {
        let p = dir.join(&f.yol);
        if dosya::read_text(&p).as_deref() != Some(f.metin.as_str()) {
            p.parent().map_or(Ok(()), fs::create_dir_all).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
            dosya::write_safe(&p, &f.metin).map_err(|e| format!("{} yazılamadı: {e}", f.yol))?;
        }
    }
    for e in fs::read_dir(&to).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !list.iter().any(|f| f.yol.ends_with(&format!("/{name}"))) && ours(&e.path()) {
            let _ = fs::remove_file(e.path());
        }
    }
    let _ = fs::remove_dir(&to); // yalnızca boşsa silinir
    let kit = dir.join(KIT_FILE);
    if !list.iter().any(|f| f.yol == KIT_FILE) && ours(&kit) {
        let _ = fs::remove_file(kit);
    }
    Ok(())
}

/// Müşterinin kural dosyalarını, `AGENTS.md` tablosunu, araçların başlangıç dosyalarını ve yasakları günceller.
pub fn sync(mcp: &Path, kokpit: &Path, id: &str) -> Result<Vec<RuleFile>, String> {
    let c = musteri::find(mcp, id)?;
    let (id, dir) = (c.id.as_str(), mcp.join(&c.id));
    let is_adt = c.systems.iter().any(|s| s.launcher == adt::LAUNCHER);
    // Kit kurulamıyorsa müşteri kuralsız kalmaz: Kokpit'in konu dosyaları yazılır.
    let with_kit = if is_adt {
        kit::install(mcp, kokpit).and_then(|_| kit::customer(mcp, kokpit, &c)).is_ok()
    } else {
        kit::is_vsp(&c) && kit::vsp_customer(mcp, kokpit, &c).is_ok()
    };
    let is_rfc = musteri::is_rfc(&c);
    if is_rfc {
        let _ = kit::rfc_customer(mcp, kokpit, &c); // engeli müşteri kartı söyler; kurallar yine yazılır
    }
    let s = ayar::read(kokpit);
    let mut list = if with_kit { vec![kit_file(&s, id)] } else if is_rfc { rfc_files(&s, id) } else { files(&s, id, is_adt) };
    write_files(&dir, &list)?;
    let table = index(mcp, &dir, &list, with_kit);
    update(kokpit, id, &dir, "AGENTS.md", |t| with_index(t, &table))?;
    update(kokpit, id, &dir, "CLAUDE.md", |t| with_import(&sistem::refresh_rules(t, &c)))?;
    let gemini = dir.join("GEMINI.md");
    if !gemini.exists() {
        dosya::write_safe(&gemini, &format!("# {id}\n\n{IMPORT}\n")).map_err(|e| format!("GEMINI.md yazılamadı: {e}"))?;
    }
    let old = dir.join(OLD_FILE);
    if dosya::read_text(&old).is_some_and(|t| t.starts_with(OLD_MARK)) {
        let _ = fs::remove_file(old);
    }
    esitle::apply(mcp, kokpit, id, esitle::Mode::Bos)?;
    bilgi::sync(mcp, kokpit, id)?; // sistem özellikleri CLAUDE.md'den AGENTS.md'ye geçer
    deny(&dir)?;
    if with_kit {
        list.extend(kit::rule_files(&dir).into_iter().map(|(yol, metin)| RuleFile { ne_zaman: describe(&metin), yol, metin }));
    }
    Ok(list)
}

/// Claude kuralları `CLAUDE.md` → `AGENTS.md` → kural tablosu yoluyla bulur. Zincir kopuksa kopan yer döner.
pub fn wired(dir: &Path) -> Result<(), String> {
    let read = |f: &str| dosya::read_text(&dir.join(f)).unwrap_or_default();
    if !read("AGENTS.md").contains(START) {
        return Err("AGENTS.md dosyasında kural listesi yok; Claude hangi kuralı ne zaman okuyacağını bilemez.".into());
    }
    if !read("CLAUDE.md").lines().any(|l| l.trim() == IMPORT) {
        return Err("CLAUDE.md, AGENTS.md dosyasını okutmuyor; Claude kuralları görmez.".into());
    }
    Ok(())
}

/// Kokpit'in daha önce yazdığı müşteride kuralları yeniler; ötekine dokunmaz.
pub fn sync_known(mcp: &Path, kokpit: &Path, id: &str) -> Result<(), String> {
    let known = dosya::read_text(&mcp.join(id).join("AGENTS.md")).is_some_and(|t| t.contains(START));
    if known { sync(mcp, kokpit, id).map(|_| ()) } else { Ok(()) }
}

/// Müşterinin ortak kurallardan farkı.
#[derive(Serialize)]
pub struct Own {
    /// Yalnızca bu müşteride kapatılan ve açılan kuralların başlıkları.
    pub kapali: Vec<String>,
    pub acik: Vec<String>,
    /// Ortak kuralı ezen veya elle değiştirilmiş dosyalar.
    pub dosyalar: Vec<String>,
}

/// `Overrides` altındaki, Kokpit'in yazmadığı kural dosyaları. Bağlantı olan klasör başka müşterilerin de olabilir; girilmez.
fn overrides(dir: &Path) -> Vec<String> {
    fn walk(p: &Path, rel: &str, out: &mut Vec<String>) {
        if !fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
            return;
        }
        for e in fs::read_dir(p).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let r = format!("{rel}/{name}");
            if e.path().is_dir() {
                walk(&e.path(), &r, out);
            } else if name.ends_with(".md") && name != "README.md" && r != KIT_FILE {
                out.push(r);
            }
        }
    }
    let mut out = vec![];
    if [RULES, ".ai-rules/local"].iter().all(|p| fs::symlink_metadata(dir.join(p)).is_ok_and(|m| m.is_dir())) {
        walk(&dir.join(".ai-rules/local/Overrides"), ".ai-rules/local/Overrides", &mut out);
    }
    out.sort();
    out
}

pub fn own(mcp: &Path, kokpit: &Path, id: &str) -> Result<Own, String> {
    let c = musteri::find(mcp, id)?;
    let s = ayar::read(kokpit);
    let titles = |key: &str| {
        let list = s.customers[&c.id][key].as_array().cloned().unwrap_or_default();
        s.katalog["rules"].as_array().into_iter().flatten().filter(|r| list.contains(&r["id"])).filter_map(|r| r["title"].as_str().map(String::from)).collect()
    };
    let mut dosyalar = overrides(&mcp.join(&c.id));
    dosyalar.extend(kit::changed_agents(mcp, kokpit, &c).into_iter().map(|x| x.0.replace('\\', "/")));
    Ok(Own { kapali: titles("rulesOff"), acik: titles("rulesOn"), dosyalar })
}

/// Müşterinin kurallarını ortak kurallarla eşitler: istisnaları silinir, ortak kuralı ezen dosyalar yedeklenip kaldırılır.
/// Süreç, UI5 mimarisi ve talimat metinleri kural değildir; kalır.
pub fn reset(mcp: &Path, kokpit: &Path, id: &str) -> Result<(), String> {
    let c = musteri::find(mcp, id)?;
    let dir = mcp.join(&c.id);
    let (files, agents) = (overrides(&dir), kit::changed_agents(mcp, kokpit, &c));
    // Hepsinin yedeği alınmadan hiçbiri değişmez.
    for rel in files.iter().chain(agents.iter().map(|x| &x.0)) {
        dosya::backup(kokpit, &c.id, &dir.join(rel))?;
    }
    ayar::reset_rules(kokpit, Some(&c.id))?;
    for rel in &files {
        fs::remove_file(dir.join(rel)).map_err(|e| format!("{rel} silinemedi: {e}"))?;
    }
    for (rel, text) in &agents {
        dosya::write_safe(&dir.join(rel), text).map_err(|e| format!("{rel} yazılamadı: {e}"))?;
        let _ = fs::remove_file(dir.join(format!("{rel}.yeni"))); // artık aynısı
    }
    kit::repair(mcp, kokpit, &c)?;
    sync(mcp, kokpit, &c.id).map(|_| ())
}

/// Açılışta ve ayar değişince. Kendi `AGENTS.md`'si olan müşteriye ilk kez yazmak, o müşteri açılınca olur.
pub fn sync_all(mcp: &Path, kokpit: &Path) {
    for c in musteri::scan(mcp) {
        let p = mcp.join(&c.id).join("AGENTS.md");
        if !p.exists() || dosya::read_text(&p).is_some_and(|t| t.contains(START)) {
            let _ = sync(mcp, kokpit, &c.id); // müşteri açılırken yeniden denenir, hata orada gösterilir
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn kur(d: &Gecici) -> std::path::PathBuf {
        let a = d.0.join("Ornek");
        // Kendi ajanı olan müşteriye kit kurulmaz; Kokpit'in konu dosyaları yazılır.
        fs::create_dir_all(a.join(".claude/agents")).unwrap();
        fs::write(a.join(".claude/agents/kendi.md"), "x").unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{"SAP-Dev":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:Ornek:SAP-Dev","vsp.exe","--url","https://dev:443","--client","100"]}}}"#).unwrap();
        fs::write(a.join("CLAUDE.md"), "# Ornek\r\n\r\nbenim kuralım\r\n").unwrap();
        fs::write(a.join(".claude/settings.local.json"), r#"{"permissions":{"deny":["Read(.env)"]},"x":1}"#).unwrap();
        a
    }

    fn oku(p: std::path::PathBuf) -> String {
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn konu_dosyalari_ve_tablo_yazilir() {
        let d = Gecici::new("kural");
        let (a, k) = (kur(&d), d.0.join("_kokpit"));
        ayar::set_developer(&k, "ayilmaz").unwrap();
        ayar::set_rule(&k, Some("Ornek"), "SELECT_STAR", false).unwrap();
        let l = sync(&d.0, &k, "Ornek").unwrap();
        // 44 kuraldan biri kapalı, dördü yalnızca sap-adt sunucusunda anlamlı.
        let hepsi: String = l.iter().map(|f| f.metin.as_str()).collect();
        let katalog = ayar::read(&k).katalog;
        let var = |id: &str| {
            let r = katalog["rules"].as_array().unwrap().iter().find(|r| r["id"] == *id).unwrap();
            hepsi.contains(&format!("- **{}:**", r["title"].as_str().unwrap()))
        };
        let n = katalog["rules"].as_array().unwrap().iter().filter(|r| var(r["id"].as_str().unwrap())).count();
        assert_eq!((l.len(), n, var("SELECT_STAR")), (10, 39, false));
        // Tablodaki her yol gerçekten var ve dosyanın başındaki alanlar okunuyor.
        let ag = oku(a.join("AGENTS.md"));
        for f in &l {
            assert!(ag.contains(&format!("`{}`", f.yol)) && oku(a.join(&f.yol)) == f.metin, "{}", f.yol);
            assert!(!describe(&f.metin).is_empty() && !f.metin.contains("vsp"));
        }
        let kural = |n: &str| oku(a.join(RULES).join(DIR).join(n));
        assert!(kural("temel.md").contains("## Kapalı kurallar") && kural("request.md").contains("`AYILMAZ`"));
        assert!(kural("isimlendirme.md").contains("Kullanıcı Adı: AYILMAZ") && kural("arsiv.md").contains("docs/nesne/<tür>/<NESNE>.md"));
        let md = oku(a.join("CLAUDE.md"));
        assert_eq!(md, "# Ornek\r\n\r\n@AGENTS.md\r\n\r\nbenim kuralım\r\n");
        assert!(oku(a.join("GEMINI.md")).contains(IMPORT));
        let s: Value = serde_json::from_str(&oku(a.join(".claude/settings.local.json"))).unwrap();
        assert_eq!((s["permissions"]["deny"].as_array().unwrap().len(), &s["x"]), (5, &json!(1)));

        // İkinci kez hiçbir şey değişmez, yeni yedek alınmaz.
        let yedek = || fs::read_dir(k.join("yedek/Ornek")).unwrap().count();
        let n = yedek();
        sync(&d.0, &k, "Ornek").unwrap();
        assert_eq!((yedek(), oku(a.join("CLAUDE.md")), oku(a.join("AGENTS.md"))), (n, md, ag));

        // Bütün debug kuralları kapanınca dosyası da tablodaki satırı da gider.
        for r in ["DEBUG_OFF", "DEBUG_READ_ONLY", "DEBUG_OWN_USER"] {
            ayar::set_rule(&k, Some("Ornek"), r, false).unwrap();
        }
        sync_all(&d.0, &k);
        assert!(!a.join(".ai-rules/kokpit/debug.md").exists() && !oku(a.join("AGENTS.md")).contains("debug.md"));
    }

    #[test]
    fn kullanicinin_dosyalari_kalir_ve_tabloya_girer() {
        let d = Gecici::new("kural-kendi");
        let (a, k) = (kur(&d), d.0.join("_kokpit"));
        let yaz = |p: &str, t: &str| {
            fs::create_dir_all(a.join(p).parent().unwrap()).unwrap();
            fs::write(a.join(p), t).unwrap();
        };
        yaz("AGENTS.md", "# Benim\n\nmetnim\n");
        yaz(".ai-rules/local/Surec/uretim.md", "---\ndescription: \"Üretim | teyit\"\n---\n# X\n");
        yaz(".ai-rules/shared/AgentRules/rule-map.md", "# Harita\n");
        yaz(".ai-rules/shared/AbapRules/cds.md", "# CDS\n");
        // Kendi AGENTS.md'si olan müşteriye açılışta yazılmaz.
        sync_all(&d.0, &k);
        assert_eq!(oku(a.join("AGENTS.md")), "# Benim\n\nmetnim\n");
        sync(&d.0, &k, "Ornek").unwrap();
        let ag = oku(a.join("AGENTS.md"));
        assert!(ag.starts_with("# Benim\n\n<!-- KOKPIT:KURAL:START") && ag.ends_with("-->\n\nmetnim\n"), "{ag}");
        assert!(ag.contains("| Üretim / teyit | `.ai-rules/local/Surec/uretim.md` |") && ag.contains("| Harita | `.ai-rules/shared/AgentRules/rule-map.md` |"));
        assert!(!ag.contains("cds.md"), "haritası olan setin dosyaları tek tek yazılmaz");

        yaz(".ai-rules/kokpit/kod.md", "# benim\n");
        assert!(sync(&d.0, &k, "Ornek").err().unwrap().contains("Kokpit'in dosyası değil"));
        assert_eq!(oku(a.join(".ai-rules/kokpit/kod.md")), "# benim\n");
        fs::remove_file(a.join(".ai-rules/kokpit/kod.md")).unwrap();
        yaz(".claude/settings.local.json", "{bozuk");
        assert!(sync(&d.0, &k, "Ornek").is_err());
        assert_eq!(oku(a.join(".claude/settings.local.json")), "{bozuk");
    }

    #[test]
    fn eski_tek_dosyadan_gecer() {
        let d = Gecici::new("kural-eski");
        let (a, k) = (kur(&d), d.0.join("_kokpit"));
        fs::write(a.join(OLD_FILE), format!("{OLD_MARK}\n# x\n")).unwrap();
        fs::write(a.join("CLAUDE.md"), format!("# Ornek\n\n{}\n\n{}\n\nGenel kurallar (`MCP\\GENEL_KURALLAR.md`) geçerlidir. Özel.\n", OLD_LINES[0], OLD_LINES[1])).unwrap();
        sync(&d.0, &k, "Ornek").unwrap();
        assert_eq!(oku(a.join("CLAUDE.md")), "# Ornek\n\n@AGENTS.md\n\nÖzel.\n");
        assert!(!a.join(OLD_FILE).exists());
        // Kullanıcının aynı adlı dosyası silinmez.
        fs::write(a.join(OLD_FILE), "# benim\n").unwrap();
        sync(&d.0, &k, "Ornek").unwrap();
        assert!(a.join(OLD_FILE).exists());
    }

    #[test]
    fn her_kural_bir_dosyadadir() {
        let s = ayar::read(Path::new("yok"));
        let konular: Vec<Topic> = serde_json::from_str(TOPICS).unwrap();
        for c in s.katalog["categories"].as_array().unwrap() {
            assert_eq!(konular.iter().filter(|t| t.kategoriler.iter().any(|x| c == x)).count(), 1, "{c}");
        }
        let l = files(&s, "A", true);
        let hepsi: String = l.iter().map(|f| f.metin.as_str()).collect();
        for r in s.katalog["rules"].as_array().unwrap() {
            assert!(hepsi.contains(&format!("- **{}:**", r["title"].as_str().unwrap())), "{r}");
        }
        assert!(hepsi.contains("Geliştirici adı girilmemiş"));
    }
}
