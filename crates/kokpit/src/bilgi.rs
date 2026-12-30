//! Sistem özellikleri: ilk bağlantıda SAP'den okunur, müşterinin kurallarına yazılır ve Kokpit'te gösterilir.
//!
//! Yalnızca okuma yapılır. Kayıt adres ve client ile eşleşir: bağlantının adı değişse de geçerli kalır,
//! adresi veya client'ı değişirse yeniden okunması gerekir.

use crate::musteri::{self, Problem, System};
use crate::{adt, dosya, uygulama};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const START: &str = "<!-- KOKPIT:SISTEM:START - SAP Kokpit sistemden okuyup yeniler, elle düzenleme -->";
/// Bölüm bu işaretle bulunur; başka bölümlere satır eklenirken de sınır sayılır.
pub const START_KEY: &str = "<!-- KOKPIT:SISTEM:START";
const END: &str = "<!-- KOKPIT:SISTEM:END -->";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub ad: String,
    pub surum: String,
    pub sp: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Info {
    pub url: String,
    pub client: String,
    pub sid: String,
    /// Ör. "S/4HANA 2023 SP 2".
    pub urun: String,
    /// SAP_BASIS sürümü (ör. "758") ve destek paketi.
    pub release: String,
    pub sp: String,
    pub ui5: String,
    pub veritabani: String,
    pub kernel: String,
    pub diller: Vec<String>,
    pub client_adi: String,
    /// T000 rolü: P canlı, T test, C customizing, D demo, E eğitim, S referans.
    pub rol: String,
    pub rol_metni: String,
    pub degisiklik: String,
    pub bilesenler: Vec<Component>,
    /// Okunamayan bilgiler (ör. yetki yok).
    pub eksik: Vec<String>,
    /// Unix ms.
    pub zaman: i64,
}

#[derive(Serialize, Deserialize, Default)]
struct Store {
    #[serde(default)]
    sistemler: Vec<Info>,
    /// Girişi reddedilen bağlantılar: şifre değişene kadar kendiliğinden denenmez.
    #[serde(default)]
    reddedilen: Vec<String>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(".kokpit").join("sistemler.json")
}

