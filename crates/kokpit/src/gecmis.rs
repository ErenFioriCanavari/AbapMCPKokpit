//! Uzun dönem kullanım geçmişi. Claude ve Codex eski kayıtlarını siler; Kokpit günlük toplamları saklar.
//!
//! Dosya bilgisayara özeldir (OneDrive'a konmaz). Yalnızca sayı, model ve klasör adı içerir.

use crate::dosya;
use crate::kullanim::{Row, Tool};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Day {
    /// Yerel saatle gün: 2026-12-25
    pub gun: String,
    pub arac: String,
    pub yer: String,
    pub model: String,
    pub istek: u32,
    pub token: u64,
    pub agirlik: f64,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Store {
    /// Yeniden adlandırılan müşteriler: eski ad (küçük harf) -> yeni ad.
    #[serde(default)]
    pub adlar: BTreeMap<String, String>,
    /// Proje klasörünün önceki yerleri; oradaki eski oturumlar da müşterisine sayılır.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kokler: Vec<PathBuf>,
    #[serde(default)]
    gunler: Vec<Day>,
}

/// Bir ayda bir müşterinin toplamı.
#[derive(Serialize, Debug, PartialEq)]
pub struct Month {
    pub ay: String,
    pub arac: String,
    pub yer: String,
    pub istek: u32,
    pub token: u64,
    pub agirlik: f64,
}

/// Bu bilgisayara özel veri klasörü. Deneme klasörüyle açılan Kokpit gerçek geçmişe karışmaz.
pub fn data_dir() -> PathBuf {
    match std::env::var("SAP_KOKPIT_MCP") {
        Ok(p) => PathBuf::from(p).join("_kokpit").join("veri"),
        Err(_) => PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("SAP-Kokpit"),
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join("kullanim-gecmisi.json")
}

/// Dosya yoksa boş döner; bozuksa kenara ayrılır, üzerine yazılıp kaybolmaz.
pub fn load(dir: &Path) -> Result<Store, String> {
    let path = file(dir);
    if !path.exists() {
        return Ok(Store::default());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("Kullanım geçmişi okunamadı: {e}"))?;
    serde_json::from_str(&text).or_else(|_| {
        fs::rename(&path, path.with_extension(format!("{}.bozuk", dosya::timestamp()))).map_err(|e| format!("Bozuk kullanım geçmişi ayrılamadı: {e}"))?;
        Ok(Store::default())
    })
}

fn save(dir: &Path, s: &Store) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(s).map_err(|e| e.to_string())?;
    dosya::write_safe(&file(dir), &text).map_err(|e| format!("Kullanım geçmişi yazılamadı: {e}"))
}

/// Yerel saatin UTC'den farkı (ms).
fn local_offset() -> i64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (mut l, mut u): (SYSTEMTIME, SYSTEMTIME) = unsafe { std::mem::zeroed() };
    unsafe {
        GetSystemTime(&mut u);
        GetLocalTime(&mut l);
    }
    let minutes = |t: &SYSTEMTIME| i64::from(t.wHour) * 60 + i64::from(t.wMinute);
    let day = if (l.wYear, l.wMonth, l.wDay) == (u.wYear, u.wMonth, u.wDay) { 0 } else if (l.wYear, l.wMonth, l.wDay) > (u.wYear, u.wMonth, u.wDay) { 1440 } else { -1440 };
    // İki okuma arasında dakika değişmiş olabilir: çeyrek saate yuvarlanır.
    ((minutes(&l) - minutes(&u) + day) as f64 / 15.0).round() as i64 * 15 * 60_000
}

/// Unix ms -> 2026-12-25
fn day_name(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{:02}", yoe + era * 400 + i64::from(m <= 2), doy - (153 * mp + 2) / 5 + 1)
}

fn daily(tool: &str, rows: &[Row], offset: i64) -> Vec<Day> {
    let mut map: BTreeMap<(String, String, String), Day> = BTreeMap::new();
    for r in rows {
        let gun = day_name(r.saat_ms + offset);
        let d = map.entry((gun.clone(), r.yer.clone(), r.model.clone())).or_insert(Day {
            gun, arac: tool.into(), yer: r.yer.clone(), model: r.model.clone(), istek: 0, token: 0, agirlik: 0.0,
        });
        d.istek += r.istek;
        d.token += r.token;
        d.agirlik += r.agirlik;
    }
    map.into_values().collect()
}

