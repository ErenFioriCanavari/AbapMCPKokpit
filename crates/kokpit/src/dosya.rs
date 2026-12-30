//! Dosya yardımcıları: JSONC okuma, .env okuma/yazma, yedek alma.

use std::fs;
use std::io::Write;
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

/// .env'deki açık/kapalı değer. vsp-baslat'taki okumayla aynı: true/1, sonda açıklama olabilir.
pub fn is_true(value: &str) -> bool {
    let v = value.split(" #").next().unwrap_or("").trim().trim_matches(['"', '\'']);
    v.eq_ignore_ascii_case("true") || v == "1"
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

pub fn is_secret_key(k: &str) -> bool {
    let u = k.to_uppercase();
    ["PASS", "SECRET", "TOKEN", "KEY"].iter().any(|s| u.contains(s))
}

/// Ekranda gösterilecek satırda şifre benzeri anahtarın değerini gizler (`ANAHTAR=değer` veya `"anahtar": değer`).
pub fn mask_secret(line: &str) -> String {
    match line.find(['=', ':']) {
        Some(i) if is_secret_key(&line[..i]) && !line[i + 1..].trim().is_empty() => format!("{}***", &line[..=i]),
        _ => line.to_string(),
    }
}

pub fn read_env(path: &Path) -> EnvFile {
    parse_env(&read_text(path).unwrap_or_default())
}

pub fn parse_env(text: &str) -> EnvFile {
    let mut e = EnvFile { values: vec![], has_plain_password: false };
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

/// Dosyayı yarım kalmayacak biçimde yazar: önce yanındaki geçici dosyaya, sonra ad değiştirerek yerine.
/// Hata olursa eski dosya olduğu gibi kalır.
pub fn write_safe(path: &Path, content: &str) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".kokpit-gecici");
    let tmp = path.with_file_name(name);
    let result = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(content.as_bytes()).and_then(|_| f.sync_all()))
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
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
    write_safe(path, &lines.join(eol)).map_err(|e| format!(".env yazılamadı: {e}"))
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

/// Her dosya için tutulan yedek sayısı.
const KEEP_BACKUPS: usize = 20;

pub struct BackupFile {
    pub name: String,
    pub time: String,
    /// Aynı saniyede alınan yedeklerde sıra numarası (ilki 1).
    seq: u32,
    pub file: String,
}

/// `<zaman>-<dosya>` veya `<zaman>-<sıra>-<dosya>` biçimindeki adı çözer; başka dosyalar yedek sayılmaz.
fn parse_backup_name(name: &str) -> Option<BackupFile> {
    let (time, rest) = (name.get(..15)?, name.get(15..)?.strip_prefix('-')?);
    if !time.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() }) {
        return None;
    }
    let (seq, file) = match rest.split_once('-') {
        Some((n, f)) if n.bytes().all(|b| b.is_ascii_digit()) => (n.parse().ok()?, f),
        _ => (1, rest),
    };
    let known = [".env", ".mcp.json", "config.json", "CLAUDE.md", "AGENTS.md", "settings.local.json"].contains(&file) || file.ends_with(".code-workspace");
    known.then(|| BackupFile { name: name.into(), time: time.into(), seq, file: file.into() })
}

/// Klasördeki yedekler, en yeni önce.
pub fn backups(dir: &Path) -> Vec<BackupFile> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<_> = entries.flatten().filter_map(|e| parse_backup_name(e.file_name().to_str()?)).collect();
    list.sort_by(|a, b| (&b.time, b.seq, &b.file).cmp(&(&a.time, a.seq, &a.file)));
    list
}