fn load(dir: &Path) -> Store {
    dosya::read_text(&path(dir)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(dir: &Path, s: &Store) -> Result<(), String> {
    fs::create_dir_all(dir.join(".kokpit")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let t = serde_json::to_string_pretty(s).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&path(dir), &t).map_err(|e| format!("Sistem bilgileri yazılamadı: {e}"))
}

pub fn address(url: &str) -> String {
    let u = url.trim_end_matches('/').to_lowercase();
    u.strip_suffix(":443").filter(|x| x.starts_with("https://")).map(String::from).unwrap_or(u)
}

pub fn key(url: &str, client: &str) -> String {
    format!("{}|{client}", address(url))
}

/// Sistemlere kayıtlı bilgileri ekler; çelişkileri `problems` listesine yazar.
pub fn attach(dir: &Path, systems: &mut [System], problems: &mut Vec<Problem>) {
    let store = load(dir);
    for s in systems.iter_mut() {
        let k = key(&s.url, &s.client);
        s.giris_red = store.reddedilen.contains(&k);
        s.bilgi = store.sistemler.iter().find(|i| key(&i.url, &i.client) == k).cloned();
        let Some(i) = &s.bilgi else { continue };
        if i.rol == "P" && !s.live {
            let p = Problem::from(format!("{}: SAP'de canlı (üretim) client olarak tanımlı ama adında Canlı veya Prod yok; bağlanırken onay sorulmuyor. Düzenle ile adını değiştirin.", s.name));
            // sap-adt bağlantısının adı Kokpit'ten değişmez.
            problems.push(if s.launcher == adt::LAUNCHER { p } else { Problem { duzelt: Some("duzenle"), ..p }.on(&s.name) });
        }
        if !s.sid.is_empty() && !i.sid.is_empty() && s.sid != i.sid {
            problems.push(Problem::fix(format!("{}: beklenen sistem {}, bağlanılan sistem {}. Adresi veya SID'yi düzeltin.", s.name, s.sid, i.sid), "duzenle").on(&s.name));
        }
    }
    let agents = dosya::read_text(&dir.join("AGENTS.md")).unwrap_or_default();
    let own = without_block(&agents);
    let (url, client) = (cell(&own, "ADT URL"), cell(&own, "Client / dil"));
    let client = client.get(..3).unwrap_or("");
    for s in systems.iter().filter(|s| !url.is_empty() && address(&s.url) == address(&url) && s.client == client) {
        let Some(i) = &s.bilgi else { continue };
        for (ad, want, got) in [("ABAP release", cell(&own, "ABAP release (SAP_BASIS)"), &i.release), ("SID", cell(&own, "SID"), &i.sid)] {
            if !want.is_empty() && !got.is_empty() && !want.eq_ignore_ascii_case(got) {
                let p = Problem::from(format!("AGENTS.md'de {ad} {want} yazıyor, {} sisteminde {got}. AGENTS.md düzeltilmeli.", s.name));
                // SID farkı yanlış sisteme bağlanıldığını da gösterebilir; kendiliğinden değiştirilmez.
                problems.push(if ad == "SID" { p } else { Problem { duzelt: Some("agents"), ..p } });
            }
        }
    }
}

/// AGENTS.md'deki ABAP sürümünü, bağlı sistemden okunanla değiştirir.
pub fn fix_release(mcp: &Path, kokpit: &Path, c: &musteri::Customer) -> Result<(), String> {
    let path = mcp.join(&c.id).join("AGENTS.md");
    let t = dosya::read_text(&path).ok_or("AGENTS.md okunamadı.")?;
    let own = without_block(&t);
    let (url, client) = (cell(&own, "ADT URL"), cell(&own, "Client / dil"));
    let client = client.get(..3).unwrap_or("");
    let release = c.systems.iter().filter(|s| address(&s.url) == address(&url) && s.client == client)
        .filter_map(|s| s.bilgi.as_ref()).map(|i| i.release.clone()).find(|r| !r.is_empty())
        .ok_or("Sistemin ABAP sürümü bilinmiyor; sistem kartındaki \"Şimdi oku\" ile okuyun.")?;
    // Kokpit'in kendi bölümü değil, müşterinin tablosu değişir.
    let (a, b) = find_block(&t).unwrap_or((t.len(), t.len()));
    let set = |x: &str| adt::set_cell(x, "ABAP release (SAP_BASIS)", &release);
    let new = match set(&t[..a]) {
        Some(x) => format!("{x}{}", &t[a..]),
        None => format!("{}{}", &t[..b], set(&t[b..]).ok_or("AGENTS.md'de ABAP release satırı yok.")?),
    };
    dosya::backup(kokpit, &c.id, &path)?;
    dosya::write_safe(&path, &new).map_err(|e| format!("AGENTS.md yazılamadı: {e}"))
}

/// `| etiket | değer |` satırındaki değer; doldurulmamışsa (`<...>`) boş.
pub fn cell(text: &str, label: &str) -> String {
    text.lines().filter_map(|l| {
        let mut p = l.trim().strip_prefix('|')?.split('|').map(|x| x.trim().trim_matches('`').trim());
        (p.next()? == label).then(|| p.next().unwrap_or("").to_string())
    }).next().filter(|v| !v.starts_with('<')).unwrap_or_default()
}

/// SAP'nin girişi reddettiğini hatırlar veya unutur.
pub fn set_rejected(dir: &Path, s: &System, rejected: bool) {
    let mut store = load(dir);
    let k = key(&s.url, &s.client);
    if store.reddedilen.contains(&k) != rejected {
        store.reddedilen.retain(|x| *x != k);
        if rejected {
            store.reddedilen.push(k);
        }
        let _ = save(dir, &store);
    }
}

// ---------- Yanıtları çözme ----------

/// SAP'den gelen metin kural dosyasına gireceği için tek satıra ve düz karakterlere indirilir.
fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "|`<>[]*#\\".contains(c) { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>().trim().to_string()
}

fn entity(name: &str) -> &'static str {
    match name { "amp" => "&", "apos" => "'", "quot" => "\"", _ => " " }
}

/// Atom listesi: id -> title.
fn feed(xml: &str) -> Vec<(String, String)> {
    let mut r = Reader::from_str(xml);
    let (mut out, mut tag, mut id, mut title, mut inside) = (vec![], String::new(), String::new(), String::new(), false);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                tag = e.local_name().as_ref().to_string();
                if tag == "entry" {
                    (inside, id, title) = (true, String::new(), String::new());
                }
            }
            Ok(Event::Text(t)) if inside => {
                match tag.as_str() { "id" => id += &t, "title" => title += &t, _ => {} }
            }
            Ok(Event::GeneralRef(t)) if inside && tag == "title" => title += entity(&t),
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == "entry" {
                    inside = false;
                    out.push((id.trim().to_string(), title.trim().to_string()));
                }
                tag.clear();
            }
            Ok(Event::Eof) | Err(_) => return out,
            _ => {}
        }
    }
}