/// Yeni okunan günleri ekler. Kayıtlar silindikçe bir günün toplamı azalabilir: büyük olan kalır.
fn merge(s: &mut Store, new: Vec<Day>) {
    let key = |d: &Day| (d.gun.clone(), d.arac.clone(), d.yer.clone(), d.model.clone());
    let mut at: HashMap<_, usize> = s.gunler.iter().enumerate().map(|(i, d)| (key(d), i)).collect();
    for d in new {
        match at.get(&key(&d)) {
            Some(i) if s.gunler[*i].token > d.token => {}
            Some(i) => s.gunler[*i] = d,
            None => {
                at.insert(key(&d), s.gunler.len());
                s.gunler.push(d);
            }
        }
    }
}

/// Okunan kullanımı geçmişe işler ve aylık toplamları döner.
pub fn update(dir: &Path, tools: &[Tool]) -> Result<Vec<Month>, String> {
    let mut s = load(dir)?;
    let offset = local_offset();
    let old = s.gunler.clone();
    merge(&mut s, tools.iter().flat_map(|t| daily(t.ad, &t.satirlar, offset)).collect());
    if s.gunler != old {
        save(dir, &s)?;
    }
    let mut map: BTreeMap<(String, String, String), Month> = BTreeMap::new();
    for d in &s.gunler {
        let ay = d.gun.get(..7).unwrap_or("").to_string();
        let m = map.entry((ay.clone(), d.arac.clone(), d.yer.clone())).or_insert(Month { ay, arac: d.arac.clone(), yer: d.yer.clone(), istek: 0, token: 0, agirlik: 0.0 });
        m.istek += d.istek;
        m.token += d.token;
        m.agirlik += d.agirlik;
    }
    Ok(map.into_values().collect())
}

/// Müşteri yeniden adlandırılınca eski kullanımı da yeni ada geçer.
pub fn rename(dir: &Path, old: &str, new: &str) -> Result<(), String> {
    let mut s = load(dir)?;
    for v in s.adlar.values_mut().filter(|v| v.eq_ignore_ascii_case(old)) {
        *v = new.into();
    }
    s.adlar.remove(&new.to_lowercase());
    s.adlar.insert(old.to_lowercase(), new.into());
    let (moved, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut s.gunler).into_iter().partition(|d| d.yer.eq_ignore_ascii_case(old));
    s.gunler = kept;
    merge(&mut s, moved.into_iter().map(|d| Day { yer: new.into(), ..d }).collect());
    save(dir, &s)
}

/// Proje klasörü değişince eski yerini saklar.
pub fn add_root(dir: &Path, old: &Path) -> Result<(), String> {
    let mut s = load(dir)?;
    if s.kokler.iter().any(|k| k == old) {
        return Ok(());
    }
    s.kokler.push(old.to_path_buf());
    save(dir, &s)
}

/// Bir ayın raporu: Türkçe Excel'in doğrudan açtığı, noktalı virgülle ayrılmış CSV.
fn csv(s: &Store, month: &str) -> String {
    let mut map: BTreeMap<(&str, &str, &str), (u32, u64, f64, Vec<&str>)> = BTreeMap::new();
    let mut total: HashMap<&str, f64> = HashMap::new();
    for d in s.gunler.iter().filter(|d| d.gun.starts_with(month)) {
        let e = map.entry((&d.arac, &d.yer, &d.model)).or_default();
        e.0 += d.istek;
        e.1 += d.token;
        e.2 += d.agirlik;
        if !e.3.contains(&d.gun.as_str()) {
            e.3.push(&d.gun);
        }
        *total.entry(&d.arac).or_default() += d.agirlik;
    }
    let cell = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut out = format!("\u{feff}{}\r\n", crate::dil::tr("Ay;Araç;Müşteri / klasör;Model;Kullanılan gün;Yanıt;Token;Aracın aylık kullanımındaki payı (%)"));
    for ((arac, yer, model), (istek, token, w, days)) in map {
        let share = format!("{:.1}", w / total[arac].max(f64::MIN_POSITIVE) * 100.0).replace('.', ",");
        out += &format!("{month};{};{};{};{};{istek};{token};{share}\r\n", cell(arac), cell(yer), cell(model), days.len());
    }
    out
}

