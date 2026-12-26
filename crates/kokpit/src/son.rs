//! `_kokpit\son.json`: her müşterinin Kokpit'ten en son ne zaman açıldığı.
//! Yalnızca açılış ekranının sırası içindir; silinirse kayıp yoktur.

use crate::dosya;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Last {
    pub zaman: i64,
}

/// Dosya yoksa veya bozuksa boş döner.
pub fn read(kokpit_dir: &Path) -> BTreeMap<String, Last> {
    dosya::read_text(&kokpit_dir.join("son.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn record(kokpit_dir: &Path, customer: &str, now_ms: i64) -> Result<(), String> {
    let mut m = read(kokpit_dir);
    m.insert(customer.into(), Last { zaman: now_ms });
    save(kokpit_dir, &m)
}

/// Müşterinin kaydını yeni ada taşır; `new` yoksa siler.
pub fn move_customer(kokpit_dir: &Path, old: &str, new: Option<&str>) -> Result<(), String> {
    let mut m = read(kokpit_dir);
    let Some(l) = m.remove(old) else { return Ok(()) };
    if let Some(n) = new {
        m.insert(n.into(), l);
    }
    save(kokpit_dir, &m)
}

fn save(kokpit_dir: &Path, m: &BTreeMap<String, Last>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())? + "\n";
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
        record(&d.0, "A", 10).unwrap();
        record(&d.0, "B", 20).unwrap();
        record(&d.0, "A", 30).unwrap();
        let m = read(&d.0);
        assert_eq!(m["A"], Last { zaman: 30 });
        assert_eq!(m["B"], Last { zaman: 20 });
        // Bozuk dosya açılışı engellemez, sonraki kayıtta yenilenir.
        std::fs::write(d.0.join("son.json"), "{bozuk").unwrap();
        assert!(read(&d.0).is_empty());
        record(&d.0, "A", 40).unwrap();
        assert_eq!(read(&d.0).len(), 1);
    }
}