/// SQL önizlemesi: sütun adı -> değerler.
fn table(xml: &str) -> HashMap<String, Vec<String>> {
    let mut r = Reader::from_str(xml);
    let (mut out, mut col, mut value): (HashMap<String, Vec<String>>, String, Option<String>) = (HashMap::new(), String::new(), None);
    loop {
        match r.read_event() {
            Ok(e @ (Event::Start(_) | Event::Empty(_))) => {
                let empty = matches!(e, Event::Empty(_));
                let (Event::Start(e) | Event::Empty(e)) = e else { continue };
                match e.local_name().as_ref() {
                    "metadata" => {
                        col = e.attributes().flatten().find(|a| a.key.local_name().as_ref() == "name").map(|a| a.value.to_uppercase()).unwrap_or_default();
                    }
                    "data" if empty => out.entry(col.clone()).or_default().push(String::new()),
                    "data" => value = Some(String::new()),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(v) = &mut value {
                    *v += &t;
                }
            }
            Ok(Event::GeneralRef(t)) => {
                if let Some(v) = &mut value {
                    *v += entity(&t);
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == "data" => {
                if let Some(v) = value.take() {
                    out.entry(col.clone()).or_default().push(v.trim().to_string());
                }
            }
            Ok(Event::Eof) | Err(_) => return out,
            _ => {}
        }
    }
}

fn trim_sp(s: &str) -> String {
    s.trim_start_matches('0').to_string()
}

fn product(c: &[Component]) -> String {
    let get = |n: &str| c.iter().find(|x| x.ad == n);
    let sp = |x: &Component| if x.sp.is_empty() { String::new() } else { format!(" SP {}", x.sp) };
    if let Some(s) = get("S4CORE") {
        let year = [("100", "1511"), ("101", "1610"), ("102", "1709"), ("103", "1809"), ("104", "1909"), ("105", "2020"), ("106", "2021"), ("107", "2022"), ("108", "2023"), ("109", "2025")]
            .iter().find(|y| y.0 == s.surum).map_or(format!("(S4CORE {})", s.surum), |y| y.1.to_string());
        format!("S/4HANA {year}{}", sp(s))
    } else if let Some(s) = get("SAP_APPL") {
        format!("ECC (SAP_APPL {}{})", s.surum, sp(s))
    } else if get("SAP_BASIS").is_some() {
        "SAP NetWeaver".into()
    } else {
        String::new()
    }
}

fn role(code: &str) -> &'static str {
    match code { "P" => "Canlı (üretim)", "T" => "Test", "C" => "Customizing", "D" => "Demo", "E" => "Eğitim/deneme", "S" => "SAP referans", _ => "" }
}

/// SCC4 ayarları: customizing kaydı ve nesne değişikliği.
fn change_text(record: &str, repo: &str) -> String {
    let a = match record {
        "" => "customizing değişikliği request'e kendiliğinden kaydedilmez",
        "1" => "customizing değişikliği request'e kaydedilir",
        "2" => "customizing değişikliğine kapalı",
        "3" => "customizing değişikliği taşınamaz",
        _ => return String::new(),
    };
    let b = match repo {
        "" => "program ve client'tan bağımsız customizing değişikliğine açık",
        "1" => "program değişikliğine açık, client'tan bağımsız customizing'e kapalı",
        "2" => "program değişikliğine kapalı, client'tan bağımsız customizing'e açık",
        "3" => "program ve client'tan bağımsız customizing değişikliğine kapalı",
        _ => return a.into(),
    };
    format!("{a}; {b}")
}

fn language(spras: &str) -> String {
    [("T", "TR"), ("E", "EN"), ("D", "DE"), ("F", "FR"), ("S", "ES"), ("I", "IT"), ("P", "PT"), ("N", "NL"), ("R", "RU"), ("A", "AR"), ("L", "PL"), ("4", "RO"), ("W", "BG"), ("1", "ZH"), ("J", "JA")]
        .iter().find(|l| l.0 == spras).map_or(clean(spras), |l| l.1.to_string())
}

const PATHS: [&str; 4] = ["/sap/bc/adt/core/http/systeminformation", "/sap/bc/adt/system/information", "/sap/bc/adt/system/components", "/sap/public/bc/ui5_ui5/resources/sap-ui-version.json"];

/// Bileşenlerden ürün, ABAP sürümü ve gösterilecek liste.
fn set_components(i: &mut Info, all: Vec<Component>) {
    i.urun = product(&all);
    if let Some(b) = all.iter().find(|c| c.ad == "SAP_BASIS") {
        (i.release, i.sp) = (b.surum.clone(), b.sp.clone());
    }
    let main = ["SAP_BASIS", "SAP_ABA", "SAP_GWFND", "SAP_UI", "S4CORE", "S4FND", "SAP_APPL", "SAP_HR", "S4HCM", "PERSONAS", "UIBAS001", "UIS4HOP1", "ST-PI"];
    i.bilesenler = all.into_iter().filter(|c| main.contains(&c.ad.as_str())).collect();
}

const EMPTY: &str = "Giriş yapıldı ama sistem bilgileri okunamadı (yetki veya eski sürüm).";

/// ADT'siz sistemin SOAP-RFC ile okunan bilgisi. SAPUI5 ve client rolü bu yolla okunmaz.
fn rfc_info(s: &System, r: Result<rfc::tools::SystemInfo, rfc::SapError>) -> Result<Info, String> {
    let r = r.map_err(|e| if e.code == rfc::AUTH { uygulama::LOGIN_REJECTED.to_string() } else { e.message })?;
    let mut i = Info { url: s.url.clone(), client: s.client.clone(), sid: clean(&r.sid).to_uppercase(), kernel: clean(&r.kernel), ..Info::default() };
    i.veritabani = match clean(&r.database).as_str() { "HDB" => "HANA".into(), x => x.into() };
    set_components(&mut i, r.components.iter().map(|(ad, surum, sp)| Component { ad: clean(ad), surum: clean(surum), sp: trim_sp(&clean(sp)) }).collect());
    if i.sid.is_empty() && i.release.is_empty() {
        return Err(EMPTY.into());
    }
    for (ad, v) in [("SID", &i.sid), ("ABAP sürümü", &i.release), ("veritabanı", &i.veritabani)] {
        if v.is_empty() {
            i.eksik.push(ad.into());
        }
    }
    Ok(i)
}

fn parse(s: &System, r: &[(u16, String)]) -> Info {
    let body = |i: usize| r.get(i).filter(|x| x.0 == 200).map(|x| x.1.as_str()).unwrap_or("");
    let mut i = Info { url: s.url.clone(), client: s.client.clone(), ..Info::default() };
    let sid = serde_json::from_str::<Value>(body(0)).ok().and_then(|v| v["systemID"].as_str().map(clean)).unwrap_or_default().to_uppercase();
    let sys: HashMap<_, _> = feed(body(1)).into_iter().collect();
    let get = |k: &str| sys.get(k).map(|v| clean(v)).unwrap_or_default();
    // Eski sistemlerde ilk adres yoktur; veritabanı adı "ABC/00" biçiminde SID ile başlar.
    i.sid = if sid.is_empty() { get("DBName").split('/').next().unwrap_or("").to_uppercase() } else { sid };
    let db = match get("DBSystem").as_str() { "HDB" => "HANA".to_string(), x => x.to_string() };
    let db_release = get("DBRelease");
    // HANA sürümünün sonundaki derleme numarası gereksiz: 2.00.079.08.1766434523
    let db_release = if db == "HANA" { db_release.split('.').take(3).collect::<Vec<_>>().join(".") } else { db_release };
    i.veritabani = format!("{db} {db_release}").trim().to_string();
    i.kernel = [get("KernelRelease"), get("KernelPatchLevel")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" PL ");
    let all: Vec<Component> = feed(body(2)).into_iter().map(|(ad, t)| {
        let p: Vec<&str> = t.split(';').collect();
        Component { ad: clean(&ad), surum: clean(p.first().unwrap_or(&"")), sp: trim_sp(&clean(p.get(2).unwrap_or(&""))) }
    }).collect();
    set_components(&mut i, all);
    i.ui5 = serde_json::from_str::<Value>(body(3)).ok().and_then(|v| v["version"].as_str().map(clean)).unwrap_or_default();
    let t = table(body(4));
    if let Some(n) = t.get("MANDT").and_then(|m| m.iter().position(|x| *x == s.client)) {
        let get = |c: &str| t.get(c).and_then(|v| v.get(n)).cloned().unwrap_or_default();
        i.client_adi = clean(&get("MTEXT"));
        i.rol = clean(&get("CCCATEGORY"));
        i.rol_metni = role(&i.rol).into();
        i.degisiklik = change_text(&get("CCCORACTIV"), &get("CCNOCLIIND"));
    }
    i.diller = table(body(5)).remove("SPRAS").unwrap_or_default().iter().map(|l| language(l)).filter(|l| !l.is_empty()).collect();
    i.diller.sort();
    for (ad, v) in [("SID", &i.sid), ("ABAP sürümü", &i.release), ("SAPUI5 sürümü", &i.ui5), ("veritabanı", &i.veritabani), ("client rolü", &i.rol_metni)] {
        if v.is_empty() {
            i.eksik.push(ad.into());
        }
    }
    i
}

fn fetch(s: &System) -> Result<Info, String> {
    if s.client.len() != 3 || !s.client.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{}: client tanımlı değil.", s.name));
    }
    if s.launcher == musteri::RFC {
        return rfc_info(s, rfc::tools::system_info(&uygulama::rfc_client(s)?));
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!("sap-kokpit-bilgi-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&tmp).map_err(|e| format!("Geçici klasör oluşturulamadı: {e}"))?;
    let sql = "/sap/bc/adt/datapreview/freestyle?rowNumber=50";
    let t000 = format!("SELECT mandt, mtext, cccategory, cccoractiv, ccnocliind FROM t000 WHERE mandt = '{}'", s.client);
    let mut items: Vec<(&str, Option<&str>)> = PATHS.iter().map(|p| (*p, None)).collect();
    items.extend([(sql, Some(t000.as_str())), (sql, Some("SELECT spras FROM t002c WHERE lainst = 'X'"))]);
    let r = uygulama::connect(s).and_then(|c| c.read_all(&items, &tmp));
    let _ = fs::remove_dir_all(&tmp);
    let i = parse(s, &r?);
    if i.sid.is_empty() && i.release.is_empty() {
        return Err(EMPTY.into());
    }
    Ok(i)
}

// ---------- Kurallar ----------

/// Sürüme göre kullanılabilecek dil özellikleri.
fn syntax(release: &str) -> &'static str {
    match release.parse::<u32>().unwrap_or(0) {
        0 => "",
        1..=739 => "eski söz dizimi: `DATA(...)`, `NEW`, `VALUE` kullanılamaz; RAP ve ABAP Cloud yok",
        740..=749 => "7.40 söz dizimi var; RAP ve ABAP Cloud yok",
        750..=753 => "7.50 söz dizimi ve CDS var; RAP ve ABAP Cloud yok",
        754..=756 => "modern söz dizimi, CDS ve RAP var; ABAP Cloud yok",
        _ => "modern söz dizimi, CDS, RAP ve ABAP Cloud var",
    }
}

/// Satır etiketleri bilerek "SID", "ADT URL" gibi yalın yazılmaz: sap-adt sunucusu o etiketleri bağlantı tablosunda arar.
fn block(systems: &[(&str, &Info)]) -> String {
    let or = |s: &str| if s.is_empty() { "okunamadı".to_string() } else { s.to_string() };
    let sp = |i: &Info| if i.sp.is_empty() { or(&i.release) } else { format!("{} SP {}", i.release, i.sp) };
    let mut t = format!("{START}\n## SAP sistem özellikleri\n\nDeğerler SAP'den okunmuştur. Söz dizimi, API ve UI5 kontrolü seçilirken bağlanılan sistemin buradaki sürümü esas alınır; o sürümde olmayan özellik kullanılmaz.\n\n\
        | Bağlantı | SID / client | Ürün | ABAP sürümü | SAPUI5 | Veritabanı | Yüklü diller |\n|---|---|---|---|---|---|---|\n");
    for (name, i) in systems {
        t += &format!("| `{name}` | {} / {} | {} | {} | {} | {} | {} |\n", or(&i.sid), i.client, or(&i.urun), sp(i), or(&i.ui5), or(&i.veritabani), or(&i.diller.join(", ")));
    }
    t += "\n";
    for (name, i) in systems {
        let role = if i.rol_metni.is_empty() { String::new() } else { format!("client rolü {}", i.rol_metni) };
        let parts: Vec<&str> = [syntax(&i.release), &role, &i.degisiklik].into_iter().filter(|x| !x.is_empty()).collect();
        if !parts.is_empty() {
            t += &format!("- `{name}`: {}.\n", parts.join("; "));
        }
        if i.rol == "P" {
            t += &format!("- `{name}` canlı sistemdir: yazılmaz, her bağlantıdan önce kullanıcıya sorulur.\n");
        }
    }
    t + END
}

/// Bölümün metindeki yeri. Bitiş işareti silinmişse kullanıcının metni ezilmesin diye bulunamadı sayılır.
pub fn find_block(t: &str) -> Option<(usize, usize)> {
    let a = t.find(START_KEY)?;
    let b = t[a..].find(END)? + a + END.len();
    Some((a, b))
}

/// Kurallar, Kokpit'in sistemden okuyup yazdığı bölüm olmadan.
pub fn without_block(t: &str) -> String {
    find_block(t).map_or(t.to_string(), |(a, b)| format!("{}{}", &t[..a], &t[b..]))
}

fn put_block(t: &str, new: Option<&str>) -> String {
    if new.is_none() && find_block(t).is_none() {
        return t.into();
    }
    let crlf = t.contains("\r\n");
    let t = t.replace("\r\n", "\n");
    let out = match (find_block(&t), new) {
        (Some((a, b)), Some(n)) => format!("{}{n}{}", &t[..a], &t[b..]),
        (Some((a, b)), None) => format!("{}\n{}", t[..a].trim_end(), t[b..].trim_start_matches('\n')),
        (None, Some(n)) if t.trim().is_empty() => format!("{n}\n"),
        (None, Some(n)) => format!("{}\n\n{n}\n", t.trim_end()),
        (None, None) => t,
    };
    if crlf { out.replace('\n', "\r\n") } else { out }
}

/// Claude'un okuduğu dosya: CLAUDE.md AGENTS.md'yi içeri alıyorsa ortak dosya odur.
fn rules_file(dir: &Path) -> &'static str {
    let claude = dosya::read_text(&dir.join("CLAUDE.md"));
    let imports = claude.as_deref().is_some_and(|t| t.lines().any(|l| l.trim() == "@AGENTS.md"));
    if dir.join("AGENTS.md").is_file() && (imports || claude.is_none()) { "AGENTS.md" } else { "CLAUDE.md" }
}

/// Kurallardaki bölümü kayıtlı bilgilerle yeniler. Yazılan dosyanın adını döner; değişiklik yoksa None.
pub fn sync(mcp: &Path, kokpit: &Path, id: &str) -> Result<Option<String>, String> {
    let c = musteri::find(mcp, id)?;
    let dir = mcp.join(id);
    let list: Vec<(&str, &Info)> = c.systems.iter().filter_map(|s| Some((s.name.as_str(), s.bilgi.as_ref()?))).collect();
    let new = (!list.is_empty()).then(|| block(&list));
    let name = rules_file(&dir);
    let file = dir.join(name);
    let old = fs::read_to_string(&file).ok();
    if old.is_none() && file.exists() {
        return Err(format!("{name} okunamadı."));
    }
    let before = old.clone().unwrap_or_else(|| format!("# {id}\n"));
    let after = put_block(&before, new.as_deref());
    if name == "AGENTS.md" {
        // Bölüm eskiden CLAUDE.md'deydi; iki yerde iki ayrı değer kalmasın.
        let claude = dir.join("CLAUDE.md");
        if let Some(t) = dosya::read_text(&claude).filter(|t| find_block(t).is_some()) {
            dosya::backup(kokpit, id, &claude)?;
            dosya::write_safe(&claude, &put_block(&t, None)).map_err(|e| format!("CLAUDE.md yazılamadı: {e}"))?;
        }
    }
    if after == before {
        return Ok(None);
    }
    if old.is_some() {
        dosya::backup(kokpit, id, &file)?;
    }
    dosya::write_safe(&file, &after).map_err(|e| format!("{name} yazılamadı: {e}"))?;
    Ok(Some(name.into()))
}

#[derive(Serialize)]
pub struct Done {
    pub bilgi: Info,
    /// Güncellenen kural dosyası; zaten günceldiyse yok.
    pub dosya: Option<String>,
}

/// SAP'den okur, saklar ve kurallara yazar. Canlı sistemin onayını çağıran alır.
pub fn read(mcp: &Path, kokpit: &Path, id: &str, s: &System) -> Result<Done, String> {
    read_with(mcp, kokpit, id, s, fetch)
}

fn read_with(mcp: &Path, kokpit: &Path, id: &str, s: &System, fetch: impl Fn(&System) -> Result<Info, String>) -> Result<Done, String> {
    let dir = mcp.join(id);
    let k = key(&s.url, &s.client);
    let r = fetch(s);
    let mut store = load(&dir);
    store.reddedilen.retain(|x| *x != k);
    let mut info = match r {
        Ok(i) => i,
        Err(e) => {
            if e == uygulama::LOGIN_REJECTED {
                store.reddedilen.push(k);
                save(&dir, &store)?;
            }
            return Err(e);
        }
    };
    info.zaman = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    store.sistemler.retain(|i| key(&i.url, &i.client) != k);
    store.sistemler.push(info.clone());
    save(&dir, &store)?;
    let dosya = sync(mcp, kokpit, id).map_err(|e| format!("Bilgiler okundu ama kurallara yazılamadı: {e}"))?;
    Ok(Done { bilgi: info, dosya })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn rfc_bilgisi() {
        let s = System { launcher: musteri::RFC.into(), ..musteri::tests::baglanti("http://dev.ornek.local:8000", "100", "x") };
        let c = |a: &str, r: &str, sp: &str| (a.to_string(), r.to_string(), sp.to_string());
        let si = rfc::tools::SystemInfo { sid: "abc".into(), database: "ORACLE".into(), kernel: "720".into(), components: vec![c("SAP_BASIS", "700", "0025"), c("SAP_APPL", "600", "0018"), c("BI_CONT", "703", "0001")] };
        let i = rfc_info(&s, Ok(si)).unwrap();
        assert_eq!((i.url.as_str(), i.client.as_str(), i.sid.as_str()), ("http://dev.ornek.local:8000", "100", "ABC"));
        assert_eq!((i.release.as_str(), i.sp.as_str(), i.urun.as_str()), ("700", "25", "ECC (SAP_APPL 600 SP 18)"));
        assert_eq!((i.veritabani.as_str(), i.kernel.as_str(), i.bilesenler.len()), ("ORACLE", "720", 2));
        assert!(i.eksik.is_empty(), "{:?}", i.eksik);
        // Reddedilen giriş, kendiliğinden yeniden denenmesin diye aynı iletiyle döner.
        let e = |code: &str| rfc_info(&s, Err(rfc::SapError { code: code.into(), message: "m".into() })).unwrap_err();
        assert!(uygulama::LOGIN_REJECTED.contains("client")); // yanlış client da aynı yanıtı verir
        assert_eq!((e(rfc::AUTH).as_str(), e("NETWORK").as_str()), (uygulama::LOGIN_REJECTED, "m"));
        let bos = rfc::tools::SystemInfo { sid: String::new(), database: String::new(), kernel: String::new(), components: vec![] };
        assert!(rfc_info(&s, Ok(bos)).is_err());
    }

    const MCP: &str = r#"{"mcpServers":{
        "SAP-Dev":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:_Yok:Dev","vsp.exe","--url","https://dev:443","--client","200","--expect","ABC.200"]},
        "SAP-Test":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:_Yok:Test","vsp.exe","--url","https://qas","--client","100"]}}}"#;

    fn yanitlar(rol: &str) -> Vec<(u16, String)> {
        let e = |l: &[(&str, &str)]| format!("<?xml version=\"1.0\"?><atom:feed xmlns:atom=\"http://www.w3.org/2005/Atom\"><atom:title>Liste</atom:title>{}</atom:feed>",
            l.iter().map(|(i, t)| format!("<atom:entry><atom:id>{i}</atom:id><atom:title>{t}</atom:title></atom:entry>")).collect::<String>());
        let t = |l: &[(&str, &str)]| format!("<d:tableData xmlns:d=\"x\">{}</d:tableData>",
            l.iter().map(|(c, v)| format!("<d:columns><d:metadata d:name=\"{c}\" d:type=\"C\"/><d:dataSet>{v}</d:dataSet></d:columns>")).collect::<String>());
        vec![
            (200, r#"{"systemID":"ABC","userName":"GIZLI"}"#.into()),
            (200, e(&[("DBName", "ABC/00"), ("DBSystem", "HDB"), ("DBRelease", "2.00.079.08.1766434523"), ("KernelRelease", "793"), ("KernelPatchLevel", "415"), ("IPAddress", "10.0.0.1")])),
            (200, e(&[("S4CORE", "108;SAPK-1;0002;Core"), ("SAP_BASIS", "758;SAPK-2;0002;Basis"), ("IS-OIL", "808;x;0002;y")])),
            (200, r#"{"version":"1.120.39"}"#.into()),
            (200, t(&[("MANDT", "<d:data>200</d:data>"), ("MTEXT", "<d:data>Dev | `x`</d:data>"), ("CCCATEGORY", &format!("<d:data>{rol}</d:data>")), ("CCCORACTIV", "<d:data>1</d:data>"), ("CCNOCLIIND", "<d:data/>")])),
            (200, t(&[("SPRAS", "<d:data>T</d:data><d:data>E</d:data>")])),
        ]
    }

    fn kur(d: &Gecici) -> (PathBuf, PathBuf) {
        let a = d.0.join("A");
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join(".mcp.json"), MCP).unwrap();
        fs::write(a.join("a.code-workspace"), r#"{"folders":[]}"#).unwrap();
        (d.0.join("_kokpit"), a)
    }

    fn sis(d: &Gecici, n: &str) -> System {
        musteri::find_system(&musteri::find(&d.0, "A").unwrap(), n).unwrap()
    }

    #[test]
    fn yanitlar_cozulur() {
        let d = Gecici::new("bilgi-coz");
        kur(&d);
        let i = parse(&sis(&d, "SAP-Dev"), &yanitlar("C"));
        assert_eq!((i.sid.as_str(), i.urun.as_str(), i.release.as_str(), i.sp.as_str()), ("ABC", "S/4HANA 2023 SP 2", "758", "2"));
        assert_eq!((i.ui5.as_str(), i.veritabani.as_str(), i.kernel.as_str()), ("1.120.39", "HANA 2.00.079", "793 PL 415"));
        assert_eq!((i.client_adi.as_str(), i.rol_metni.as_str(), i.diller.join(",")), ("Dev x", "Customizing", "EN,TR".into()));
        assert!(i.degisiklik.contains("request'e kaydedilir; program ve") && i.eksik.is_empty() && i.bilesenler.len() == 2);
        // Kullanıcı adı ve IP saklanmaz.
        let t = serde_json::to_string(&i).unwrap();
        assert!(!t.contains("GIZLI") && !t.contains("10.0.0.1"));
        // Yetki yoksa eksikler söylenir, SID yedek yoldan bulunur.
        let mut r = yanitlar("C");
        r[0].0 = 404;
        r[4].0 = 403;
        let i = parse(&sis(&d, "SAP-Dev"), &r);
        assert_eq!((i.sid.as_str(), i.eksik.join(",")), ("ABC", "client rolü".into()));
    }

    #[test]
    fn kurallara_yazilir_ve_yenilenir() {
        let d = Gecici::new("bilgi-kural");
        let (k, a) = kur(&d);
        fs::write(a.join("CLAUDE.md"), "# A\r\n\r\nbenim kuralım\r\n").unwrap();
        let oku = |f: &str| fs::read_to_string(a.join(f)).unwrap();
        let getir = |s: &System| Ok(parse(s, &yanitlar("C")));
        let r = read_with(&d.0, &k, "A", &sis(&d, "SAP-Dev"), getir).unwrap();
        assert_eq!(r.dosya.as_deref(), Some("CLAUDE.md"));
        let t = oku("CLAUDE.md");
        assert!(t.starts_with("# A\r\n\r\nbenim kuralım\r\n") && t.contains("| `SAP-Dev` | ABC / 200 | S/4HANA 2023 SP 2 | 758 SP 2 | 1.120.39 | HANA 2.00.079 | EN, TR |"), "{t}");
        assert!(!t.replace("\r\n", "").contains('\n') && !t.contains("SAP-Test"));
        assert_eq!(cell(&t, "SID"), "", "sunucunun aradığı etiketle çakışmaz");
        // Aynı bilgi yeniden okununca dosya değişmez; kullanıcının sonradan yazdığı kalır.
        assert!(read_with(&d.0, &k, "A", &sis(&d, "SAP-Dev"), getir).unwrap().dosya.is_none());
        fs::write(a.join("CLAUDE.md"), t + "sonraki not\r\n").unwrap();
        // Test client'ı 100: yanıtta 200 var, client bilgisi boş kalır ama sistem yazılır.
        read_with(&d.0, &k, "A", &sis(&d, "SAP-Test"), getir).unwrap();
        let t = oku("CLAUDE.md");
        assert!(t.contains("| `SAP-Test` | ABC / 100 |") && t.ends_with("sonraki not\r\n") && t.matches(START_KEY).count() == 1);
        assert_eq!(dosya::backups(&k.join("yedek").join("A")).len(), 2);

        // Client değişince eski bilgi o bağlantıda geçersizdir.
        fs::write(a.join(".mcp.json"), MCP.replace("\"200\"", "\"300\"")).unwrap();
        assert!(sis(&d, "SAP-Dev").bilgi.is_none());
        sync(&d.0, &k, "A").unwrap();
        assert!(!oku("CLAUDE.md").contains("| `SAP-Dev` |"));
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{}}"#).unwrap();
        sync(&d.0, &k, "A").unwrap();
        assert_eq!(oku("CLAUDE.md"), "# A\r\n\r\nbenim kuralım\r\nsonraki not\r\n");
    }

    #[test]
    fn agents_iceri_aliniyorsa_oraya_yazilir_ve_celiski_bildirilir() {
        let d = Gecici::new("bilgi-agents");
        let (k, a) = kur(&d);
        fs::write(a.join("CLAUDE.md"), "@AGENTS.md\n").unwrap();
        fs::write(a.join("AGENTS.md"), "| ABAP release (SAP_BASIS) | 756 |\n| ADT URL | https://dev |\n| Client / dil | 200 / TR |\n| SID | <sid> |\n").unwrap();
        let r = read_with(&d.0, &k, "A", &sis(&d, "SAP-Dev"), |s| Ok(parse(s, &yanitlar("P")))).unwrap();
        assert_eq!(r.dosya.as_deref(), Some("AGENTS.md"));
        let p = musteri::find(&d.0, "A").unwrap().problems;
        assert!(p.len() == 2 && p[0].contains("canlı (üretim)") && p[1].contains("release 756 yazıyor, SAP-Dev sisteminde 758"), "{p:?}");
        assert_eq!(fs::read_to_string(a.join("CLAUDE.md")).unwrap(), "@AGENTS.md\n");
    }

    #[test]
    fn reddedilen_giris_sifre_degisene_kadar_hatirlanir() {
        let d = Gecici::new("bilgi-red");
        let (k, a) = kur(&d);
        let r = |e: &'static str| read_with(&d.0, &k, "A", &sis(&d, "SAP-Dev"), move |_| Err(e.into())).err().unwrap();
        r("VPN yok");
        assert!(!sis(&d, "SAP-Dev").giris_red);
        r(uygulama::LOGIN_REJECTED);
        assert!(sis(&d, "SAP-Dev").giris_red && !sis(&d, "SAP-Test").giris_red);
        set_rejected(&a, &sis(&d, "SAP-Dev"), false);
        assert!(!sis(&d, "SAP-Dev").giris_red && !a.join("CLAUDE.md").exists());
    }

    #[test]
    fn bolum_paylasilmaz_ve_araya_satir_girmez() {
        let own = "# A\n\n## Sistem\n- bir\n";
        let t = put_block(own, Some(&block(&[("SAP-Dev", &Info { sid: "ABC".into(), ..Info::default() })])));
        assert!(!without_block(&t).contains("SAP-Dev") && without_block(&t).contains("- bir"));
        // "Sistem" bölümüne eklenen satır işaretli bölümün içine düşerse yenilemede silinirdi.
        let t = crate::sistem::insert_rule(&t, "- iki");
        assert!(put_block(&t, None).contains("- bir\n- iki"), "{t}");
    }

    #[test]
    fn bitis_isareti_yoksa_metin_ezilmez() {
        let t = format!("bir\n{START}\nyarım\nkullanıcı metni\n");
        assert!(put_block(&t, Some("YENİ")).contains("kullanıcı metni"));
        assert!(syntax("731").contains("eski") && syntax("740").contains("7.40") && syntax("755").contains("RAP var") && syntax("816").contains("ABAP Cloud var"));
    }
}
