//! Programın yeri ve seçilen proje klasörü.
//!
//! Program `C:\Program Files\SAP Kokpit` içindedir ve herkes için aynıdır. Kullanıcıya, müşterilere ve bu
//! bilgisayara özel her şey proje klasöründedir (`_kokpit`: ayarlar, yedekler, kullanım geçmişi).
//! 1.7 ve öncesinde program da `<proje>\_kokpit\bin` içindeydi; oradan geçiş de buradadır.

use crate::{adt::SERVER_FILE, ayar, dosya, duzenle, gecmis, guncelle, tasi};
use std::fs;
use std::path::{Path, PathBuf};

const HISTORY: &str = "kullanim-gecmisi.json";
const OLD_LINE: &str = "`_kokpit`, SAP Kokpit uygulamasıdır.";
const NEW_LINE: &str = "`_kokpit`, SAP Kokpit'in ayarları ve yedekleridir.";

fn own_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Başlatıcı ve sunucu yanında mı? Tek başına duran bir Kokpit.exe (ör. geliştirme derlemesi) kurulu sayılmaz.
fn complete(dir: &Path) -> bool {
    ["vsp-baslat.exe", SERVER_FILE].iter().all(|f| dir.join(f).is_file())
}

/// `vsp-baslat.exe`, sap-adt sunucusu ve `tools\vsp\vsp.exe` buradadır; müşteri ayarlarına bu yol yazılır.
pub fn program_dir(kokpit: &Path) -> PathBuf {
    if cfg!(test) {
        return kokpit.join("bin");
    }
    own_dir().filter(|d| complete(d)).unwrap_or_else(|| {
        PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join("SAP Kokpit")
    })
}

/// Bu Kokpit hâlâ proje klasörünün içinden mi çalışıyor (1.7 ve öncesinin düzeni)?
pub fn old_layout(mcp: &Path) -> bool {
    let real = |p: PathBuf| p.canonicalize().ok();
    !mcp.as_os_str().is_empty() && own_dir().and_then(real).is_some_and(|d| real(mcp.join("_kokpit").join("bin")) == Some(d))
}

/// Kurulum sihirbazının seçtirdiği klasörü hazırlar: `Kokpit.exe --kur <klasör> [geliştirici adı]`.
pub fn prepare(folder: &str, developer: Option<&str>) -> Result<PathBuf, String> {
    let before = kasa::project_dir();
    let root = prepare_in(folder, developer)?;
    kasa::set_project_dir(&root)?;
    if let Ok(exe) = std::env::current_exe() {
        for old in before.iter().chain([&root]) {
            guncelle::retarget_shortcuts(&tasi::exe_of(old), &exe);
        }
        let _ = guncelle::desktop_shortcut(&exe); // kısayol olmasa da Başlat menüsünden açılır
    }
    Ok(root)
}

fn prepare_in(folder: &str, developer: Option<&str>) -> Result<PathBuf, String> {
    let none = Path::new("");
    let root = if tasi::scan(none, folder)?.kokler.iter().any(|k| Path::new(&k.yol) == Path::new(folder.trim())) {
        tasi::connect(none, folder)?
    } else {
        tasi::fresh(none, folder)?
    };
    if let Some(d) = developer {
        ayar::set_developer(&root.join("_kokpit"), d)?;
    }
    Ok(root)
}

/// Proje klasöründe önceki düzenden kalanları yeni yere göre düzeltir. Her açılışta çalışır; yapılacak iş yoksa yazmaz.
pub fn adopt(mcp: &Path, kokpit: &Path) {
    if old_layout(mcp) {
        return; // kurulum henüz tamamlanmadı; eski yollar geçerli
    }
    let program = program_dir(kokpit);
    if complete(&program) {
        tasi::fix_program(mcp, &program);
    }
    let agents = mcp.join("AGENTS.md");
    if let Some(t) = dosya::read_text(&agents).filter(|t| t.contains(OLD_LINE)) {
        let _ = dosya::write_safe(&agents, &t.replace(OLD_LINE, NEW_LINE));
    }
    if std::env::var_os("SAP_KOKPIT_MCP").is_none() {
        let old = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("SAP-Kokpit");
        adopt_history(&old, &gecmis::data_dir(kokpit));
    }
}

/// Kullanım geçmişi eskiden kullanıcı profilindeydi. Kopya doğrulanmadan eskisi silinmez.
fn adopt_history(old: &Path, new: &Path) {
    let (from, to) = (old.join(HISTORY), new.join(HISTORY));
    if from.is_file() && !to.exists() && copy_history(old, new).is_ok() && fs::read(&from).ok() == fs::read(&to).ok() {
        let _ = fs::remove_file(from);
    }
}

/// Başka bir proje klasörüne geçilince kullanım geçmişi de oraya kopyalanır.
pub fn copy_history(old: &Path, new: &Path) -> std::io::Result<()> {
    let (from, to) = (old.join(HISTORY), new.join(HISTORY));
    if from.is_file() && !to.exists() {
        fs::create_dir_all(new)?;
        fs::copy(from, to)?;
    }
    Ok(())
}

/// Önceki sürümün proje klasöründe kalan program dosyaları.
fn leftovers(kokpit: &Path) -> Vec<PathBuf> {
    ["bin", "tools"].iter().map(|n| kokpit.join(n)).filter(|p| p.is_dir()).collect()
}

/// Silinebilecek eski program dosyası var mı?
pub fn has_leftovers(mcp: &Path) -> bool {
    !old_layout(mcp) && mcp.join("_kokpit").join("bin").is_dir()
}