/// Dosyayı değiştirmeden önce `_kokpit\yedek\<müşteri>\<zaman>-<dosya>` olarak kopyalar.
pub fn backup(kokpit_dir: &Path, customer: &str, file: &Path) -> Result<PathBuf, String> {
    let dir = kokpit_dir.join("yedek").join(customer);
    fs::create_dir_all(&dir).map_err(|e| format!("Yedek klasörü oluşturulamadı: {e}"))?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("dosya");
    let time = timestamp();
    let mut dest = dir.join(format!("{time}-{name}"));
    let mut seq = 2;
    while dest.exists() {
        dest = dir.join(format!("{time}-{seq}-{name}"));
        seq += 1;
    }
    fs::copy(file, &dest).map_err(|e| format!("Yedek alınamadı: {e}"))?;
    // Eskileri temizle. Silinemezse sorun değil, sonraki yedekte yeniden denenir.
    for old in backups(&dir).iter().filter(|b| b.file == name).skip(KEEP_BACKUPS) {
        let _ = fs::remove_file(dir.join(&old.name));
    }
    Ok(dest)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// Test bitince silinen geçici klasör.
    pub(crate) struct Gecici(pub(crate) PathBuf);
    impl Gecici {
        pub(crate) fn new(ad: &str) -> Self {
            // Testler paralel çalışır: aynı adı kullanan iki test aynı klasörü paylaşmasın.
            static SIRA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let sira = SIRA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("kokpit-test-{}-{sira}-{ad}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            Gecici(d)
        }
    }
    impl Drop for Gecici {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn guvenli_yazma_gecici_dosya_birakmaz() {
        let d = Gecici::new("yaz");
        let f = d.0.join(".env");
        write_safe(&f, "bir").unwrap();
        write_safe(&f, "iki").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "iki");
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    }

    #[test]
    fn yazma_basarisizsa_eski_dosya_kalir() {
        let d = Gecici::new("kilit");
        let f = d.0.join(".mcp.json");
        fs::write(&f, "eski").unwrap();
        let kilit = fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        assert!(write_safe(&f, "yeni").is_err());
        drop(kilit);
        assert_eq!(fs::read_to_string(&f).unwrap(), "eski");
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
    }

    #[test]
    fn env_degeri_degisir_gerisi_aynen_kalir() {
        let d = Gecici::new("env");
        let f = d.0.join(".env");
        fs::write(&f, "\u{feff}SAP_READ_ONLY=false\r\n# not\r\nSAP_USER=a\r\n").unwrap();
        set_env_value(&f, "SAP_READ_ONLY", "true").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "\u{feff}SAP_READ_ONLY=true\r\n# not\r\nSAP_USER=a\r\n");
        set_env_value(&f, "YENI", "1").unwrap();
        assert!(fs::read_to_string(&f).unwrap().ends_with("SAP_USER=a\r\nYENI=1\r\n"));
    }

    #[test]
    fn env_sifreyi_dondurmez() {
        let d = Gecici::new("sifre");
        let f = d.0.join(".env");
        fs::write(&f, "SAP_USER=a\nSAP_PASSWORD=gizli\n").unwrap();
        let e = read_env(&f);
        assert!(e.has_plain_password);
        assert_eq!(e.get("SAP_USER"), Some("a"));
        assert_eq!(e.get("SAP_PASSWORD"), None);
    }

    #[test]
    fn yorumlu_json_okunur() {
        let v = parse_jsonc("{ // yorum\n \"url\": \"https://x//y\", /* blok */ \"l\": [1, 2,],\n}").unwrap();
        assert_eq!(v["url"], "https://x//y");
        assert_eq!(v["l"].as_array().unwrap().len(), 2);
        assert!(parse_jsonc("{ bozuk").is_none());
    }

    #[test]
    fn son_yirmi_yedek_kalir_digerlerine_dokunulmaz() {
        let d = Gecici::new("temizlik");
        let y = d.0.join("yedek").join("M");
        fs::create_dir_all(&y).unwrap();
        for i in 10..35 {
            fs::write(y.join(format!("20200101-0000{i}-.env")), i.to_string()).unwrap();
        }
        for ad in ["20200101-000001-.mcp.json", ".mcp.json", "20200101-000001-not.txt", "elle-.env"] {
            fs::write(y.join(ad), "x").unwrap();
        }
        let f = d.0.join(".env");
        fs::write(&f, "yeni").unwrap();
        let (a, b) = (backup(&d.0, "M", &f).unwrap(), backup(&d.0, "M", &f).unwrap());
        assert!(a != b && a.exists() && b.exists());
        let env: Vec<_> = backups(&y).into_iter().filter(|b| b.file == ".env").collect();
        assert_eq!(env.len(), 20);
        assert_eq!(env[19].time, "20200101-000017");
        assert_eq!(fs::read_dir(&y).unwrap().count(), 24);
    }

    #[test]
    fn workspace_yedegi_taninir() {
        let f = |ad: &str| parse_backup_name(ad).map(|b| (b.seq, b.file));
        assert_eq!(f("20260101-100000-A-B.code-workspace"), Some((1, "A-B.code-workspace".into())));
        assert_eq!(f("20260101-100000-3-A-B.code-workspace"), Some((3, "A-B.code-workspace".into())));
        assert_eq!(f("20260101-100000-2-.env"), Some((2, ".env".into())));
        assert_eq!(f("20260101-100000-README.md"), None);
    }

    #[test]
    fn yedek_ayni_icerikle_alinir() {
        let d = Gecici::new("yedek");
        let f = d.0.join(".env");
        fs::write(&f, "x").unwrap();
        let y = backup(&d.0, "Musteri", &f).unwrap();
        assert!(y.starts_with(d.0.join("yedek").join("Musteri")));
        assert_eq!(fs::read_to_string(y).unwrap(), "x");
    }
}
