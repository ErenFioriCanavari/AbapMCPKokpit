//! Yedekleri listeleme, mevcut dosyayla farkını gösterme ve geri yükleme.

use crate::{adt, dosya, musteri};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Backup {
    /// Yedek dosyasının adı (geri yüklemede kimlik olarak kullanılır).
    pub ad: String,
    /// 20261224-153012
    pub zaman: String,
    /// `.env`, `.mcp.json`, `config.json` (sap-adt) veya workspace dosyası
    pub dosya: String,
}

#[derive(Serialize)]
pub struct DiffLine {
    /// "+" geri yüklenince gelir, "-" gider, " " aynı kalır.
    pub tur: char,
    pub metin: String,
}

#[derive(Serialize)]
pub struct Diff {
    pub satirlar: Vec<DiffLine>,
    pub ayni: bool,
    pub uyarilar: Vec<String>,
}

pub fn list(kokpit_dir: &Path, id: &str) -> Vec<Backup> {
    dosya::backups(&kokpit_dir.join("yedek").join(id))
        .into_iter()
        .map(|b| Backup { ad: b.name, zaman: b.time, dosya: b.file })
        .collect()
}

struct Source {
    text: String,
    file: String,
    target: PathBuf,
}

/// Yedeği okur ve geri yüklenebilir olduğunu denetler.
fn load(mcp_dir: &Path, kokpit_dir: &Path, id: &str, name: &str) -> Result<Source, String> {
    musteri::find(mcp_dir, id)?;
    let dir = kokpit_dir.join("yedek").join(id);
    // Ad listeden gelmeli: başka bir yolun okunmasını engeller.
    let b = dosya::backups(&dir).into_iter().find(|b| b.name == name).ok_or("Yedek bulunamadı.")?;
    let dir_target = mcp_dir.join(id);
    let target = match b.file.as_str() {
        "config.json" => adt::config_path(&dir_target),
        "settings.local.json" => dir_target.join(".claude").join(&b.file),
        _ => dir_target.join(&b.file),
    };
    let path = dir.join(&b.name);
    let text = dosya::read_text(&path).ok_or("Yedek okunamadı.")?;
    if b.file == ".mcp.json" {
        let ok = serde_json::from_str::<Value>(&text).is_ok_and(|v| v["mcpServers"].is_object());
        if !ok {
            return Err("Yedek geçerli bir .mcp.json değil; geri yüklenemez.".into());
        }
    } else if b.file == "config.json" {
        adt::parse(&text)?;
        if !target.exists() {
            return Err("Bu müşteri artık sap-adt sunucusunu kullanmıyor; bu yedek geri yüklenemez.".into());
        }
    } else if b.file.ends_with(".code-workspace") {
        if !target.exists() {
            return Err(format!("{} artık yok; bu yedek geri yüklenemez.", b.file));
        }
        if !dosya::parse_jsonc(&text).is_some_and(|v| v["folders"].is_array()) {
            return Err("Yedek geçerli bir workspace dosyası değil; geri yüklenemez.".into());
        }
    } else if b.file == ".env" && dosya::read_env(&path).has_plain_password {
        return Err("Yedekte açık şifre var; geri yüklenemez.".into());
    }
    Ok(Source { text, file: b.file, target })
}

/// Satır satır fark, şifreler gizlenerek.
fn line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    lines(old, new).into_iter().map(|(tur, s)| DiffLine { tur, metin: dosya::mask_secret(s) }).collect()
}

/// Bundan büyük parçalar satır satır karşılaştırılmaz (tablo belleği): eskisi silinmiş, yenisi eklenmiş gösterilir.
const MAX_CELLS: usize = 16_000_000;

/// Satır satır fark (en uzun ortak alt dizi). Baştaki ve sondaki aynı satırlar tabloya girmez.
pub fn lines<'a>(old: &'a str, new: &'a str) -> Vec<(char, &'a str)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let same = |s: &[&'a str]| s.iter().map(|x| (' ', *x)).collect::<Vec<_>>();
    let mut out = same(&a[..head]);
    out.extend(middle(&a[head..a.len() - tail], &b[head..b.len() - tail]));
    out.extend(same(&a[a.len() - tail..]));
    out
}

