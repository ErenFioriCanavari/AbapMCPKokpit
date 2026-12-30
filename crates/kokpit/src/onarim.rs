//! Müşteri sayfasındaki ayar hatalarının "Düzelt" düğmesi: Kokpit'in kendi başına düzeltebildikleri.
//! Adres, şifre ve sertifika gibi kullanıcının bilgisi gerekenleri arayüz kendi pencerelerinde açar.

use crate::{bilgi, dosya, esitle, kit, kural, musteri, sistem};
use serde::Serialize;
use std::fs;
use std::path::Path;

/// `tur`, `musteri::Problem::duzelt` değeridir. Yapılanı anlatan metni döndürür.
pub fn run(mcp: &Path, kokpit: &Path, id: &str, tur: &str, system: &str) -> Result<String, String> {
    let c = musteri::find(mcp, id)?;
    let done = match tur {
        "kurallar" => {
            kit::repair(mcp, kokpit, &c)?;
            kural::sync(mcp, kokpit, &c.id)?;
            "Ortak kurallar, ajanlar ve skill'ler bağlandı."
        }
        "ortak" => {
            let n = kit::accept_new(mcp, kokpit)?;
            return Ok(format!("{n} ortak dosya yeni sürümüne geçti. Eski hâlleri _kokpit\\yedek\\_ortak klasöründe."));
        }
        "agents" => {
            bilgi::fix_release(mcp, kokpit, &c)?;
            "AGENTS.md düzeltildi."
        }
        "workspace" => {
            sistem::create_workspace(mcp, kokpit, &c.id)?;
            "Workspace dosyası oluşturuldu."
        }
        "yorum" => {
            let p = mcp.join(&c.id).join(".mcp.json");
            let v = dosya::read_text(&p).and_then(|t| dosya::parse_jsonc(&t)).ok_or(".mcp.json okunamadı")?;
            dosya::backup(kokpit, &c.id, &p)?;
            sistem::write(&p, &sistem::pretty(&v))?;
            ".mcp.json temizlendi."
        }
        "salt" => {
            musteri::set_read_only(mcp, kokpit, &c.id, system, true, None)?;
            "Bağlantı salt okunur yapıldı."
        }
        _ => return Err("Bu hata buradan düzeltilemez.".into()),
    };
    // Hata hâlâ duruyorsa düzeltildi denmez.
    let left = musteri::find(mcp, &c.id)?.problems.into_iter().find(|p| p.duzelt == Some(tur) && p.sistem == system);
    left.map_or(Ok(done.into()), |p| Err(p.mesaj))
}

/// Kurulumun bir parçası. `durum`: "yeni" | "guncel" (değişti) | "tamam" | "eksik".
#[derive(Serialize, Debug, PartialEq)]
pub struct Step {
    pub yol: String,
    pub durum: &'static str,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub adimlar: Vec<Step>,
    /// `AGENTS.md`'de bugünkü bağlantıya göre düzeltilen bilgiler.
    pub degisen: Vec<esitle::Change>,
    pub uyarilar: Vec<String>,
}

/// Karşılaştırma için: bağlantının hedefi ve okunabilirliği, klasörün varlığı veya dosyanın içeriği.
fn state(p: &Path) -> Option<String> {
    let m = fs::symlink_metadata(p).ok()?;
    if m.file_type().is_symlink() {
        return Some(format!("{:?} {}", fs::read_link(p).ok(), fs::read_dir(p).is_ok()));
    }
    Some(if m.is_dir() { String::new() } else { dosya::read_text(p).unwrap_or_default() })
}

