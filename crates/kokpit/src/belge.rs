//! Müşterinin doküman arşivi: `docs` altındaki md dosyaları ve uygulama kartları.
//!
//! Dosyalar düz md kalır; Kokpit yalnızca listeler, arar ve gösterir. Yazılan tek yer `docs\notlar` klasörüdür.

use crate::dosya;
use serde::Serialize;
use std::fs;
use std::path::Path;

const NOTES: &str = "docs/notlar/";
/// sap-adt'nin yazdığı nesne sayfaları ve bunların önceki hâlleri.
const OBJECTS: &str = "docs/nesne/";
const HISTORY: &str = "docs/nesne/gecmis/";
const APPS: &str = ".ai-state/apps/";
const MAX_FILES: usize = 3000;
const MAX_SIZE: u64 = 4 * 1024 * 1024;

/// İş dosyasındaki `## <NESNE> (<tür>)` bölümü.
#[derive(Serialize, Debug, PartialEq)]
pub struct Section {
    pub ad: String,
    /// Nesne tipi; değerler `group` içinde.
    pub grup: &'static str,
    /// Bilinmiyorsa boş.
    pub paket: String,
    pub baslik: String,
    /// Bölümün satırları: [ilk, son), 0'dan başlar.
    pub ilk: usize,
    pub son: usize,
    /// Kodun INCLUDE ettiği programlar, koddaki sırayla.
    pub include: Vec<String>,
    /// Fonksiyon modülünün grubu; bilinmiyorsa boş.
    pub ust: String,
    /// Kodda `CLASS … DEFINITION/IMPLEMENTATION` varsa: bu nesnenin kendisi mi (global sınıf), yoksa yerel sınıf mı.
    pub sinif: Option<bool>,
}

#[derive(Serialize, Debug)]
pub struct Doc {
    /// Müşteri klasörüne göre yol, `/` ile.
    pub yol: String,
    /// is | konu | not | uygulama | nesne (arşivdeki son hâl) | gecmis (önceki hâl)
    pub tur: &'static str,
    /// Konu klasörü (ör. "sd"); doğrudan `docs` altındaysa boş.
    pub konu: String,
    pub baslik: String,
    /// YYYY-MM-DD; dosya adında yoksa boş.
    pub tarih: String,
    pub modul: String,
    pub request: String,
    /// Nesne sayfalarında: kayıt saati, okunduğu sistem ve iş.
    pub saat: String,
    pub sistem: String,
    #[serde(rename = "is")]
    pub is_adi: String,
    pub nesneler: Vec<Section>,
}

#[derive(Serialize)]
pub struct Hit {
    pub yol: String,
    pub adet: usize,
    /// İlk eşleşen satır, kısaltılmış.
    pub metin: String,
}

/// md dosyalarının göreli yolları. Klasör bağlantıları izlenmez: müşteri klasörünün dışına çıkılmaz.
fn files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir.join(rel)) else { return };
        for e in entries.flatten() {
            let (Ok(t), Some(name)) = (e.file_type(), e.file_name().to_str().map(String::from)) else { continue };
            if out.len() >= MAX_FILES {
                return;
            }
            if t.is_dir() && depth < 6 && !name.starts_with('.') && name != "node_modules" {
                walk(dir, &format!("{rel}{name}/"), depth + 1, out);
            } else if t.is_file() && name.to_lowercase().ends_with(".md") && e.metadata().is_ok_and(|m| m.len() <= MAX_SIZE) {
                out.push(format!("{rel}{name}"));
            }
        }
    }
    let real = |p: &str| fs::symlink_metadata(dir.join(p)).is_ok_and(|m| m.is_dir());
    let mut out = vec![];
    if real("docs") {
        walk(dir, "docs/", 0, &mut out);
    }
    if real(".ai-state") && real(".ai-state/apps") {
        walk(dir, APPS, 6, &mut out);
    }
    out
}

