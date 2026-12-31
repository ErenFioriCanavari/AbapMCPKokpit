//! `_kokpit\ayarlar.json`: geliştirici adı, request kalıbı ve kapatılan kurallar. sap-adt sunucusu bu dosyayı okur.
//! Kokpit'in görünümü (`theme`) ve dili (`language`) de buradadır; sunucu onları kullanmaz.
//! Yalnızca varsayılandan (bütün kurallar açık) farklı seçimler yazılır; dosya yoksa hepsi açıktır.

use crate::dosya;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Sunucu paketindeki kural listesinin kopyası (`derle.ps1` tazeler).
const CATALOG: &str = include_str!("../sablon/rules-catalog.json");

/// Request açıklamasının kalıbı. Alanlar ve denetim sunucudaki `src/policy/request-pattern.js` ile aynı olmalı.
const DEFAULT_PATTERN: &str = "<XX>:<GELİŞTİRİCİ>:<GG.AA.YYYY>:<AÇIKLAMA>";
const DEV: &str = "<GELİŞTİRİCİ>";
const TEXT: &str = "<AÇIKLAMA>";
/// Alan ve açıklamada kaplayacağı yer.
const FIELDS: [(&str, usize); 6] = [("<XX>", 2), (DEV, 12), ("<GG.AA.YYYY>", 10), ("<YYYYMMDD>", 8), ("<NO>", 6), (TEXT, 10)];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub gelistirici: String,
    /// Geçerli request kalıbı; girilmemişse varsayılan.
    pub request_kalibi: String,
    pub varsayilan_kalip: &'static str,
    /// "light" | "dark"; boşsa Windows'un teması.
    pub tema: String,
    /// rules-catalog.json içeriği: `categories` ve `rules`.
    pub katalog: Value,
    pub rules_off: Vec<String>,
    /// Ana sayfada gösterilmeyen kalan haklar: `<araç>/<sınır>`. Listede olmayan gösterilir.
    pub usage_hidden: Vec<String>,
    /// `{ "<müşteri>": { "rulesOff": [], "rulesOn": [] } }`
    pub customers: Value,
    /// Haftalık kullanım uyarısı: `{ "<müşteri>": yüzde }`
    pub limits: Value,
    /// VS Code pencereleri müşteri rengine boyanır mı.
    pub vsc_renk: bool,
    /// Kokpit penceresi açık müşterinin rengini alır mı.
    pub musteri_tema: bool,
    /// Pencere kapatılınca Kokpit sistem tepsisinde çalışmaya devam eder.
    pub tepsi: bool,
    /// Plugin ve skill'ler bütün müşterilerde varsayılan olarak kapalı mı.
    pub uzanti_kapali: bool,
    /// Dosya okunamadıysa nedeni; sunucu bu durumda bütün kuralları açık sayar.
    pub hata: Option<String>,
}

impl Settings {
    /// Müşteride kapalı olan kurallar.
    pub fn off_for(&self, customer: &str) -> Vec<String> {
        let own = &self.customers[customer];
        let on = ids(&own["rulesOn"]);
        let mut l: Vec<String> = self.rules_off.iter().filter(|r| !on.contains(r)).cloned().collect();
        l.extend(ids(&own["rulesOff"]));
        l
    }
}

fn path(kokpit_dir: &Path) -> PathBuf {
    kokpit_dir.join("ayarlar.json")
}

fn catalog() -> Value {
    serde_json::from_str(CATALOG).unwrap_or(Value::Null)
}

fn load(kokpit_dir: &Path) -> Result<Value, String> {
    let p = path(kokpit_dir);
    if !p.exists() {
        return Ok(json!({}));
    }
    dosya::read_text(&p)
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .ok_or_else(|| "ayarlar.json bozuk; bütün kurallar açık sayılıyor. \"Varsayılana dön\" ile yenilenebilir.".into())
}

fn save(kokpit_dir: &Path, v: &Value) -> Result<(), String> {
    fs::create_dir_all(kokpit_dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&path(kokpit_dir), &text).map_err(|e| format!("ayarlar.json yazılamadı: {e}"))
}

/// Dosyanın içeriği; ayar yedeği için.
pub fn raw(kokpit_dir: &Path) -> Result<Value, String> {
    load(kokpit_dir)
}

