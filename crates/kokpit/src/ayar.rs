//! `_kokpit\ayarlar.json`: geliştirici adı ve kapatılan kurallar. sap-adt sunucusu bu dosyayı okur.
//! Kokpit'in görünümü (`theme`) de buradadır; sunucu onu kullanmaz.
//! Yalnızca varsayılandan (bütün kurallar açık) farklı seçimler yazılır; dosya yoksa hepsi açıktır.

use crate::dosya;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Sunucu paketindeki kural listesinin kopyası (`derle.ps1` tazeler).
const CATALOG: &str = include_str!("../sablon/rules-catalog.json");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub gelistirici: String,
    /// "light" | "dark"; boşsa Windows'un teması.
    pub tema: String,
    /// rules-catalog.json içeriği: `categories` ve `rules`.
    pub katalog: Value,
    pub rules_off: Vec<String>,
    /// Ana sayfada gösterilmeyen kalan haklar: `<araç>/<sınır>`. Listede olmayan gösterilir.
    pub usage_hidden: Vec<String>,
    /// `{ "<müşteri>": { "rulesOff": [], "rulesOn": [] } }`
    pub customers: Value,
    /// Dosya okunamadıysa nedeni; sunucu bu durumda bütün kuralları açık sayar.
    pub hata: Option<String>,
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
        tema: v["theme"].as_str().filter(|t| ["light", "dark"].contains(t)).unwrap_or("").to_string(),
        katalog: catalog(),
        rules_off: ids(&v["rulesOff"]),
        usage_hidden: ids(&v["usageHidden"]),
        customers: if v["customers"].is_object() { v["customers"].clone() } else { json!({}) },
        hata,
    }
}

/// Request açıklamasında `:<ad>:` olarak geçen ad. Boş verilirse silinir.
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

/// Müşterinin kural istisnalarını yeni ada taşır; `new` yoksa siler.
pub fn move_customer(kokpit_dir: &Path, old: &str, new: Option<&str>) -> Result<(), String> {
    let mut v = load(kokpit_dir)?;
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
/// Geliştirici adı kalır. Dosya bozuksa kopyası `ayarlar.json.bozuk` olarak saklanır.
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
    use crate::dosya::tests::Gecici;

    fn dosya_json(d: &Gecici) -> Value {
        serde_json::from_str(&fs::read_to_string(d.0.join("ayarlar.json")).unwrap()).unwrap()
    }

    #[test]
    fn katalog_eksiksiz() {
        let k = catalog();
        let rules = k["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 43);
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