fn middle<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(char, &'a str)> {
    if a.len().saturating_mul(b.len()) > MAX_CELLS {
        return a.iter().map(|s| ('-', *s)).chain(b.iter().map(|s| ('+', *s))).collect();
    }
    let mut t = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push((' ', a[i]));
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || t[i + 1][j] >= t[i][j + 1]) {
            out.push(('-', a[i]));
            i += 1;
        } else {
            out.push(('+', b[j]));
            j += 1;
        }
    }
    out
}

/// .mcp.json içinde geçen ama diskte olmayan program dosyaları (ör. kaldırılmış eski başlatıcı).
fn missing_files(json: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let mut out: Vec<String> = Vec::new();
    for srv in v["mcpServers"].as_object().into_iter().flat_map(|m| m.values()) {
        let args = srv["args"].as_array().into_iter().flatten();
        for p in std::iter::once(&srv["command"]).chain(args).filter_map(Value::as_str) {
            let l = p.to_lowercase();
            let program = l.ends_with(".exe") || l.ends_with(".js");
            if program && Path::new(p).is_absolute() && !Path::new(p).exists() && !out.iter().any(|x| x == p) {
                out.push(p.to_string());
            }
        }
    }
    out
}

pub fn diff(mcp_dir: &Path, kokpit_dir: &Path, id: &str, name: &str) -> Result<Diff, String> {
    let s = load(mcp_dir, kokpit_dir, id, name)?;
    let current = dosya::read_text(&s.target).unwrap_or_default();
    let satirlar = line_diff(&current, &s.text);
    let ayni = satirlar.iter().all(|l| l.tur == ' ');
    let mut uyarilar = Vec::new();
    if s.file == ".mcp.json" {
        for p in missing_files(&s.text) {
            uyarilar.push(format!("Bu dosya artık yok, bağlantı açılmaz: {p}"));
        }
    } else if s.file == ".env" {
        let ro = |t: &str| dosya::parse_env(t).get("SAP_READ_ONLY").is_some_and(dosya::is_true);
        if ro(&current) && !ro(&s.text) {
            uyarilar.push("Salt okunur kapanır: Claude bu sistemde yazabilir hale gelir.".into());
        }
    } else if s.file == "config.json" {
        let writable = |t: &str| -> Vec<String> {
            let v: Value = serde_json::from_str(t).unwrap_or(Value::Null);
            let list = v["systems"].as_object().into_iter().flatten();
            list.filter(|(_, s)| v["readOnly"] != true && s["readOnly"] == false).map(|(n, _)| n.clone()).collect()
        };
        let before = writable(&current);
        for n in writable(&s.text).iter().filter(|n| !before.contains(n)) {
            uyarilar.push(format!("Salt okunur kapanır: Claude {n} sisteminde yazabilir hale gelir."));
        }
    }
    Ok(Diff { satirlar, ayni, uyarilar })
}