/// Ayarları yedektekiyle değiştirir; eskisi `yedek\_ayarlar` klasörüne alınır.
pub fn restore(kokpit_dir: &Path, v: &Value) -> Result<(), String> {
    if !v.is_object() {
        return Err("ayarlar.json geçerli değil.".into());
    }
    if path(kokpit_dir).exists() {
        dosya::backup(kokpit_dir, "_ayarlar", &path(kokpit_dir))?;
    }
    save(kokpit_dir, v)
}

fn ids(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

pub fn read(kokpit_dir: &Path) -> Settings {
    let (v, hata) = match load(kokpit_dir) {
        Ok(v) => (v, None),
        Err(e) => (json!({}), Some(e)),
    };
    Settings {
        gelistirici: v["developer"].as_str().unwrap_or("").to_string(),
        request_kalibi: v["requestPattern"].as_str().and_then(|p| check_pattern(p).ok()).unwrap_or_else(|| DEFAULT_PATTERN.into()),
        varsayilan_kalip: DEFAULT_PATTERN,
        tema: v["theme"].as_str().filter(|t| ["light", "dark"].contains(t)).unwrap_or("").to_string(),
        katalog: catalog(),
        rules_off: ids(&v["rulesOff"]),
        usage_hidden: ids(&v["usageHidden"]),
        vsc_renk: paints(&v),
        musteri_tema: v["customerTheme"] != false,
        tepsi: v["tray"] == true,
        uzanti_kapali: v["extensions"]["off"] != false,
        customers: if v["customers"].is_object() { v["customers"].clone() } else { json!({}) },
        limits: if v["limits"].is_object() { v["limits"].clone() } else { json!({}) },
        hata,
    }
}

/// Request açıklamasında, kalıptaki yerinde geçen ad. Boş verilirse silinir.
pub fn set_developer(kokpit_dir: &Path, name: &str) -> Result<String, String> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() > 12 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
        return Err("Ad en çok 12 karakter olmalı; yalnızca İngilizce harf, rakam, nokta, tire ve alt çizgi içerebilir.".into());
    }
    let mut v = load(kokpit_dir)?;
    v["developer"] = json!(name);
    save(kokpit_dir, &v)?;
    Ok(name)
}

/// Müşterinin haftalık kullanım uyarısı (yüzde); `None` kaldırır.
pub fn set_limit(kokpit_dir: &Path, customer: &str, percent: Option<u8>) -> Result<(), String> {
    if percent.is_some_and(|p| !(1..=100).contains(&p)) {
        return Err("1 ile 100 arasında bir tam sayı yazın.".into());
    }
    let mut v = load(kokpit_dir)?;
    if !v["limits"].is_object() {
        v["limits"] = json!({});
    }
    if let Some(m) = v["limits"].as_object_mut() {
        match percent {
            Some(p) => m.insert(customer.into(), json!(p)),
            None => m.shift_remove(customer),
        };
    }
    if v["limits"].as_object().is_some_and(Map::is_empty) {
        v.as_object_mut().map(|o| o.shift_remove("limits"));
    }
    save(kokpit_dir, &v)
}

/// Kurulum sihirbazında "gerekli programları da kur" seçildi; Kokpit ilk açılışta kurar.
pub fn request_tools(kokpit_dir: &Path) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
    v["installTools"] = json!(true);
    save(kokpit_dir, &v)
}

/// İstek varsa siler ve true döner: kurulum yalnızca bir kez kendiliğinden başlar.
pub fn take_tools_request(kokpit_dir: &Path) -> bool {
    let Ok(mut v) = load(kokpit_dir) else { return false };
    let asked = v.as_object_mut().and_then(|o| o.shift_remove("installTools")).is_some_and(|x| x == true);
    asked && save(kokpit_dir, &v).is_ok()
}

pub fn set_tray(kokpit_dir: &Path, on: bool) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
    v["tray"] = json!(on);
    save(kokpit_dir, &v)
}

/// Seçilen dil ("tr" | "en"); seçilmemişse Windows'un dili.
pub fn language(kokpit_dir: &Path) -> &'static str {
    let v = load(kokpit_dir).unwrap_or_default();
    kasa::language(v["language"].as_str())
}

pub fn set_language(kokpit_dir: &Path, lang: &str) -> Result<(), String> {
    if !["tr", "en"].contains(&lang) {
        return Err(format!("Bilinmeyen dil: {lang}"));
    }
    let mut v = load(kokpit_dir)?;
    v["language"] = json!(lang);
    save(kokpit_dir, &v)
}

