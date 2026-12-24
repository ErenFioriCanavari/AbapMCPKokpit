//! Dosya yardımcıları: JSONC okuma, .env okuma/yazma, yedek alma.

use std::fs;
use std::path::{Path, PathBuf};

pub fn read_text(path: &Path) -> Option<String> {
    let s = fs::read_to_string(path).ok()?;
    Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
}

/// Yorumlu JSON (workspace dosyaları): yorumları ve sondaki virgülleri temizleyip okur.
pub fn parse_jsonc(text: &str) -> Option<serde_json::Value> {
    if let Ok(v) = serde_json::from_str(text) {
        return Some(v);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut in_str) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        let n = chars.get(i + 1).copied().unwrap_or('\0');
        if in_str {
            out.push(c);
            if c == '\\' {
                out.push(n);
                i += 1;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == '/' && n == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            out.push('\n');
        } else if c == '/' && n == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 1;
        } else {
            out.push(c);
        }
        i += 1;
    }
    // Sondaki virgüller: `,` ardından yalnızca boşluk ve `}` / `]`
    let mut cleaned = String::with_capacity(out.len());
    let oc: Vec<char> = out.chars().collect();
    for (k, &c) in oc.iter().enumerate() {
        if c == ',' {
            let next = oc[k + 1..].iter().find(|x| !x.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        cleaned.push(c);
    }
    serde_json::from_str(&cleaned).ok()
}

/// .env satırları. Şifre benzeri anahtarların değeri döndürülmez; yalnızca dolu olup olmadığı bildirilir.
pub struct EnvFile {
    pub values: Vec<(String, String)>,
    pub has_plain_password: bool,
}

impl EnvFile {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

fn is_secret_key(k: &str) -> bool {
    let u = k.to_uppercase();
    ["PASS", "SECRET", "TOKEN", "KEY"].iter().any(|s| u.contains(s))
}

pub fn read_env(path: &Path) -> EnvFile {
    let mut e = EnvFile { values: vec![], has_plain_password: false };
    let Some(text) = read_text(path) else { return e };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(idx) = line.find('=') else { continue };
        if idx == 0 {
            continue;
        }
        let key = line[..idx].trim().to_string();
        let val = line[idx + 1..].trim().trim_matches('"').to_string();
        if is_secret_key(&key) {
            if !val.is_empty() {
                e.has_plain_password = true;
            }
            continue;
        }
        e.values.push((key, val));
    }
    e
}

/// .env içinde tek bir anahtarı ayarlar; diğer satırlar (BOM ve satır sonları dahil) aynen kalır.
pub fn set_env_value(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!(".env okunamadı: {e}"))?;
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut found = false;
    let mut lines: Vec<String> = raw
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .map(|l| {
            let t = l.trim_start_matches('\u{feff}').trim_start();
            if t.split('=').next().map(str::trim) == Some(key) && t.contains('=') {
                found = true;
                let bom = if l.starts_with('\u{feff}') { "\u{feff}" } else { "" };
                format!("{bom}{key}={value}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        if lines.last().map(|l| l.is_empty()).unwrap_or(false) {
            lines.pop();
            lines.push(format!("{key}={value}"));
            lines.push(String::new());
        } else {
            lines.push(format!("{key}={value}"));
        }
    }
    fs::write(path, lines.join(eol)).map_err(|e| format!(".env yazılamadı: {e}"))
}

/// Yerel saatle zaman damgası: 20261224-153012
pub fn timestamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe {
        let mut st = std::mem::zeroed();
        GetLocalTime(&mut st);
        st
    };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Dosyayı değiştirmeden önce `_kokpit\yedek\<müşteri>\<zaman>-<dosya>` olarak kopyalar.
pub fn backup(kokpit_dir: &Path, customer: &str, file: &Path) -> Result<PathBuf, String> {
    let dir = kokpit_dir.join("yedek").join(customer);
    fs::create_dir_all(&dir).map_err(|e| format!("Yedek klasörü oluşturulamadı: {e}"))?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("dosya");
    let dest = dir.join(format!("{}-{}", timestamp(), name));
    fs::copy(file, &dest).map_err(|e| format!("Yedek alınamadı: {e}"))?;
    Ok(dest)
}
