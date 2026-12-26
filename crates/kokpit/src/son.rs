//! `_kokpit\son.json`: her müşterinin Kokpit'ten en son ne zaman ve hangi uygulamayla açıldığı.
//! Yalnızca açılış ekranının sırası içindir; silinirse kayıp yoktur.

use crate::dosya;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Last {
    pub zaman: i64,
    #[serde(default)]
    pub uygulama: Option<String>,
}

/// Dosya yoksa veya bozuksa boş döner.
pub fn read(kokpit_dir: &Path) -> BTreeMap<String, Last> {
    dosya::read_text(&kokpit_dir.join("son.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Uygulama verilmezse önceki uygulama kalır: müşteriyi doğrudan açmak "son uygulama"yı unutturmaz.
pub fn record(kokpit_dir: &Path, customer: &str, app: Option<&str>, now_ms: i64) -> Result<(), String> {
    let mut m = read(kokpit_dir);
    let app = app.map(String::from).or_else(|| m.get(customer).and_then(|l| l.uygulama.clone()));
    m.insert(customer.into(), Last { zaman: now_ms, uygulama: app });
    let text = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())? + "\n";
    dosya::write_safe(&kokpit_dir.join("son.json"), &text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn son_calisma_kaydedilir() {
        let d = Gecici::new("son");
        assert!(read(&d.0).is_empty());
        record(&d.0, "A", Some("zmm"), 10).unwrap();
        record(&d.0, "B", None, 20).unwrap();
        record(&d.0, "A", None, 30).unwrap();
        let m = read(&d.0);
        assert_eq!(m["A"], Last { zaman: 30, uygulama: Some("zmm".into()) });
        assert_eq!(m["B"], Last { zaman: 20, uygulama: None });
        // Bozuk dosya açılışı engellemez, sonraki kayıtta yenilenir.
        std::fs::write(d.0.join("son.json"), "{bozuk").unwrap();
        assert!(read(&d.0).is_empty());
        record(&d.0, "A", None, 40).unwrap();
        assert_eq!(read(&d.0).len(), 1);
    }
}