/// Türkçe harf ve büyük/küçük farkını yok sayar: `<Geliştirici>` ile `<GELISTIRICI>` aynı alandır.
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'i' | 'ı' | 'İ' => 'I',
            'ş' | 'Ş' => 'S',
            'ç' | 'Ç' => 'C',
            c => c.to_ascii_uppercase(),
        })
        .collect()
}

/// Kalıbı denetler; alan adlarını sunucunun beklediği yazıma çevirip döndürür.
fn check_pattern(raw: &str) -> Result<String, String> {
    // (metin, alan uzunluğu); alan değilse uzunluk yok.
    let mut parts: Vec<(String, Option<usize>)> = Vec::new();
    let mut rest = raw.trim();
    while !rest.is_empty() {
        if rest.starts_with('<') {
            let end = rest.find('>').ok_or("Kapanmamış \"<\" var.")? + 1;
            let name = &rest[..end];
            let (field, len) = FIELDS
                .iter()
                .find(|(f, _)| fold(f) == fold(name))
                .ok_or_else(|| format!("{name} diye bir alan yok. Kullanılabilecek alanlar: {}", FIELDS.map(|(f, _)| f).join(" ")))?;
            if parts.iter().any(|(p, _)| p == field) {
                return Err(format!("{field} iki kez geçiyor."));
            }
            parts.push((field.to_string(), Some(*len)));
            rest = &rest[end..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let text = &rest[..end];
            if let Some(c) = text.chars().find(|c| !c.is_alphanumeric() && !" :.,_/|+()[]#=-".contains(*c)) {
                return Err(format!("\"{c}\" kalıpta kullanılamaz."));
            }
            parts.push((text.to_string(), None));
            rest = &rest[end..];
        }
    }
    for f in [DEV, TEXT] {
        if !parts.iter().any(|(p, _)| p == f) {
            return Err(format!("Kalıpta {f} alanı bulunmalı."));
        }
    }
    let field_pair = |w: &[(String, Option<usize>)]| w.iter().all(|p| p.1.is_some()) && w.iter().any(|p| p.0 == DEV);
    if parts.windows(2).any(field_pair) {
        return Err(format!("{DEV} ile yanındaki alan arasına bir ayraç koyun, örneğin iki nokta."));
    }
    if parts.iter().map(|(p, len)| len.unwrap_or_else(|| p.encode_utf16().count())).sum::<usize>() > 60 {
        return Err("Kalıp çok uzun: SAP'de request açıklaması en çok 60 karakter, açıklamaya yer kalmıyor.".into());
    }
    Ok(parts.into_iter().map(|(p, _)| p).collect())
}

/// Boş verilirse varsayılan kalıba döner. Varsayılanla aynıysa dosyaya yazılmaz.
pub fn set_request_pattern(kokpit_dir: &Path, pattern: &str) -> Result<String, String> {
    let pattern = if pattern.trim().is_empty() { DEFAULT_PATTERN.to_string() } else { check_pattern(pattern)? };
    let mut v = load(kokpit_dir)?;
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    root.remove("requestPattern");
    if pattern != DEFAULT_PATTERN {
        root.insert("requestPattern".into(), json!(pattern));
    }
    save(kokpit_dir, &v)?;
    Ok(pattern)
}

fn paints(v: &Value) -> bool {
    v["vscColors"] != false
}

pub fn painting(kokpit_dir: &Path) -> bool {
    load(kokpit_dir).map_or(true, |v| paints(&v))
}

/// Açık olan varsayılandır; dosyaya yalnızca kapalıyken yazılır.
fn save_default_on(kokpit_dir: &Path, key: &str, on: bool) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    root.remove(key);
    if !on {
        root.insert(key.into(), json!(false));
    }
    save(kokpit_dir, &v)
}

pub fn save_painting(kokpit_dir: &Path, on: bool) -> Result<(), String> {
    save_default_on(kokpit_dir, "vscColors", on)
}

pub fn set_customer_theme(kokpit_dir: &Path, on: bool) -> Result<(), String> {
    save_default_on(kokpit_dir, "customerTheme", on)
}

/// Boş verilirse Windows'un teması kullanılır.
pub fn set_theme(kokpit_dir: &Path, theme: &str) -> Result<(), String> {
    if !["", "light", "dark"].contains(&theme) {
        return Err(format!("Bilinmeyen tema: {theme}"));
    }
    let mut v = load(kokpit_dir)?;
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    root.remove("theme");
    if !theme.is_empty() {
        root.insert("theme".into(), json!(theme));
    }
    save(kokpit_dir, &v)
}

