//! Arayüz dili. Mesajlar kodda Türkçedir; ekranda gösterilirken `ui/dil.js` bu sözlükle çevirir.
//! Yalnızca doğrudan Windows'a veya dosyaya yazılan birkaç metin burada çevrilir.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

const DICT: &str = include_str!("../sablon/en.json");
static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(lang: &str) {
    ENGLISH.store(lang == "en", Ordering::Relaxed);
}

pub fn json() -> Value {
    if ENGLISH.load(Ordering::Relaxed) {
        json!({ "dil": "en", "sozluk": dict() })
    } else {
        json!({ "dil": "tr" })
    }
}

fn dict() -> Value {
    serde_json::from_str(DICT).unwrap_or(Value::Null)
}

/// Seçili dildeki karşılık; sözlükte yoksa metnin kendisi.
pub fn tr(text: &str) -> String {
    if !ENGLISH.load(Ordering::Relaxed) {
        return text.into();
    }
    dict()["mesaj"][text].as_str().unwrap_or(text).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sozluk_gecerli() {
        let d = dict();
        let n = |s: &str| s.matches('{').count();
        for part in ["arayuz", "mesaj"] {
            for (k, v) in d[part].as_object().unwrap() {
                let v = v.as_str().unwrap();
                assert!(!v.trim().is_empty(), "{k}");
                // Çeviride kullanılan her değer kaynak metinde de bulunmalı.
                for i in n(k)..9 {
                    assert!(!v.contains(&format!("{{{i}}}")) && !v.contains(&format!("{{{i}:")), "{k} -> {v}");
                }
            }
        }
        assert!(d["mesaj"]["Proje klasörünü seçin"].is_string());
    }
}
