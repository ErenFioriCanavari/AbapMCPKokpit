//! Uzun dönem geçmiş. Claude ve Codex eski kayıtlarını siler; Kokpit günlük kullanım toplamlarını ve
//! Claude'un SAP'de yaptığı değişikliklerin listesini saklar.
//!
//! Dosya bilgisayara özeldir (OneDrive'a konmaz). Sayı, model ve klasör adı; değişikliklerde bağlantı, işlem,
//! nesne ve taşıma isteği adı içerir. Sohbet metni ve kaynak kod içermez (kod istendiğinde Claude'un kaydından okunur: fark.rs).

use crate::dosya;
use crate::kullanim::{Change, Row, Tool};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Arka plandaki okuma ile kullanıcının silmesi aynı anda yazıp birbirini ezmesin.
static WRITING: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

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
    /// Claude'un SAP'deki değişiklikleri, yeniden eskiye.
    #[serde(default)]
    degisiklikler: Vec<Change>,
    /// Kullanıcının sildiği değişikliklerin kimlikleri: Claude'un kaydında dursalar da geri gelmezler.
    #[serde(default)]
    silinen: BTreeSet<String>,
}

/// Bir günün toplamı (bütün müşteriler ve modeller).
#[derive(Serialize, Debug, PartialEq)]
pub struct DayTotal {
    pub gun: String,
    pub arac: String,
    pub istek: u32,
    pub token: u64,
}