/// Nesne tipi. Önce türün ilk parçasına bakılır: "Include, lokal sınıf" bir include'dur.
fn group(kind: &str, name: &str) -> &'static str {
    fn of(k: &str) -> &'static str {
        let has = |l: &[&str]| l.iter().any(|x| k.contains(x));
        if has(&["mesaj", "msag"]) {
            "Mesaj sınıfı"
        } else if has(&["enhancement", "enho", "enhs", "badi"]) {
            "Enhancement"
        } else if has(&["cds", "ddls", "dcls", "ddlx", "bdef", "behavior", "srvd", "srvb", "service def", "service bind"]) {
            "CDS"
        } else if has(&["veri öğesi", "dtel", "domain", "doma", "arama yardımı", "shlp", "tablo tipi", "ttyp"]) {
            "Sözlük"
        } else if has(&["yapı", "stru", "tabl/ds"]) {
            "Yapı"
        } else if has(&["tablo", "tabl"]) {
            "Tablo"
        } else if has(&["fonksiyon grubu", "function group", "fugr"]) && !has(&["mod", "fugr/ff"]) {
            if k.contains("fugr/i") { "Include" } else { "Fonksiyon grubu" }
        } else if has(&["fonksiyon", "func", "fugr"]) || k.trim() == "fm" {
            "Fonksiyon"
        } else if has(&["sınıf", "clas", "metot"]) {
            "Sınıf"
        } else if has(&["interface", "arayüz", "intf"]) {
            "Interface"
        } else if has(&["include"]) {
            "Include"
        } else if has(&["program", "rapor", "prog", "reps"]) {
            "Program"
        } else {
            "Diğer"
        }
    }
    let k = kind.to_lowercase();
    if k.contains("ui5") || [".js", ".ts", ".xml", ".json", ".properties", ".css"].iter().any(|x| name.to_lowercase().ends_with(x)) {
        return "UI5";
    }
    let first = match of(k.split([',', ';', ')']).next().unwrap_or("")) {
        "Diğer" => of(&k),
        g => g,
    };
    if first == "Program" && (k.contains("include") || k.contains("prog/i")) { "Include" } else { first }
}

/// Tablo hücresindeki paket adı; "—" veya "doğrulanmadı" gibi değerlerde boş.
fn package(cell: &str) -> String {
    let p = cell.trim_matches('`').split_whitespace().next().unwrap_or("").trim_matches('`');
    let ok = p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_/$".contains(c)) && p.chars().any(|c| c.is_ascii_uppercase());
    if ok { p.into() } else { String::new() }
}

/// "Nesneler" tablosundaki satır: nesne adı, türü ve paketi.
struct Row {
    ad: String,
    kind: String,
    paket: String,
}

/// `## ZCL_X (Sınıf, ana)` başlığındaki nesne; nesne başlığı değilse None.
fn object(title: &str) -> Option<(String, &'static str)> {
    let t = title.replace('`', "");
    let name = t.split_whitespace().next()?.trim_end_matches([':', ',']);
    let kind = t.split_once('(').map_or("", |(_, k)| k);
    // LZFGTOP, SAPLZFG ve MV45AFZZ'nin adında "_" yoktur, Z ile de başlamaz.
    let known = ["LZ", "LY", "SAPLZ", "SAPLY", "SAPMZ", "SAPMY"].iter().any(|p| name.starts_with(p)) || group(kind, name) == "Include";
    let abap = name.len() > 2 && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_/".contains(c)) && (known || name.contains('_') || name.starts_with(['Z', 'Y']));
    let file = !kind.is_empty() && name.contains('.') && !name.ends_with('.') && !name.starts_with(|c: char| c.is_ascii_digit());
    (abap || file).then(|| (name.to_string(), group(kind, name)))
}