/// Listeye ekler veya çıkarır; liste boş kalırsa alanı siler.
fn set_in(o: &mut Map<String, Value>, key: &str, id: &str, present: bool) {
    let mut list = ids(o.get(key).unwrap_or(&Value::Null));
    list.retain(|x| x != id);
    if present {
        list.push(id.to_string());
    }
    if list.is_empty() {
        o.remove(key);
    } else {
        o.insert(key.into(), json!(list));
    }
}

/// Kalan hakkın ana sayfada görünüp görünmeyeceği.
pub fn set_usage_visible(kokpit_dir: &Path, key: &str, show: bool) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
    set_in(v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?, "usageHidden", key, !show);
    save(kokpit_dir, &v)
}

/// `customer` boşsa bütün müşteriler için. Müşteride genel ayarla aynı olan seçim yazılmaz.
pub fn set_rule(kokpit_dir: &Path, customer: Option<&str>, rule: &str, on: bool) -> Result<(), String> {
    if !catalog()["rules"].as_array().is_some_and(|l| l.iter().any(|r| r["id"] == rule)) {
        return Err(format!("Bilinmeyen kural: {rule}"));
    }
    let mut v = load(kokpit_dir)?;
    let general_on = !ids(&v["rulesOff"]).iter().any(|x| x == rule);
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    match customer {
        None => set_in(root, "rulesOff", rule, !on),
        Some(c) => {
            let all = root.entry("customers").or_insert_with(|| json!({}));
            if !all.is_object() {
                *all = json!({});
            }
            if !all[c].is_object() {
                all[c] = json!({});
            }
            if let Some(own) = all[c].as_object_mut() {
                set_in(own, "rulesOff", rule, !on && general_on);
                set_in(own, "rulesOn", rule, on && !general_on);
            }
            prune(root);
        }
    }
    save(kokpit_dir, &v)
}

/// Farkı kalmayan müşterileri siler.
fn prune(root: &mut Map<String, Value>) {
    let empty = match root.get_mut("customers").and_then(Value::as_object_mut) {
        Some(m) => {
            m.retain(|_, v| v.as_object().is_some_and(|o| !o.is_empty()));
            m.is_empty()
        }
        None => return,
    };
    if empty {
        root.remove("customers");
    }
}

/// "Varsayılan olarak kapalı" ayarının bir müşteride kapattıkları. Ayar geri alınınca yalnızca bunlar açılır;
/// kullanıcının kendi seçtikleri kalır.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Closed {
    pub plugins: Vec<String>,
    pub skills: Vec<String>,
}

/// Plugin ve skill'lerin bütün müşterilerdeki seçimi.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Extensions {
    /// Seçim yapılmamış olanlar kapalı mı. Ayar hiç yazılmamışsa kapalıdır: dışarıdan gelen bir plugin
    /// Kokpit'in kurallarının ve ajanlarının önüne geçmesin.
    pub off: bool,
    /// Ayarlar'da tek tek seçilenler: ad -> açık mı. Yalnızca `off`'tan farklı olanlar tutulur.
    pub plugins: BTreeMap<String, bool>,
    pub skills: BTreeMap<String, bool>,
    /// Müşteri başına Kokpit'in kapattıkları.
    pub applied: BTreeMap<String, Closed>,
}

impl Extensions {
    pub fn closed(&self, plugin: bool, name: &str) -> bool {
        let m = if plugin { &self.plugins } else { &self.skills };
        !m.get(name).copied().unwrap_or(!self.off)
    }
}

pub fn extensions(kokpit_dir: &Path) -> Result<Extensions, String> {
    let v = load(kokpit_dir)?;
    let e = &v["extensions"];
    let chosen = |k: &str| e[k].as_object().into_iter().flatten().filter_map(|(n, x)| Some((n.clone(), x.as_bool()?))).collect();
    let applied = e["applied"].as_object().into_iter().flatten()
        .map(|(id, c)| (id.clone(), Closed { plugins: ids(&c["plugins"]), skills: ids(&c["skills"]) })).collect();
    Ok(Extensions { off: e["off"] != false, plugins: chosen("plugins"), skills: chosen("skills"), applied })
}