/// Yedeği geri yükler; önce mevcut dosyanın yedeğini alır.
pub fn restore(mcp_dir: &Path, kokpit_dir: &Path, id: &str, name: &str) -> Result<String, String> {
    let s = load(mcp_dir, kokpit_dir, id, name)?;
    if s.target.exists() {
        if s.file == ".env" && dosya::read_env(&s.target).has_plain_password {
            return Err("Mevcut .env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra şifre satırını silin.".into());
        }
        dosya::backup(kokpit_dir, id, &s.target)?;
    }
    dosya::write_safe(&s.target, &s.text).map_err(|e| format!("{} yazılamadı: {e}", s.file))?;
    Ok(s.file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use std::fs;

    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let k = d.0.join("_kokpit");
        let (m, y) = (d.0.join("A"), k.join("yedek").join("A"));
        fs::create_dir_all(&m).unwrap();
        fs::create_dir_all(&y).unwrap();
        (d, m, y)
    }

    #[test]
    fn fark_gosterilir_ve_geri_yuklenir() {
        let (d, m, y) = kur("geri");
        let k = d.0.join("_kokpit");
        fs::write(m.join(".env"), "SAP_URL=a\nSAP_READ_ONLY=true\n").unwrap();
        fs::write(y.join("20260101-100000-.env"), "SAP_URL=a\nSAP_READ_ONLY=false\n").unwrap();
        let f = diff(&d.0, &k, "A", "20260101-100000-.env").unwrap();
        let s: Vec<String> = f.satirlar.iter().map(|l| format!("{}{}", l.tur, l.metin)).collect();
        assert_eq!(s, [" SAP_URL=a", "-SAP_READ_ONLY=true", "+SAP_READ_ONLY=false"]);
        assert!(!f.ayni && f.uyarilar.len() == 1);

        restore(&d.0, &k, "A", "20260101-100000-.env").unwrap();
        assert_eq!(fs::read_to_string(m.join(".env")).unwrap(), "SAP_URL=a\nSAP_READ_ONLY=false\n");
        assert!(diff(&d.0, &k, "A", "20260101-100000-.env").unwrap().ayni);
        // Geri yüklemeden önceki hâl en yeni yedek olarak durur.
        let l = list(&k, "A");
        assert_eq!(l.len(), 2);
        assert!(fs::read_to_string(y.join(&l[0].ad)).unwrap().contains("SAP_READ_ONLY=true"));
    }

    #[test]
    fn workspace_geri_yuklenir() {
        let (d, m, y) = kur("ws");
        let k = d.0.join("_kokpit");
        for ad in ["A.code-workspace", "B.code-workspace"] {
            fs::write(y.join(format!("20260101-100000-{ad}")), r#"{"folders":[]}"#).unwrap();
        }
        fs::write(m.join("A.code-workspace"), r#"{"folders":[1]}"#).unwrap();
        restore(&d.0, &k, "A", "20260101-100000-A.code-workspace").unwrap();
        assert_eq!(fs::read_to_string(m.join("A.code-workspace")).unwrap(), r#"{"folders":[]}"#);
        assert!(restore(&d.0, &k, "A", "20260101-100000-B.code-workspace").is_err());
        assert!(!m.join("B.code-workspace").exists());
    }

    #[test]
    fn uygunsuz_yedek_reddedilir() {
        let (d, m, y) = kur("red");
        let k = d.0.join("_kokpit");
        fs::write(m.join(".env"), "SAP_URL=a\n").unwrap();
        fs::write(m.join("gizli.txt"), "x").unwrap();
        fs::write(y.join("20260101-100000-.env"), "SAP_PASSWORD=x\n").unwrap();
        fs::write(y.join("20260101-100000-.mcp.json"), "{ bozuk").unwrap();
        for ad in ["20260101-100000-.env", "20260101-100000-.mcp.json", "..\\..\\..\\A\\gizli.txt", "yok"] {
            assert!(diff(&d.0, &k, "A", ad).is_err(), "{ad}");
            assert!(restore(&d.0, &k, "A", ad).is_err(), "{ad}");
        }
        assert_eq!(fs::read_to_string(m.join(".env")).unwrap(), "SAP_URL=a\n");
        assert!(!m.join(".mcp.json").exists());
    }

    #[test]
    fn eksik_program_uyarilir_ve_sifre_maskelenir() {
        let (d, _, y) = kur("eksik");
        let k = d.0.join("_kokpit");
        let j = r#"{"mcpServers":{"S":{"command":"C:\\yok\\node.exe","args":["C:\\yok\\vsp-baslat.js","ZPP"]}}}"#;
        fs::write(y.join("20260101-100000-.mcp.json"), j).unwrap();
        assert_eq!(diff(&d.0, &k, "A", "20260101-100000-.mcp.json").unwrap().uyarilar.len(), 2);
        let f = line_diff("SAP_PASSWORD=gizli\n", "\"SAP_TOKEN\": \"gizli\"\n");
        assert!(f.iter().all(|l| !l.metin.contains("gizli")));
    }
}