/// Satırdaki `INCLUDE ad.` veya `INCLUDE: a, b.` adları. `chain`: önceki satırdaki zincir sürüyor.
/// `INCLUDE STRUCTURE` ve `INCLUDE TYPE` program değil, yapı ekler.
fn includes(line: &str, chain: &mut bool, out: &mut Vec<String>) {
    if line.starts_with('*') {
        return;
    }
    let code = line.split('"').next().unwrap_or("").trim().to_uppercase();
    let rest = if *chain {
        code.as_str()
    } else {
        match code.strip_prefix("INCLUDE") {
            Some(r) if r.starts_with(|c: char| c.is_whitespace() || c == ':') => r.trim_start(),
            _ => return,
        }
    };
    let (rest, many) = rest.strip_prefix(':').map_or((rest, *chain), |r| (r, true));
    let (list, end) = rest.split_once('.').map_or((rest, false), |(l, _)| (l, true));
    for part in list.split(',') {
        let mut words = part.split_whitespace();
        let Some(name) = words.next() else { continue };
        let structure = matches!(name, "STRUCTURE" | "TYPE") && words.next().is_some();
        if !structure && !out.iter().any(|x| x == name) {
            out.push(name.into());
        }
    }
    *chain = many && !end;
}

/// `ZF_X (Fonksiyon modülü, grup ZFG)` başlığındaki grup.
fn function_group(title: &str) -> String {
    let mut words = title.split(|c: char| c.is_whitespace() || "(),:;".contains(c)).filter(|w| !w.is_empty()).skip(1);
    let found = words.any(|w| matches!(w.to_lowercase().as_str(), "grup" | "grubu" | "group" | "fugr")).then(|| words.next()).flatten();
    found.map(package).unwrap_or_default()
}

/// Satır `CLASS x DEFINITION` veya `IMPLEMENTATION` ise x, bu nesne mi?
fn class_line(line: &str, name: &str) -> Option<bool> {
    let up = line.to_uppercase();
    let mut w = up.split_whitespace();
    if w.next() != Some("CLASS") {
        return None;
    }
    let class = w.next()?;
    let kind = w.next()?.trim_end_matches('.');
    matches!(kind, "DEFINITION" | "IMPLEMENTATION").then_some(class == name)
}