fn save_extensions(kokpit_dir: &Path, e: &Extensions) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    if e.off && e.applied.is_empty() && e.plugins.is_empty() && e.skills.is_empty() {
        root.remove("extensions");
    } else {
        let l: Map<String, Value> = e.applied.iter().map(|(id, c)| (id.clone(), json!({ "plugins": c.plugins, "skills": c.skills }))).collect();
        root.insert("extensions".into(), json!({ "off": e.off, "plugins": e.plugins, "skills": e.skills, "applied": l }));
    }
    save(kokpit_dir, &v)
}

/// Varsayılanı değiştirir; tek tek yapılmış seçimler silinir.
pub fn set_extensions_off(kokpit_dir: &Path, off: bool) -> Result<(), String> {
    let e = Extensions { off, applied: extensions(kokpit_dir)?.applied, ..Default::default() };
    save_extensions(kokpit_dir, &e)
}

/// Tek bir plugin'in veya skill'in bütün müşterilerdeki seçimi.
pub fn choose_extension(kokpit_dir: &Path, plugin: bool, name: &str, on: bool) -> Result<(), String> {
    let mut e = extensions(kokpit_dir)?;
    let m = if plugin { &mut e.plugins } else { &mut e.skills };
    if on == e.off {
        m.insert(name.into(), on);
    } else {
        m.remove(name);
    }
    save_extensions(kokpit_dir, &e)
}

/// Müşterinin kaydını değiştirir; `None` siler.
pub fn set_closed(kokpit_dir: &Path, customer: &str, closed: Option<Closed>) -> Result<(), String> {
    let mut e = extensions(kokpit_dir)?;
    if e.applied.get(customer) == closed.as_ref() {
        return Ok(());
    }
    match closed {
        Some(c) => e.applied.insert(customer.into(), c),
        None => e.applied.remove(customer),
    };
    save_extensions(kokpit_dir, &e)
}

/// Müşterinin kural istisnalarını yeni ada taşır; `new` yoksa siler.
pub fn move_customer(kokpit_dir: &Path, old: &str, new: Option<&str>) -> Result<(), String> {
    let closed = extensions(kokpit_dir)?.applied.remove(old);
    if let Some(n) = new {
        set_closed(kokpit_dir, n, closed)?;
    }
    set_closed(kokpit_dir, old, None)?;
    let mut v = load(kokpit_dir)?;
    if let Some(p) = v["limits"][old].as_u64() {
        set_limit(kokpit_dir, old, None)?;
        if let Some(n) = new {
            set_limit(kokpit_dir, n, u8::try_from(p).ok())?;
        }
        v = load(kokpit_dir)?;
    }
    let Some(root) = v.as_object_mut() else { return Ok(()) };
    let Some(m) = root.get_mut("customers").and_then(Value::as_object_mut) else { return Ok(()) };
    let own = m.remove(old);
    // Yeni adda silinmiş bir müşteriden kalan istisna varsa o da gider.
    let stale = new.and_then(|n| m.remove(n));
    if own.is_none() && stale.is_none() {
        return Ok(());
    }
    if let (Some(n), Some(o)) = (new, own) {
        m.insert(n.into(), o);
    }
    prune(root);
    save(kokpit_dir, &v)
}