/// Müşteri klasörünün kurulumunu baştan yapar: eksikler tamamlanır, sistem bilgileri yenilenir, elle yazılan silinmez.
/// Dolu klasöre ve başka yeri gösteren bağlantıya dokunulmaz; bunlar uyarı olarak döner.
pub fn setup(mcp: &Path, kokpit: &Path, id: &str) -> Result<Report, String> {
    let c = musteri::find(mcp, id)?;
    let dir = mcp.join(&c.id);
    let workspace = || musteri::workspace_file(&dir).and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    let mut paths: Vec<String> = kit::folders(&c).into_iter().map(String::from).collect();
    if !paths.is_empty() && !musteri::is_rfc(&c) {
        paths.extend([".ai-rules\\local", ".ai-state", ".claude\\settings.json"].map(String::from));
    }
    paths.extend(["AGENTS.md", "CLAUDE.md", "GEMINI.md"].map(String::from));
    let had_workspace = workspace().is_some();
    let before: Vec<_> = paths.iter().map(|p| state(&dir.join(p))).collect();

    let mut warn = vec![];
    warn.extend(sistem::create_workspace(mcp, kokpit, &c.id).err());
    let degisen = esitle::apply(mcp, kokpit, &c.id, esitle::Mode::Hepsi).unwrap_or_else(|e| {
        warn.push(e);
        vec![]
    });
    warn.extend(kit::repair(mcp, kokpit, &c).err());
    warn.extend(kural::sync(mcp, kokpit, &c.id).err());

    let mut steps: Vec<Step> = workspace().map(|yol| Step { yol, durum: if had_workspace { "tamam" } else { "yeni" } }).into_iter().collect();
    for (yol, old) in paths.into_iter().zip(before) {
        let durum = match (old, state(&dir.join(&yol))) {
            (_, None) => "eksik",
            (None, _) => "yeni",
            (Some(a), Some(b)) if a == b => "tamam",
            _ => "guncel",
        };
        steps.push(Step { yol, durum });
    }
    // Kurulumun gideremediği ayar hataları da görünsün.
    for p in musteri::find(mcp, &c.id)?.problems {
        if !warn.iter().any(|w| p.mesaj.contains(w.as_str())) {
            warn.push(p.mesaj);
        }
    }
    Ok(Report { adimlar: steps, degisen, uyarilar: warn })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use std::path::PathBuf;

    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        fs::create_dir_all(a.join(".sap-adt")).unwrap();
        fs::write(a.join(".mcp.json"), "// not\n{\"mcpServers\":{\"sap-adt\":{\"command\":\"vsp-baslat.exe\",\"args\":[\"--sap-adt\",\"Ornek\",\"s.mjs\",\"c.json\"]}}}").unwrap();
        fs::write(a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local:44300","client":"100","user":"U","password":"env:X"}},"packages":{"allow":["ZPP"]}}"#).unwrap();
        (d, k, a)
    }
    fn turler(d: &Gecici) -> Vec<&'static str> {
        musteri::find(&d.0, "Ornek").unwrap().problems.iter().filter_map(|p| p.duzelt).collect()
    }

    #[test]
    fn kopan_kural_baglantilari_kurulur() {
        let (d, k, a) = kur("onar-kural");
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert!(!turler(&d).contains(&"kurallar"));
        // Biri silinmiş, biri artık olmayan yeri, biri boş bir klasörü gösteriyor.
        kit::unlink(&a).unwrap();
        let (yok, bos) = (d.0.join("yok"), d.0.join("bos"));
        fs::create_dir_all(&yok).unwrap();
        fs::create_dir_all(&bos).unwrap();
        crate::tasi::junction(&a.join(".claude/agents"), &yok).unwrap();
        crate::tasi::junction(&a.join(".claude/skills"), &bos).unwrap();
        fs::remove_dir(&yok).unwrap();
        assert_eq!(turler(&d).iter().filter(|t| **t == "kurallar").count(), 1);
        run(&d.0, &k, "Ornek", "kurallar", "").unwrap();
        assert!(!turler(&d).contains(&"kurallar") && bos.is_dir());
        assert!(a.join(".ai-rules/shared/AgentRules/common.md").is_file() && a.join(".claude/agents/sap-developer.md").is_file() && a.join(".claude/skills/deploy/SKILL.md").is_file());
    }

    fn durumu(r: &Report, yol: &str) -> &'static str {
        r.adimlar.iter().find(|s| s.yol == yol).unwrap_or_else(|| panic!("{yol}: {r:?}")).durum
    }

    #[test]
    fn kurulum_bastan_yapilir() {
        let (d, k, a) = kur("onar-kur");
        let r = setup(&d.0, &k, "Ornek").unwrap();
        for y in [".ai-rules\\shared", ".claude\\agents", ".claude\\skills", ".ai-state", ".claude\\settings.json", "AGENTS.md", "CLAUDE.md"] {
            assert_eq!(durumu(&r, y), "yeni", "{y}");
        }
        assert!(musteri::workspace_file(&a).is_some());
        // Kullanıcının yazdığı kalır, silinen parça geri gelir, gerisi değişmez.
        let t = fs::read_to_string(a.join("AGENTS.md")).unwrap() + "\n## Benim notum\n\nkalsın\n";
        fs::write(a.join("AGENTS.md"), &t).unwrap();
        fs::remove_dir(a.join(".claude/skills")).unwrap();
        let r = setup(&d.0, &k, "Ornek").unwrap();
        assert_eq!((durumu(&r, ".claude\\skills"), durumu(&r, ".claude\\agents"), durumu(&r, "CLAUDE.md")), ("yeni", "tamam", "tamam"));
        assert!(fs::read_to_string(a.join("AGENTS.md")).unwrap().contains("kalsın"));
        assert!(d.0.join(".claude/skills/deploy/SKILL.md").is_file());
    }

    #[test]
    fn kurulum_dolu_klasore_dokunmaz() {
        let (d, k, a) = kur("onar-kur-dolu");
        fs::create_dir_all(a.join(".claude/agents")).unwrap();
        fs::write(a.join(".claude/agents/benim.md"), "x").unwrap();
        let r = setup(&d.0, &k, "Ornek").unwrap();
        assert!(r.uyarilar.iter().any(|u| u.contains("dolu bir klasör")), "{r:?}");
        assert_eq!(fs::read_to_string(a.join(".claude/agents/benim.md")).unwrap(), "x");
        assert_eq!(durumu(&r, ".ai-rules\\shared"), "yeni");
    }

    /// Kurulum programının kısıtı: bağlantı sağlamken de okunamaz ve nedeni söylenir. Kısıt geri alınamadığı için ayrı süreçte denenir.
    #[test]
    fn kisitli_surecte_neden_soylenir() {
        use windows_sys::Win32::System::Threading::{ProcessRedirectionTrustPolicy, SetProcessMitigationPolicy};
        const ORTAM: &str = "KOKPIT_KISIT_DENEMESI";
        if std::env::var_os(ORTAM).is_none() {
            let ad = "onarim::tests::kisitli_surecte_neden_soylenir";
            let o = std::process::Command::new(std::env::current_exe().unwrap()).args([ad, "--exact"]).env(ORTAM, "1").output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
            return;
        }
        assert!(!crate::guncelle::links_blocked());
        let v = 1u32;
        assert_ne!(unsafe { SetProcessMitigationPolicy(ProcessRedirectionTrustPolicy, (&raw const v).cast(), 4) }, 0);
        assert!(crate::guncelle::links_blocked());
        let (d, k, a) = kur("onar-kisit");
        let r = setup(&d.0, &k, "Ornek").unwrap();
        // Yönetici olarak kurulan bağlantıya Windows güvenir; testler öyle çalışıyorsa engel oluşmaz.
        if !a.join(".ai-rules/shared/AgentRules/common.md").is_file() {
            assert!(r.uyarilar.iter().any(|u| u.contains("Başlat menüsünden")), "{r:?}");
        }
    }

    #[test]
    fn kurulamayan_kuralin_nedeni_soylenir() {
        let (d, k, a) = kur("onar-neden");
        fs::create_dir_all(a.join(".ai-rules/shared")).unwrap();
        fs::write(a.join(".ai-rules/shared/benim.md"), "x").unwrap();
        assert!(run(&d.0, &k, "Ornek", "kurallar", "").unwrap_err().contains("dolu bir klasör"));
        assert_eq!(fs::read_to_string(a.join(".ai-rules/shared/benim.md")).unwrap(), "x");
        assert!(run(&d.0, &k, "Ornek", "baska", "").is_err());
    }

    #[test]
    fn dosyalar_yedeklenip_duzelir() {
        let (d, k, a) = kur("onar-dosya");
        fs::create_dir_all(a.join(".kokpit")).unwrap();
        fs::write(a.join(".kokpit/sistemler.json"), r#"{"sistemler":[{"url":"https://dev.ornek.local:44300","client":"100","sid":"ABC","release":"758"}]}"#).unwrap();
        fs::write(a.join("AGENTS.md"), "# Benim\n\nnotum\n\n| ADT URL | https://dev.ornek.local:44300 |\n| Client / dil | 100 / TR |\n| ABAP release (SAP_BASIS) | 750 |\n").unwrap();
        let t = turler(&d);
        assert!(["workspace", "yorum", "agents"].iter().all(|x| t.contains(x)), "{t:?}");
        for x in ["workspace", "yorum", "agents"] {
            run(&d.0, &k, "Ornek", x, "").unwrap();
        }
        let t = turler(&d);
        assert!(!["workspace", "yorum", "agents"].iter().any(|x| t.contains(x)), "{t:?}");
        let ag = fs::read_to_string(a.join("AGENTS.md")).unwrap();
        assert!(ag.contains("notum") && ag.contains("| ABAP release (SAP_BASIS) | 758 |"));
        let ad: Vec<String> = dosya::backups(&k.join("yedek/Ornek")).into_iter().map(|b| b.file).collect();
        assert!(ad.contains(&".mcp.json".into()) && ad.contains(&"AGENTS.md".into()), "{ad:?}");
        // Bozulan dosyanın yedeği varsa yedeklere yönlendirilir.
        fs::write(a.join(".mcp.json"), "{").unwrap();
        assert!(turler(&d).contains(&"yedek"));
    }

    #[test]
    fn ortak_dosyanin_yeni_surumu_alinir() {
        let (d, k, _) = kur("onar-ortak");
        kural::sync(&d.0, &k, "Ornek").unwrap();
        let p = d.0.join(".ai-rules/AbapRules/cds.md");
        let kit_metni = fs::read_to_string(&p).unwrap();
        // Önceki sürümden kalan kayıt ve elle değiştirilmiş dosya.
        let m = fs::read_to_string(k.join("kit.json")).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&m).unwrap();
        v["dosyalar"][".ai-rules\\AbapRules\\cds.md"] = "eski".into();
        fs::write(k.join("kit.json"), v.to_string()).unwrap();
        fs::write(&p, "benim").unwrap();
        kit::install(&d.0, &k).unwrap();
        assert!(turler(&d).contains(&"ortak"));
        assert!(run(&d.0, &k, "Ornek", "ortak", "").unwrap().starts_with("1 ortak dosya"));
        assert_eq!(fs::read_to_string(&p).unwrap(), kit_metni);
        assert!(!turler(&d).contains(&"ortak"));
        let y = fs::read_dir(k.join("yedek/_ortak")).unwrap().flatten().next().unwrap().path();
        assert_eq!(fs::read_to_string(y).unwrap(), "benim");
        kit::install(&d.0, &k).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), kit_metni);
    }
}