/// Eski program dosyalarını Geri Dönüşüm Kutusu'na gönderir. Bir bağlantı hâlâ onları gösteriyorsa dokunmaz.
pub fn remove_leftovers(mcp: &Path, trash: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    if old_layout(mcp) {
        return Err("Kokpit hâlâ bu dosyalarla çalışıyor.".into());
    }
    let used = tasi::program_users(mcp);
    if !used.is_empty() {
        return Err(format!("Eski program dosyaları hâlâ kullanılıyor: {}. Silinmedi.", used.join(", ")));
    }
    for p in leftovers(&mcp.join("_kokpit")) {
        trash(&p)?;
        if p.exists() {
            return Err("Dosyalar silinemedi; açık Claude oturumlarını kapatıp yeniden deneyin.".into());
        }
    }
    Ok(())
}

pub fn recycle_leftovers(mcp: &Path) -> Result<(), String> {
    remove_leftovers(mcp, duzenle::recycle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn sihirbazin_sectigi_klasor_hazirlanir() {
        let d = Gecici::new("kur");
        let k = d.0.join("Müşterilerim");
        let yol = k.to_string_lossy().to_string();
        assert_eq!(prepare_in(&yol, Some("ayilmaz")).unwrap(), k);
        assert!(guncelle::is_marked(&k) && !k.join("_kokpit/bin").exists() && !k.join("_kokpit/tools").exists());
        assert_eq!(ayar::read(&k.join("_kokpit")).gelistirici, "AYILMAZ");
        // Yeniden kurulum: ad verilmezse eskisi, müşteriler ve elle yazılanlar kalır.
        fs::create_dir_all(k.join("A")).unwrap();
        fs::write(k.join("CLAUDE.md"), "benim").unwrap();
        prepare_in(&yol, None).unwrap();
        assert_eq!(ayar::read(&k.join("_kokpit")).gelistirici, "AYILMAZ");
        assert_eq!(fs::read_to_string(k.join("CLAUDE.md")).unwrap(), "benim");
        assert!(prepare_in("MCP", None).is_err() && prepare_in(r"C:\", None).is_err() && prepare_in(&yol, Some("a b")).is_err());
    }

    #[test]
    fn eski_program_dosyalari_kullanilirken_silinmez() {
        let d = Gecici::new("kalan");
        let sil = |p: &Path| fs::remove_dir_all(p).map_err(|e| e.to_string());
        let mcp = d.0.join("Kök");
        for p in ["_kokpit/bin", "_kokpit/tools/vsp", "_kokpit/yedek/A", "A"] {
            fs::create_dir_all(mcp.join(p)).unwrap();
        }
        fs::write(mcp.join("_kokpit/ayarlar.json"), "{}").unwrap();
        let json = |p: &Path| serde_json::json!({ "mcpServers": { "S": { "command": p.join("vsp-baslat.exe"), "args": ["--sap-adt", "A", p.join(SERVER_FILE), mcp.join("A/.sap-adt/config.json")] } } }).to_string();
        fs::write(mcp.join("A/.mcp.json"), json(&mcp.join(r"_kokpit\bin"))).unwrap();
        fs::create_dir_all(mcp.join("A/.claude")).unwrap();
        fs::write(mcp.join("A/.claude/settings.json"), r#"{"permissions":{"allow":["Bash(../_kokpit/bin/Kokpit.exe --uygulamalar *)"]}}"#).unwrap();
        assert!(has_leftovers(&mcp));
        assert!(remove_leftovers(&mcp, sil).unwrap_err().contains("A"));

        let program = d.0.join("Program Files").join("SAP Kokpit");
        tasi::fix_program(&mcp, &program);
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(mcp.join("A/.mcp.json")).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["S"]["command"], program.join("vsp-baslat.exe").to_string_lossy().as_ref());
        assert_eq!(v["mcpServers"]["S"]["args"][2], program.join(SERVER_FILE).to_string_lossy().as_ref());
        let s: serde_json::Value = serde_json::from_str(&fs::read_to_string(mcp.join("A/.claude/settings.json")).unwrap()).unwrap();
        assert_eq!(s["permissions"]["allow"][0], format!("Bash(\"{}/Kokpit.exe\" --uygulamalar *)", program.to_string_lossy().replace('\\', "/")));

        remove_leftovers(&mcp, sil).unwrap();
        assert!(!has_leftovers(&mcp) && mcp.join("_kokpit/ayarlar.json").is_file() && mcp.join("_kokpit/yedek/A").is_dir());
    }

    #[test]
    fn kullanim_gecmisi_proje_klasorune_gecer() {
        let d = Gecici::new("gecmis-tasi");
        let (eski, yeni) = (d.0.join("eski"), d.0.join("k/veri"));
        fs::create_dir_all(&eski).unwrap();
        fs::write(eski.join(HISTORY), "1").unwrap();
        adopt_history(&eski, &yeni);
        assert!(!eski.join(HISTORY).exists());
        assert_eq!(fs::read_to_string(yeni.join(HISTORY)).unwrap(), "1");
        // Yeni yerde geçmiş varsa üzerine yazılmaz, eskisi de silinmez.
        fs::write(eski.join(HISTORY), "2").unwrap();
        adopt_history(&eski, &yeni);
        assert_eq!(fs::read_to_string(yeni.join(HISTORY)).unwrap(), "1");
        assert!(eski.join(HISTORY).exists());
    }
}