/// Varsayılana döner: `customer` boşsa bütün kural seçimleri (müşterilerinki dahil), doluysa yalnızca onunki silinir.
/// Geliştirici adı ve request kalıbı kalır. Dosya bozuksa kopyası `ayarlar.json.bozuk` olarak saklanır.
pub fn reset_rules(kokpit_dir: &Path, customer: Option<&str>) -> Result<(), String> {
    let mut v = load(kokpit_dir).or_else(|_| {
        fs::copy(path(kokpit_dir), kokpit_dir.join("ayarlar.json.bozuk")).map(|_| json!({})).map_err(|e| format!("Bozuk dosya saklanamadı: {e}"))
    })?;
    let root = v.as_object_mut().ok_or("ayarlar.json geçerli değil.")?;
    match customer {
        None => {
            root.remove("rulesOff");
            root.remove("customers");
        }
        Some(c) => {
            if let Some(m) = root.get_mut("customers").and_then(Value::as_object_mut) {
                m.remove(c);
            }
            prune(root);
        }
    }
    save(kokpit_dir, &v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_istegi_bir_kez_alinir() {
        let d = Gecici::new("program istegi");
        set_developer(&d.0, "ALI").unwrap();
        assert!(!take_tools_request(&d.0));
        request_tools(&d.0).unwrap();
        assert!(take_tools_request(&d.0) && !take_tools_request(&d.0));
        assert_eq!(read(&d.0).gelistirici, "ALI");
    }

    #[test]
    fn haftalik_sinir_musteriyle_tasinir() {
        let d = crate::dosya::tests::Gecici::new("sinir");
        assert!(set_limit(&d.0, "A", Some(0)).is_err() && set_limit(&d.0, "A", Some(101)).is_err());
        set_limit(&d.0, "A", Some(40)).unwrap();
        set_developer(&d.0, "ALI").unwrap();
        move_customer(&d.0, "A", Some("B")).unwrap();
        assert_eq!(read(&d.0).limits, json!({ "B": 40 }));
        move_customer(&d.0, "B", None).unwrap();
        assert_eq!((read(&d.0).limits, read(&d.0).gelistirici), (json!({}), "ALI".into()));
    }
    use crate::dosya::tests::Gecici;

    fn dosya_json(d: &Gecici) -> Value {
        serde_json::from_str(&fs::read_to_string(d.0.join("ayarlar.json")).unwrap()).unwrap()
    }

    #[test]
    fn katalog_eksiksiz() {
        let k = catalog();
        let rules = k["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 44);
        for r in rules {
            assert!(k["categories"].as_array().unwrap().contains(&r["category"]), "{r}");
            assert!(["id", "title", "description"].iter().all(|a| r[*a].as_str().is_some_and(|s| !s.is_empty())), "{r}");
        }
    }

    #[test]
    fn yalniz_farklar_yazilir() {
        let d = Gecici::new("ayar");
        assert!(read(&d.0).hata.is_none() && read(&d.0).rules_off.is_empty());
        assert_eq!(set_developer(&d.0, " ayilmaz ").unwrap(), "AYILMAZ");
        set_rule(&d.0, None, "VAR_PREFIX", false).unwrap();
        set_rule(&d.0, Some("Ornek"), "VAR_PREFIX", true).unwrap();
        set_rule(&d.0, Some("Ornek"), "DEBUG_OFF", false).unwrap();
        assert_eq!(
            dosya_json(&d),
            json!({ "developer": "AYILMAZ", "rulesOff": ["VAR_PREFIX"],
                    "customers": { "Ornek": { "rulesOff": ["DEBUG_OFF"], "rulesOn": ["VAR_PREFIX"] } } })
        );
        // Genel ayarla aynı seçim farktan çıkar.
        set_rule(&d.0, Some("Ornek"), "VAR_PREFIX", false).unwrap();
        set_rule(&d.0, Some("Ornek"), "DEBUG_OFF", true).unwrap();
        set_rule(&d.0, None, "VAR_PREFIX", true).unwrap();
        assert_eq!(dosya_json(&d), json!({ "developer": "AYILMAZ" }));
        assert!(set_rule(&d.0, None, "YOK", false).is_err());
    }

    #[test]
    fn dil_saklanir() {
        let d = Gecici::new("ayar-dil");
        assert_eq!(language(&d.0), kasa::language(None)); // seçilmediyse Windows'un dili
        for l in ["en", "tr"] {
            set_language(&d.0, l).unwrap();
            assert_eq!(language(&d.0), l);
        }
        assert!(set_language(&d.0, "de").is_err());
        set_language(&d.0, "en").unwrap();
        set_theme(&d.0, "dark").unwrap();
        set_theme(&d.0, "").unwrap();
        assert_eq!(language(&d.0), "en"); // öteki ayarlar dili silmez
    }

    #[test]
    fn tepsi_secimi_saklanir() {
        let d = Gecici::new("tepsi");
        assert!(!read(&d.0).tepsi);
        set_developer(&d.0, "ALI").unwrap();
        set_tray(&d.0, true).unwrap();
        assert!(read(&d.0).tepsi && read(&d.0).gelistirici == "ALI");
        set_tray(&d.0, false).unwrap();
        assert!(!read(&d.0).tepsi);
    }

    #[test]
    fn tema_saklanir() {
        let d = Gecici::new("tema");
        assert_eq!(read(&d.0).tema, "");
        set_developer(&d.0, "ALI").unwrap();
        set_theme(&d.0, "dark").unwrap();
        reset_rules(&d.0, None).unwrap();
        assert_eq!((read(&d.0).tema.as_str(), read(&d.0).gelistirici.as_str()), ("dark", "ALI"));
        assert!(set_theme(&d.0, "mavi").is_err());
        set_theme(&d.0, "").unwrap();
        assert_eq!(dosya_json(&d), json!({ "developer": "ALI" }));
    }

    #[test]
    fn ana_sayfa_kullanimi_secilir() {
        let d = Gecici::new("kullanim-sec");
        set_developer(&d.0, "ALI").unwrap();
        set_usage_visible(&d.0, "Claude/Haftalık", false).unwrap();
        assert_eq!(read(&d.0).usage_hidden, ["Claude/Haftalık"]);
        reset_rules(&d.0, None).unwrap();
        assert_eq!(read(&d.0).usage_hidden.len(), 1);
        set_usage_visible(&d.0, "Claude/Haftalık", true).unwrap();
        assert_eq!(dosya_json(&d), json!({ "developer": "ALI" }));
    }

    #[test]
    fn request_kalibi_saklanir_ve_denetlenir() {
        let d = Gecici::new("kalip");
        assert_eq!(read(&d.0).request_kalibi, DEFAULT_PATTERN);
        assert_eq!(set_request_pattern(&d.0, DEFAULT_PATTERN).unwrap(), DEFAULT_PATTERN);
        assert_eq!(dosya_json(&d), json!({}));
        let p = "<GELİŞTİRİCİ> | <NO> | <AÇIKLAMA>";
        assert_eq!(set_request_pattern(&d.0, " <geliştirici> | <no> | <Aciklama> ").unwrap(), p);
        reset_rules(&d.0, None).unwrap();
        assert_eq!(read(&d.0).request_kalibi, p);
        for bad in [
            "<AÇIKLAMA>",
            "<GELİŞTİRİCİ>:<NO>",
            "<XX><GELİŞTİRİCİ>:<AÇIKLAMA>",
            "<GELİŞTİRİCİ><AÇIKLAMA>",
            "<XX>:<XX>:<GELİŞTİRİCİ>:<AÇIKLAMA>",
            "<YOK>:<GELİŞTİRİCİ>:<AÇIKLAMA>",
            "<GELİŞTİRİCİ:<AÇIKLAMA>",
            "'<GELİŞTİRİCİ>:<AÇIKLAMA>",
            "%<GELİŞTİRİCİ>:<AÇIKLAMA>",
            &format!("{}:<GELİŞTİRİCİ>:<AÇIKLAMA>", "X".repeat(40)),
        ] {
            assert!(set_request_pattern(&d.0, bad).is_err(), "{bad}");
        }
        assert_eq!(dosya_json(&d), json!({ "requestPattern": p }));
        set_request_pattern(&d.0, "").unwrap();
        assert_eq!(dosya_json(&d), json!({}));
    }

    #[test]
    fn gecersiz_ad_reddedilir() {
        let d = Gecici::new("ad");
        for ad in ["mücahid", "A B", "ON_UC_KARAKTER", "A':B"] {
            assert!(set_developer(&d.0, ad).is_err(), "{ad}");
        }
        assert_eq!(set_developer(&d.0, "").unwrap(), "");
    }

    #[test]
    fn varsayilana_donulur_ve_bozuk_dosya_ezilmez() {
        let d = Gecici::new("sifirla");
        set_developer(&d.0, "ALI").unwrap();
        for c in [None, Some("A"), Some("B")] {
            set_rule(&d.0, c, if c.is_none() { "OCCURS" } else { "DEBUG_OFF" }, false).unwrap();
        }
        reset_rules(&d.0, Some("A")).unwrap();
        assert_eq!(dosya_json(&d)["customers"], json!({ "B": { "rulesOff": ["DEBUG_OFF"] } }));
        reset_rules(&d.0, None).unwrap();
        assert_eq!(dosya_json(&d), json!({ "developer": "ALI" }));

        fs::write(d.0.join("ayarlar.json"), "{ bozuk").unwrap();
        assert!(read(&d.0).hata.is_some());
        assert!(set_rule(&d.0, None, "OCCURS", false).is_err() && set_developer(&d.0, "X").is_err());
        assert_eq!(fs::read_to_string(d.0.join("ayarlar.json")).unwrap(), "{ bozuk");
        reset_rules(&d.0, None).unwrap();
        assert_eq!(fs::read_to_string(d.0.join("ayarlar.json.bozuk")).unwrap(), "{ bozuk");
        assert!(read(&d.0).hata.is_none());
    }
}