fn is_date(s: &str) -> bool {
    s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

fn parse(yol: &str, text: &str) -> Doc {
    let name = yol.rsplit('/').next().unwrap_or(yol);
    let stem = &name[..name.len() - 3];
    let mut tarih = stem.get(..10).filter(|d| is_date(d)).unwrap_or("").to_string();
    let rest = yol.strip_prefix("docs/").unwrap_or("");
    let konu = rest.split_once('/').map_or("", |(k, _)| k).to_string();
    let tur = if yol.starts_with(HISTORY) { "gecmis" } else if yol.starts_with(OBJECTS) { "nesne" } else if yol.starts_with(NOTES) { "not" } else if yol.starts_with(APPS) { "uygulama" } else if konu == "kod" { "is" } else { "konu" };
    let [mut baslik, mut modul, mut request, mut saat, mut sistem, mut is_adi] = [const { String::new() }; 6];
    let mut list: Vec<Section> = vec![];
    let mut doc_package = String::new();
    // Nesne tablosu: Tür ve Paket sütunlarının yeri ile satırları.
    let mut cols: Option<(Option<usize>, usize)> = None;
    let mut rows: Vec<Row> = vec![];
    let (mut fence, mut open, mut n, mut chain) = (0, false, 0, false);
    for (i, l) in text.lines().enumerate() {
        n = i + 1;
        // Çit, en az açıldığı kadar ters tırnakla kapanır; kodun içindeki daha kısa çit başlık aramasını bozmaz.
        let ticks = l.bytes().take_while(|b| *b == b'`').count();
        if fence > 0 {
            if ticks >= fence && l.trim_end().len() == ticks {
                fence = 0;
            } else if open {
                let s = list.last_mut().unwrap();
                includes(l, &mut chain, &mut s.include);
                if let Some(own) = class_line(l, &s.ad) {
                    s.sinif = Some(own || s.sinif == Some(true));
                }
            }
            continue;
        }
        if ticks >= 3 {
            (fence, chain) = (ticks, false);
            continue;
        }
        let line = l.trim();
        if line.starts_with('|') {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            if cells[0] == "Nesne" {
                let at = |h: &str| cells.iter().position(|c| *c == h);
                cols = at("Paket").map(|p| (at("Tür"), p));
            } else if let Some((kind, p)) = cols {
                let cell = |i: usize| cells.get(i).copied().unwrap_or("");
                if let Some(ad) = cells[0].trim_start_matches('`').split([' ', '`']).next().filter(|a| !a.is_empty()) {
                    rows.push(Row { ad: ad.into(), kind: kind.map_or("", cell).into(), paket: package(cell(p)) });
                }
            }
        } else {
            cols = None;
        }
        if let Some(t) = l.strip_prefix("# ").filter(|_| baslik.is_empty()) {
            baslik = t.trim().to_string();
        }
        if let Some(t) = l.strip_prefix("## ") {
            if open {
                list.last_mut().unwrap().son = i;
            }
            let o = object(t.trim());
            open = o.is_some();
            if let Some((ad, grup)) = o {
                let baslik = t.trim().replace('`', "");
                let ust = if grup == "Fonksiyon" { function_group(&baslik) } else { String::new() };
                list.push(Section { ad, grup, paket: String::new(), baslik, ilk: i, son: 0, include: vec![], ust, sinif: None });
            }
        }
        if list.is_empty() {
            let mut c = l.trim().trim_matches('|').split('|').map(str::trim);
            match (c.next(), c.next(), c.next()) {
                (Some("Modül"), Some(v), None) => modul = v.into(),
                (Some("Paket"), Some(v), None) => doc_package = package(v),
                (Some("Request"), Some(v), None) => request = v.into(),
                (Some("Sistem"), Some(v), None) => sistem = v.into(),
                (Some("İş"), Some(v), None) => is_adi = v.replace('\\', ""),
                // 27.12.2026 10:57
                (Some("Kayıt"), Some(v), None) if tur == "nesne" || tur == "gecmis" => {
                    if let (Some(g), Some(a), Some(y), Some(s)) = (v.get(..2), v.get(3..5), v.get(6..10), v.get(11..)) {
                        (tarih, saat) = (format!("{y}-{a}-{g}"), s.into());
                    }
                }
                _ => {}
            }
        }
    }
    if open {
        list.last_mut().unwrap().son = n;
    }
    for s in &mut list {
        // UI5 dosyaları tabloda yoluyla, başlıkta yalnızca adıyla geçer.
        let of_section = |r: &&Row| r.ad == s.ad || (s.grup == "UI5" && r.ad.rsplit('/').next() == Some(&s.ad));
        let row = rows.iter().find(of_section);
        s.paket = row.map(|r| r.paket.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| doc_package.clone());
        if let ("Diğer", Some(r)) = (s.grup, row) {
            s.grup = group(&r.kind, &r.ad);
        }
    }
    if baslik.is_empty() {
        baslik = stem.get(11..).filter(|_| !tarih.is_empty()).unwrap_or(stem).replace(['-', '_'], " ");
    }
    Doc { yol: yol.into(), tur, konu, baslik, tarih, modul, request, saat, sistem, is_adi, nesneler: list }
}

/// Belgeler; tarihi yeni olan önce, sonra ada göre.
pub fn list(dir: &Path) -> Vec<Doc> {
    let mut l: Vec<Doc> = files(dir).iter().filter_map(|y| Some(parse(y, &dosya::read_text(&dir.join(y))?))).collect();
    l.sort_by(|a, b| (&b.tarih, &b.saat).cmp(&(&a.tarih, &a.saat)).then_with(|| a.yol.to_lowercase().cmp(&b.yol.to_lowercase())));
    l
}

/// Yol yalnızca listede varsa kullanılır; böylece müşteri klasörünün dışındaki veya md olmayan dosya açılamaz.
pub fn check(dir: &Path, yol: &str) -> Result<(), String> {
    files(dir).iter().any(|y| y == yol).then_some(()).ok_or_else(|| "Belge bulunamadı; Yenile'ye basın.".into())
}

pub fn read(dir: &Path, yol: &str) -> Result<String, String> {
    check(dir, yol)?;
    dosya::read_text(&dir.join(yol)).ok_or_else(|| "Belge okunamadı (UTF-8 değil).".into())
}

/// Aramada büyük/küçük harf ve I, İ, ı, i farkı yok sayılır.
fn fold(s: &str) -> String {
    s.chars().flat_map(|c| if "İIı".contains(c) { 'i'.to_lowercase() } else { c.to_lowercase() }).collect()
}

/// Belgelerin içinde (kod dahil) arar. Boşlukla ayrılan kelimelerin hepsi belgede geçmelidir.
pub fn search(dir: &Path, q: &str) -> Vec<Hit> {
    let q = fold(q);
    let words: Vec<&str> = q.split_whitespace().collect();
    if q.trim().chars().count() < 2 {
        return vec![];
    }
    files(dir).into_iter().filter(|y| !y.starts_with(HISTORY)).filter_map(|yol| {
        let text = dosya::read_text(&dir.join(&yol))?;
        let all = fold(&format!("{yol}\n{text}"));
        if !words.iter().all(|w| all.contains(w)) {
            return None;
        }
        let lines: Vec<&str> = text.lines().filter(|l| { let l = fold(l); words.iter().any(|w| l.contains(w)) }).collect();
        let best = lines.iter().find(|l| { let l = fold(l); words.iter().all(|w| l.contains(w)) }).or(lines.first());
        Some(Hit { yol, adet: lines.len(), metin: best.map_or(String::new(), |l| l.trim().chars().take(140).collect()) })
    }).collect()
}

fn slug(title: &str) -> String {
    let t: String = fold(title).chars().map(|c| match c {
        'ç' => 'c', 'ğ' => 'g', 'ö' => 'o', 'ş' => 's', 'ü' => 'u',
        c if c.is_ascii_alphanumeric() || c == '_' => c,
        _ => '-',
    }).collect();
    let t = t.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    t.chars().take(60).collect::<String>().trim_end_matches('-').to_string()
}

/// Notu kaydeder. `yol` boşsa başlıktan yeni dosya açılır; doluysa `eski`, düzenlemeye başlanan metindir:
/// dosya bu sırada değiştiyse yazılmaz.
pub fn save_note(dir: &Path, yol: &str, eski: &str, baslik: &str, metin: &str) -> Result<String, String> {
    let baslik = baslik.split_whitespace().collect::<Vec<_>>().join(" ");
    if baslik.is_empty() {
        return Err("Başlık boş olamaz.".into());
    }
    let text = format!("# {baslik}\n\n{}\n", metin.replace("\r\n", "\n").trim());
    if !yol.is_empty() {
        if !yol.starts_with(NOTES) {
            return Err("Yalnızca notlar Kokpit'ten düzenlenir.".into());
        }
        if read(dir, yol)? != eski {
            return Err("Not bu sırada başka bir yerde değişti. Metninizi kopyalayın, vazgeçip yeniden açın.".into());
        }
        dosya::write_safe(&dir.join(yol), &text).map_err(|e| format!("Not yazılamadı: {e}"))?;
        return Ok(yol.into());
    }
    for p in ["docs", "docs/notlar"] {
        if fs::symlink_metadata(dir.join(p)).is_ok_and(|m| !m.is_dir()) {
            return Err(format!("{p} bir klasör bağlantısı; not buraya yazılmaz."));
        }
    }
    fs::create_dir_all(dir.join(NOTES)).map_err(|e| format!("Not klasörü oluşturulamadı: {e}"))?;
    // "not-" ön eki, Windows'un ayırdığı adları (con, nul) ve boş adı da geçerli kılar.
    let s = Some(slug(&baslik)).filter(|s| s.len() > 3).unwrap_or_else(|| format!("not-{}", slug(&baslik)));
    let yol = (1..).map(|n| if n == 1 { format!("{NOTES}{s}.md") } else { format!("{NOTES}{s}-{n}.md") })
        .find(|y| fs::symlink_metadata(dir.join(y)).is_err()).unwrap();
    dosya::write_safe(&dir.join(&yol), &text).map_err(|e| format!("Not yazılamadı: {e}"))?;
    Ok(yol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    const IS: &str = "# Teyit düzeltmesi\n\n| Alan | Değer |\n|---|---|\n| Modül | PP |\n| Request | ABCK900001 |\n\n## Nesneler\n\n| Nesne | Tür | Paket | Satır |\n|---|---|---|---|\n| ZCL_PP_TEYIT (metot KAYDET) | CLAS | ZPP | 3 |\n| `ZPP_T_LOG` | Tablo | — | 1 |\n\n\
        ## ZCL_PP_TEYIT - KAYDET (CLAS metot, public)\n\n```abap\n## ZSAHTE_X (Program)\n  DATA lv_isim TYPE string.\n```\n\n## `ZPP_T_LOG` (Tablo, DDIC)\nalan\n\n## Manuel adımlar / notlar\nyok\n";

    fn kur(ad: &str) -> Gecici {
        let d = Gecici::new(ad);
        for (y, t) in [("docs/kod/2026-01-02_teyit.md", IS), ("docs/kod/2026-03-04_yeni-is.md", "metin"), ("docs/pp/tasarim.md", "# Tasarım\nIŞIK"), (".ai-state/apps/uyg.md", "# uyg\n"), ("docs/kod/x.zip", "z"), ("CLAUDE.md", "# gizli")] {
            fs::create_dir_all(d.0.join(y).parent().unwrap()).unwrap();
            fs::write(d.0.join(y), t).unwrap();
        }
        d
    }

    #[test]
    fn belgeler_ve_nesneler_listelenir() {
        let d = kur("belge-liste");
        let l = list(&d.0);
        assert_eq!(l.iter().map(|x| (x.tur, x.baslik.as_str())).collect::<Vec<_>>(), [("is", "yeni is"), ("is", "Teyit düzeltmesi"), ("uygulama", "uyg"), ("konu", "Tasarım")]);
        let i = &l[1];
        assert_eq!((i.tarih.as_str(), i.modul.as_str(), i.request.as_str()), ("2026-01-02", "PP", "ABCK900001"));
        // Kod bloğunun içindeki "##" başlık sayılmaz; "Nesneler" ve "Manuel adımlar" nesne değildir.
        assert_eq!(i.nesneler.iter().map(|s| (s.ad.as_str(), s.grup, s.paket.as_str())).collect::<Vec<_>>(), [("ZCL_PP_TEYIT", "Sınıf", "ZPP"), ("ZPP_T_LOG", "Tablo", "")]);
        let s = &i.nesneler[1];
        let sec: Vec<_> = IS.lines().skip(s.ilk).take(s.son - s.ilk).collect();
        assert_eq!(sec, ["## `ZPP_T_LOG` (Tablo, DDIC)", "alan", ""]);
        assert!(list(&d.0.join("yok")).is_empty());
    }

    #[test]
    fn arsiv_sayfasi_ve_gecmisi() {
        let d = kur("belge-arsiv");
        let sayfa = |t: &str, kod: &str| format!("# ZCL_A\n\n| Alan | Değer |\n|---|---|\n| Paket | $TMP |\n| Sistem | SAP-Dev |\n| İş | Teyit |\n| Kayıt | {t} |\n\n## ZCL_A (Sınıf, tanım)\n\n````abap\n```\n## ZSAHTE_B (Program)\n````\n\n## ZCL_A - KAYDET (Metot)\n\n```abap\n{kod}\n```\n");
        for (y, t) in [("docs/nesne/sinif/ZCL_A.md", sayfa("05.02.2026 10:57", "yeni_kod")), ("docs/nesne/gecmis/sinif/ZCL_A/20260102-0905.md", sayfa("02.01.2026 09:05", "eski_kod"))] {
            fs::create_dir_all(d.0.join(y).parent().unwrap()).unwrap();
            fs::write(d.0.join(y), t).unwrap();
        }
        let l: Vec<_> = list(&d.0).into_iter().filter(|x| x.baslik == "ZCL_A").collect();
        assert_eq!(l.iter().map(|x| (x.tur, x.tarih.as_str(), x.saat.as_str())).collect::<Vec<_>>(), [("nesne", "2026-02-05", "10:57"), ("gecmis", "2026-01-02", "09:05")]);
        assert_eq!((l[0].sistem.as_str(), l[0].is_adi.as_str()), ("SAP-Dev", "Teyit"));
        assert_eq!(l[0].nesneler.iter().map(|s| s.baslik.as_str()).collect::<Vec<_>>(), ["ZCL_A (Sınıf, tanım)", "ZCL_A - KAYDET (Metot)"]);
        assert!(l.iter().all(|x| x.nesneler.iter().all(|s| s.paket == "$TMP")));
        assert!(search(&d.0, "eski_kod").is_empty() && search(&d.0, "yeni_kod").len() == 1);
        assert!(read(&d.0, "docs/nesne/gecmis/sinif/ZCL_A/20260102-0905.md").is_ok());
    }

    #[test]
    fn nesne_basliklari() {
        let g = |t: &str| object(t).map(|x| x.1);
        assert_eq!(g("ZPPF_X (Fonksiyon modülü, grup ZPP_FG)"), Some("Fonksiyon"));
        assert_eq!((g("ZPP_R_X_CLS (Include, lokal sınıf)"), g("ZPP_R_X_CLI (Program, include)"), g("ZCL_A (Test include — Local Test Classes)")), (Some("Include"), Some("Include"), Some("Sınıf")));
        assert_eq!((g("ZPP_FM1 (FM, ana)"), g("ZPP_S_A (DDIC yapı)"), g("ZPP_E (Enhancement implementation, ENHO)"), g("ZIF_A (Interface)")), (Some("Fonksiyon"), Some("Yapı"), Some("Enhancement"), Some("Interface")));
        assert_eq!(g("ZPP_R_X (Program, ana)"), Some("Program"));
        assert_eq!(g("Main.controller.js (UI5 controller) - değişen"), Some("UI5"));
        assert_eq!((g("ZPP_MSG (MSAG, mesaj 054)"), g("ZPP_MSG (Mesaj sınıfı)")), (Some("Mesaj sınıfı"), Some("Mesaj sınıfı")));
        assert_eq!((g("ZCL_A - ZIF_B~C (Metot)"), g("ZPP_D (Veri öğesi)"), g("ZPP_I (CDS)")), (Some("Sınıf"), Some("Sözlük"), Some("CDS")));
        assert_eq!((g("Amaç"), g("i18n (3 dosya)"), g("Değişiklik özeti"), g("SAP tarafı")), (None, None, None, None));
        assert_eq!((g("LZFGTOP (Include)"), g("MV45AFZZ (Include)"), g("API (REST)")), (Some("Include"), Some("Include"), None));
    }

    #[test]
    fn paket_nesne_tablosundan_okunur() {
        let t = "# İş\n\n| Nesne | Tür | Paket |\n|---|---|---|\n| webapp/controller/Main.controller.js | UI5 controller | ZPM |\n| ZPM_X | Program (PROG/P) | `ZPM_A` (yeni) |\n| ZPM_Y | Program | doğrulanmadı |\n\n\
            ## Main.controller.js (UI5 controller)\nx\n## ZPM_X\n| Alan | Tip |\n|---|---|\n| ZPM_Y | ZBASKA |\n## ZPM_Y (Program)\n";
        let d = parse("docs/kod/2026-01-02_x.md", t);
        assert_eq!(d.nesneler.iter().map(|s| (s.ad.as_str(), s.grup, s.paket.as_str())).collect::<Vec<_>>(), [("Main.controller.js", "UI5", "ZPM"), ("ZPM_X", "Program", "ZPM_A"), ("ZPM_Y", "Program", "")]);
    }

    #[test]
    fn include_adlari_koddan_okunur() {
        let kod = "REPORT zpp_x.\nINCLUDE zpp_x_top.  \" INCLUDE zyorum.\n* INCLUDE zeski.\n  include /abc/x_frm IF FOUND.\nINCLUDE: zpp_x_pbo,\n  \" ara\n  zpp_x_pai.\nINCLUDE zpp_x_top.\nINCLUDE STRUCTURE zpp_s.\nINCLUDE TYPE zpp_s AS a.\nINCLUDED = 1.\nzpp_y = 2.";
        let d = parse("docs/nesne/program/ZPP_X.md", &format!("# ZPP_X\n\nINCLUDE zdisarida.\n\n## ZPP_X (Program)\n\n```abap\n{kod}\n```\n\n## ZPP_X (Program, Seçim metinleri)\n"));
        assert_eq!(d.nesneler[0].include, ["ZPP_X_TOP", "/ABC/X_FRM", "ZPP_X_PBO", "ZPP_X_PAI"]);
        assert!(d.nesneler[1].include.is_empty());
    }

    #[test]
    fn yerel_sinif_ve_fonksiyon_grubu_ayirt_edilir() {
        let t = "# İş\n\n## ZSD_I_X_CLS - Tanım (CLASS DEFINITION)\n```abap\nCLASS cls_local DEFINITION.\n```\n## ZCL_A (Sınıf)\n```abap\nCLASS zcl_b DEFINITION LOAD.\nclass zcl_a definition\n  PUBLIC.\nCLASS lcl_c IMPLEMENTATION.\n```\n## ZCL_A - KAYDET (Metot)\n```abap\n* CLASS x DEFINITION\n```\n\
            ## ZF_X (Fonksiyon modülü, grup ZFG)\n## ZF_Y (FUGR/FF)\n## ZFG (Fonksiyon grubu)\n## LZFGTOP (FUGR/I)\n";
        let d = parse("docs/kod/2026-01-02_x.md", t);
        assert_eq!(d.nesneler.iter().map(|s| (s.grup, s.sinif, s.ust.as_str())).collect::<Vec<_>>(), [
            ("Sınıf", Some(false), ""), ("Sınıf", Some(true), ""), ("Sınıf", None, ""), ("Fonksiyon", None, "ZFG"), ("Fonksiyon", None, ""), ("Fonksiyon grubu", None, ""), ("Include", None, ""),
        ]);
    }

    #[test]
    fn yalnizca_listedeki_belge_okunur() {
        let d = kur("belge-oku");
        assert!(read(&d.0, "docs/pp/tasarim.md").is_ok());
        for y in ["CLAUDE.md", "docs/../CLAUDE.md", "docs\\pp\\tasarim.md", "docs/kod/x.zip", "C:/Windows/win.ini", ""] {
            assert!(read(&d.0, y).is_err(), "{y}");
        }
    }

    #[test]
    fn arama_kodun_icine_bakar() {
        let d = kur("belge-ara");
        let ara = |q: &str| search(&d.0, q).into_iter().map(|h| h.yol).collect::<Vec<_>>();
        assert_eq!(ara("LV_İSİM type"), ["docs/kod/2026-01-02_teyit.md"]);
        assert_eq!(ara("ışık"), ["docs/pp/tasarim.md"]);
        assert!(ara("x").is_empty() && ara("lv_isim olmayan").is_empty());
    }

    #[test]
    fn not_eklenir_ve_duzenlenir() {
        let d = kur("belge-not");
        let y = save_note(&d.0, "", "", "Işık ÇĞ: ZPP_T_LOG", "bir\r\niki").unwrap();
        assert_eq!(y, "docs/notlar/isik-cg-zpp_t_log.md");
        assert_eq!(save_note(&d.0, "", "", "Işık ÇĞ: ZPP_T_LOG", "").unwrap(), "docs/notlar/isik-cg-zpp_t_log-2.md");
        assert_eq!(save_note(&d.0, "", "", "nul", "").unwrap(), "docs/notlar/not-nul.md");
        let eski = read(&d.0, &y).unwrap();
        assert_eq!(eski, "# Işık ÇĞ: ZPP_T_LOG\n\nbir\niki\n");
        save_note(&d.0, &y, &eski, "Yeni ad", "üç").unwrap();
        assert!(save_note(&d.0, &y, &eski, "Yeni ad", "dört").unwrap_err().contains("başka bir yerde değişti"));
        assert_eq!(read(&d.0, &y).unwrap(), "# Yeni ad\n\nüç\n");
        assert!(save_note(&d.0, "docs/pp/tasarim.md", "# Tasarım\nIŞIK", "a", "b").is_err());
        assert!(save_note(&d.0, "", "", "  ", "b").is_err());
    }
}