/// Arayüzün gösterdiği geçmiş.
#[derive(Serialize, Debug, Default)]
pub struct History {
    pub aylar: Vec<Month>,
    pub gunler: Vec<DayTotal>,
    pub degisiklikler: Vec<Change>,
    /// Geçmiş kaydedilemediyse nedeni.
    pub uyari: Option<String>,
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

/// Kullanım geçmişinin klasörü; proje klasörünün içindedir.
pub fn data_dir(kokpit: &Path) -> PathBuf {
    kokpit.join("veri")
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

/// Yeni okunan değişiklikleri ekler; silinenler eklenmez, var olan güncellenir (sonucu sonradan belli olabilir).
fn merge_changes(s: &mut Store, new: impl Iterator<Item = Change>) {
    let mut map: HashMap<String, Change> = std::mem::take(&mut s.degisiklikler).into_iter().map(|c| (c.id.clone(), c)).collect();
    for mut c in new.filter(|c| !s.silinen.contains(&c.id)) {
        // Klasör silinince kayıttaki ad küçük harfle gelir; bilinen yazım kalır.
        if let Some(old) = map.get(&c.id).filter(|o| o.yer.to_lowercase() == c.yer.to_lowercase()) {
            c.yer = old.yer.clone();
        }
        map.insert(c.id.clone(), c);
    }
    s.degisiklikler = map.into_values().collect();
    s.degisiklikler.sort_by(|a, b| (b.ms, &a.id).cmp(&(a.ms, &b.id)));
}

/// Okunan kullanımı geçmişe işler. Değişiklikler araçlardan alınır, geçmişle birleşmiş olarak döner.
/// Geçmiş okunamaz veya yazılamazsa eldeki bilgi yine gösterilir.
pub fn update(dir: &Path, tools: &mut [Tool]) -> History {
    let _guard = lock();
    let new: Vec<Change> = tools.iter_mut().flat_map(|t| std::mem::take(&mut t.degisiklikler)).collect();
    let mut s = match load(dir) {
        Ok(s) => s,
        Err(e) => return History { degisiklikler: new, uyari: Some(e), ..Default::default() },
    };
    let offset = local_offset();
    let old = (s.gunler.clone(), s.degisiklikler.clone());
    merge_changes(&mut s, new.into_iter());
    merge(&mut s, tools.iter().flat_map(|t| daily(t.ad, &t.satirlar, offset)).collect());
    let uyari = if s.gunler != old.0 || s.degisiklikler != old.1 { save(dir, &s).err() } else { None };
    History { aylar: months(&s.gunler), gunler: day_totals(&s.gunler), degisiklikler: s.degisiklikler, uyari }
}

fn day_totals(days: &[Day]) -> Vec<DayTotal> {
    let mut map: BTreeMap<(&str, &str), (u32, u64)> = BTreeMap::new();
    for d in days {
        let e = map.entry((&d.gun, &d.arac)).or_default();
        e.0 += d.istek;
        e.1 += d.token;
    }
    map.into_iter().map(|((gun, arac), (istek, token))| DayTotal { gun: gun.into(), arac: arac.into(), istek, token }).collect()
}

fn months(days: &[Day]) -> Vec<Month> {
    let mut map: BTreeMap<(String, String, String), Month> = BTreeMap::new();
    for d in days {
        let ay = d.gun.get(..7).unwrap_or("").to_string();
        let m = map.entry((ay.clone(), d.arac.clone(), d.yer.clone())).or_insert(Month { ay, arac: d.arac.clone(), yer: d.yer.clone(), istek: 0, token: 0, agirlik: 0.0 });
        m.istek += d.istek;
        m.token += d.token;
        m.agirlik += d.agirlik;
    }
    map.into_values().collect()
}

impl Store {
    pub fn change_count(&self) -> usize {
        self.degisiklikler.len()
    }
}

/// Yedekteki geçmişi buradakiyle birleştirir; buradaki kayıt ve ad değişiklikleri önce gelir. `root`: yedeğin proje klasörü.
pub fn import(dir: &Path, from: Store, root: &Path) -> Result<(), String> {
    let _guard = lock();
    let mut s = load(dir)?;
    for (old, new) in from.adlar {
        s.adlar.entry(old).or_insert(new);
    }
    for r in from.kokler.into_iter().chain([root.to_path_buf()]) {
        if !s.kokler.contains(&r) {
            s.kokler.push(r);
        }
    }
    s.silinen.extend(from.silinen);
    merge(&mut s, from.gunler);
    let known: BTreeSet<String> = s.degisiklikler.iter().map(|c| c.id.clone()).collect();
    merge_changes(&mut s, from.degisiklikler.into_iter().filter(|c| !known.contains(&c.id)));
    let Store { degisiklikler, silinen, .. } = &mut s;
    degisiklikler.retain(|c| !silinen.contains(&c.id));
    save(dir, &s)
}

/// Kimlikleri verilen değişiklikler.
pub fn changes(dir: &Path, ids: &[String]) -> Result<Vec<Change>, String> {
    let _guard = lock();
    Ok(load(dir)?.degisiklikler.into_iter().filter(|c| ids.contains(&c.id)).collect())
}

/// Verilen değişiklik kayıtlarını siler. Claude'un kendi kayıtlarına ve SAP'ye dokunulmaz.
pub fn delete_changes(dir: &Path, ids: Vec<String>) -> Result<(), String> {
    let _guard = lock();
    let mut s = load(dir)?;
    s.silinen.extend(ids);
    let Store { degisiklikler, silinen, .. } = &mut s;
    degisiklikler.retain(|c| !silinen.contains(&c.id));
    save(dir, &s)
}

/// Müşteri yeniden adlandırılınca eski kullanımı da yeni ada geçer.
pub fn rename(dir: &Path, old: &str, new: &str) -> Result<(), String> {
    let _guard = lock();
    let mut s = load(dir)?;
    for v in s.adlar.values_mut().filter(|v| v.eq_ignore_ascii_case(old)) {
        *v = new.into();
    }
    s.adlar.remove(&new.to_lowercase());
    s.adlar.insert(old.to_lowercase(), new.into());
    for c in s.degisiklikler.iter_mut().filter(|c| c.yer.eq_ignore_ascii_case(old)) {
        c.yer = new.into();
    }
    let (moved, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut s.gunler).into_iter().partition(|d| d.yer.eq_ignore_ascii_case(old));
    s.gunler = kept;
    merge(&mut s, moved.into_iter().map(|d| Day { yer: new.into(), ..d }).collect());
    save(dir, &s)
}

/// Proje klasörü değişince eski yerini saklar.
pub fn add_root(dir: &Path, old: &Path) -> Result<(), String> {
    let _guard = lock();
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
    let mut out = format!("\u{feff}{}\r\n", crate::dil::tr("Ay;Araç;Müşteri / klasör;Model;Kullanılan gün;Yanıt;Token (önbellek dahil);Aracın aylık kullanımındaki payı (%)"));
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
        let r = Row { yer: yer.into(), model: "m".into(), saat_ms: ms, istek: 1, token, onbellek: 0, agirlik: token as f64 };
        Tool { ad: "Claude", satirlar: vec![r], ..Default::default() }
    }
    fn change(id: &str, yer: &str, hata: bool) -> Change {
        Change { id: id.into(), oturum: "S".into(), yer: yer.into(), sunucu: "SAP-Dev".into(), ms: MS, islem: "Değişiklik".into(), nesne: "ZX".into(), tasima: String::new(), hata }
    }
    fn with(changes: Vec<Change>) -> [Tool; 1] {
        [Tool { ad: "Claude", degisiklikler: changes, ..Default::default() }]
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
        update(&d.0, &mut [tool("A", MS, 100)]);
        // Aynı günün kaydı kısmen silinmiş: büyük toplam kalır. Artmışsa güncellenir, iki kez sayılmaz.
        assert_eq!(update(&d.0, &mut [tool("A", MS, 40)]).aylar[0].token, 100);
        assert_eq!(update(&d.0, &mut [tool("A", MS, 150)]).aylar[0].token, 150);
        let h = update(&d.0, &mut [tool("B", MS + 40 * 86_400_000, 5)]);
        assert_eq!((h.gunler.len(), h.gunler[0].token, h.uyari), (2, 150, None));
        assert_eq!(h.aylar.iter().map(|m| (m.ay.as_str(), m.yer.as_str(), m.token)).collect::<Vec<_>>(), [("2026-12", "A", 150), ("2027-02", "B", 5)]);
    }

    #[test]
    fn degisiklikler_saklanir_ve_silinen_geri_gelmez() {
        let d = Gecici::new("degisiklik");
        let ids = |h: &History| h.degisiklikler.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&update(&d.0, &mut with(vec![change("1", "A", false), change("2", "A", false)]))), ["1", "2"]);
        // Claude kendi kaydını silmiş: liste durur. Sonuç sonradan belli olursa güncellenir.
        assert_eq!(ids(&update(&d.0, &mut with(vec![]))), ["1", "2"]);
        let h = update(&d.0, &mut with(vec![change("2", "a", true)]));
        assert_eq!((h.degisiklikler[1].hata, h.degisiklikler[1].yer.as_str()), (true, "A"));
        delete_changes(&d.0, vec!["1".into()]).unwrap();
        assert_eq!(ids(&update(&d.0, &mut with(vec![change("1", "A", false), change("3", "A", false)]))), ["2", "3"]);
        rename(&d.0, "A", "B").unwrap();
        assert!(update(&d.0, &mut with(vec![])).degisiklikler.iter().all(|c| c.yer == "B"));
    }

    #[test]
    fn ad_degisince_gecmis_tasinir() {
        let d = Gecici::new("gecmisad");
        update(&d.0, &mut [tool("A", MS, 100)]);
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
        update(&d.0, &mut [tool("Örnek \"X\"", MS, 75), tool("B", MS, 25)]);
        let t = fs::read_to_string(report(&d.0, "2026-12", &d.0).unwrap()).unwrap();
        assert!(t.starts_with('\u{feff}') && t.contains("\"Örnek \"\"X\"\"\";\"m\";1;1;75;75,0\r\n"), "{t}");
        assert!(report(&d.0, "..\\2026", &d.0).is_err());
        fs::write(file(&d.0), "{bozuk").unwrap();
        assert!(load(&d.0).unwrap().gunler.is_empty());
        assert!(fs::read_dir(&d.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".bozuk")));
    }
}