/// Raporu verilen klasöre yazar ve dosyanın yolunu döner.
pub fn report(dir: &Path, month: &str, to: &Path) -> Result<PathBuf, String> {
    let ok = month.len() == 7 && month.bytes().enumerate().all(|(i, b)| if i == 4 { b == b'-' } else { b.is_ascii_digit() });
    if !ok {
        return Err("Ay geçersiz.".into());
    }
    let path = to.join(format!("SAP-Kokpit-kullanim-{month}.csv"));
    dosya::write_safe(&path, &csv(&load(dir)?, month)).map_err(|e| format!("Rapor yazılamadı. Dosya Excel'de açıksa kapatın. ({e})"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn tool(yer: &str, ms: i64, token: u64) -> Tool {
        let r = Row { yer: yer.into(), model: "m".into(), saat_ms: ms, istek: 1, token, agirlik: token as f64 };
        Tool { ad: "Claude", satirlar: vec![r], ..Default::default() }
    }
    const MS: i64 = 1_798_200_000_000; // 2026-12-25 12:00 UTC

    #[test]
    fn gun_adi() {
        assert_eq!(day_name(0), "1970-01-01");
        assert_eq!(day_name(MS), "2026-12-25");
        assert_eq!(day_name(1_709_251_199_000), "2024-02-29");
        assert_eq!(local_offset() % 900_000, 0);
    }

    #[test]
    fn silinen_kayitlar_gecmiste_kalir() {
        let d = Gecici::new("gecmis");
        update(&d.0, &[tool("A", MS, 100)]).unwrap();
        // Aynı günün kaydı kısmen silinmiş: büyük toplam kalır. Artmışsa güncellenir, iki kez sayılmaz.
        assert_eq!(update(&d.0, &[tool("A", MS, 40)]).unwrap()[0].token, 100);
        assert_eq!(update(&d.0, &[tool("A", MS, 150)]).unwrap()[0].token, 150);
        let m = update(&d.0, &[tool("B", MS + 40 * 86_400_000, 5)]).unwrap();
        assert_eq!(m.iter().map(|m| (m.ay.as_str(), m.yer.as_str(), m.token)).collect::<Vec<_>>(), [("2026-12", "A", 150), ("2027-02", "B", 5)]);
    }

    #[test]
    fn ad_degisince_gecmis_tasinir() {
        let d = Gecici::new("gecmisad");
        update(&d.0, &[tool("A", MS, 100)]).unwrap();
        rename(&d.0, "A", "B").unwrap();
        rename(&d.0, "B", "C").unwrap();
        let s = load(&d.0).unwrap();
        assert_eq!((s.adlar["a"].as_str(), s.adlar["b"].as_str(), s.gunler[0].yer.as_str(), s.gunler.len()), ("C", "C", "C", 1));
        rename(&d.0, "C", "A").unwrap();
        assert!(!load(&d.0).unwrap().adlar.contains_key("a"));
    }

    #[test]
    fn rapor_ve_bozuk_dosya() {
        let d = Gecici::new("rapor");
        update(&d.0, &[tool("Örnek \"X\"", MS, 75), tool("B", MS, 25)]).unwrap();
        let t = fs::read_to_string(report(&d.0, "2026-12", &d.0).unwrap()).unwrap();
        assert!(t.starts_with('\u{feff}') && t.contains("\"Örnek \"\"X\"\"\";\"m\";1;1;75;75,0\r\n"), "{t}");
        assert!(report(&d.0, "..\\2026", &d.0).is_err());
        fs::write(file(&d.0), "{bozuk").unwrap();
        assert!(load(&d.0).unwrap().gunler.is_empty());
        assert!(fs::read_dir(&d.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".bozuk")));
    }
}
