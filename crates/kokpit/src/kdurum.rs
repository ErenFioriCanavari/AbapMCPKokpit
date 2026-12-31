//! Kural durumu: kuralların, ajanların ve müşteri bilgisinin her müşteride gerçekten devrede olup olmadığı.
//! Yalnızca okur; düzeltmeyi "Yeniden kur" (`onarim::setup`) yapar.

use crate::musteri::{self, Customer};
use crate::{dosya, esitle, kit, kural, uzanti};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Debug, PartialEq)]
pub struct Part {
    /// "tamam" | "eksik" | "uyari" (çalışır ama tamamlanmalı) | "yok" (bu bağlantı türünde bulunmaz)
    pub durum: &'static str,
    pub neden: String,
    /// "Yeniden kur" bunu düzeltebilir.
    pub onarilir: bool,
}

impl Part {
    fn ok() -> Self {
        Part { durum: "tamam", neden: String::new(), onarilir: false }
    }
    fn bad(neden: impl Into<String>, onarilir: bool) -> Self {
        Part { durum: "eksik", neden: neden.into(), onarilir }
    }
    fn none() -> Self {
        Part { durum: "yok", neden: String::new(), onarilir: false }
    }
}

#[derive(Serialize, Debug)]
pub struct Row {
    pub id: String,
    pub kurallar: Part,
    pub ajanlar: Part,
    pub beceriler: Part,
    pub bilgi: Part,
}

fn folder(root: &Path, c: &Customer, name: &str) -> Part {
    match kit::folder_state(root, c, name) {
        Ok(()) => Part::ok(),
        Err((neden, fixable)) => Part::bad(neden, fixable),
    }
}

/// Kural klasörü bağlı olsa da Claude onu ancak `CLAUDE.md` → `AGENTS.md` yoluyla bulur.
fn rules(root: &Path, c: &Customer) -> Part {
    let p = folder(root, c, ".ai-rules\\shared");
    match kural::wired(&root.join(&c.id)) {
        Err(e) if p.durum == "tamam" => Part::bad(e, true),
        _ => p,
    }
}

/// Aynı adlı kişisel skill Kokpit'inkinin yerine çalışır.
fn skills(p: Part, shadow: &[String]) -> Part {
    if p.durum != "tamam" || shadow.is_empty() {
        return p;
    }
    Part::bad(format!("Aynı adlı kişisel skill Kokpit'inkinin yerine çalışıyor: {}", shadow.join(", ")), false)
}

fn info(root: &Path, c: &Customer) -> Part {
    let path = root.join(&c.id).join("AGENTS.md");
    let Some(t) = dosya::read_text(&path) else {
        return if path.exists() { Part::bad("AGENTS.md okunamadı.", false) } else { Part::bad("AGENTS.md yok.", true) };
    };
    let old: Vec<String> = esitle::text(&t, c, esitle::Mode::Baglanti).1.into_iter().map(|x| x.alan).collect();
    if !old.is_empty() {
        return Part::bad(format!("Bağlantı ayarlarıyla uyuşmuyor: {}", old.join(", ")), true);
    }
    let blank = esitle::blanks(&t);
    if blank.is_empty() { Part::ok() } else { Part { durum: "uyari", neden: format!("Boş: {}", blank.join(", ")), onarilir: false } }
}

/// `home`: kullanıcının Claude klasörü.
pub fn list(root: &Path, home: &Path) -> Vec<Row> {
    let shadow = uzanti::shadowing(home);
    musteri::scan(root).into_iter().map(|c| {
        if kit::folders(&c).is_empty() {
            return Row { id: c.id, kurallar: Part::none(), ajanlar: Part::none(), beceriler: Part::none(), bilgi: Part::none() };
        }
        Row {
            kurallar: rules(root, &c),
            ajanlar: folder(root, &c, ".claude\\agents"),
            beceriler: if kit::folders(&c).contains(&".claude\\skills") { skills(folder(root, &c, ".claude\\skills"), &shadow) } else { Part::none() },
            bilgi: info(root, &c),
            id: c.id,
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use crate::{onarim, tasi};
    use std::fs;

    #[test]
    fn adtsiz_musteride_beceri_beklenmez() {
        let d = Gecici::new("kdurum-rfc");
        let a = d.0.join("Eski");
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{"SAP-Dev":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:_YokRfc:SAP-Dev","--sap-rfc","--url","http://dev.ornek.local:8000","--client","100","--insecure","--read-only","--language","TR"]}}}"#).unwrap();
        let r = onarim::setup(&d.0, &d.0.join("_kokpit"), "Eski").unwrap();
        assert!(r.adimlar.iter().all(|s| s.durum != "eksik"), "{r:?}");
        let r = list(&d.0, &d.0.join(".ev")).into_iter().find(|r| r.id == "Eski").unwrap();
        assert_eq!((r.kurallar.durum, r.ajanlar.durum, r.beceriler.durum), ("tamam", "tamam", "yok"), "{r:?}");
    }

    #[test]
    fn eksikler_bulunur_ve_yeniden_kurunca_kapanir() {
        let d = Gecici::new("kdurum");
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        fs::create_dir_all(a.join(".sap-adt")).unwrap();
        fs::create_dir_all(d.0.join("Bulut")).unwrap();
        fs::write(d.0.join("Bulut/Bulut.code-workspace"), r#"{"folders":[{"path":"."}]}"#).unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{"sap-adt":{"command":"vsp-baslat.exe","args":["--sap-adt","Ornek","s.mjs","c.json"]}}}"#).unwrap();
        fs::write(a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local:44300","client":"100","user":"U","password":"env:X"}},"packages":{"allow":["ZPP"]}}"#).unwrap();
        let row = |id: &str| list(&d.0, &d.0.join(".ev")).into_iter().find(|r| r.id == id).unwrap();
        let r = row("Ornek");
        assert!([&r.kurallar, &r.ajanlar, &r.beceriler, &r.bilgi].iter().all(|p| p.durum == "eksik" && p.onarilir), "{r:?}");
        assert_eq!(row("Bulut").kurallar.durum, "yok");

        onarim::setup(&d.0, &k, "Ornek").unwrap();
        let r = row("Ornek");
        assert!([&r.kurallar, &r.ajanlar, &r.beceriler].iter().all(|p| p.durum == "tamam"), "{r:?}");
        fs::create_dir_all(d.0.join(".ev/skills/deploy")).unwrap();
        fs::write(d.0.join(".ev/skills/deploy/SKILL.md"), "x").unwrap();
        let ezilen = row("Ornek").beceriler;
        assert!(ezilen.durum == "eksik" && ezilen.neden.ends_with("deploy") && !ezilen.onarilir, "{ezilen:?}");
        fs::remove_dir_all(d.0.join(".ev")).unwrap();
        // SAP'ye hiç bağlanılmadı: SID ve sürümler boş.
        assert!(r.bilgi.durum == "uyari" && r.bilgi.neden.contains("SID"), "{r:?}");

        // Claude'a okutulmayan kurallar, klasör bağlı olsa da devrede sayılmaz.
        let md = fs::read_to_string(a.join("CLAUDE.md")).unwrap();
        fs::write(a.join("CLAUDE.md"), md.replace("@AGENTS.md", "")).unwrap();
        // Client değişmiş ama tablo eski.
        let t = fs::read_to_string(a.join("AGENTS.md")).unwrap();
        fs::write(a.join("AGENTS.md"), t.replace("| 100 / ", "| 200 / ")).unwrap();
        // Biri başka klasöre bağlı, biri müşterinin kendi klasörü.
        let baska = d.0.join("baska");
        fs::create_dir_all(&baska).unwrap();
        fs::write(baska.join("x.md"), "x").unwrap();
        fs::remove_dir(a.join(".claude/agents")).unwrap();
        tasi::junction(&a.join(".claude/agents"), &baska).unwrap();
        fs::remove_dir(a.join(".claude/skills")).unwrap();
        fs::create_dir_all(a.join(".claude/skills/benim")).unwrap();
        let r = row("Ornek");
        assert!(r.kurallar.neden.contains("CLAUDE.md") && r.bilgi.neden.contains("Client"), "{r:?}");
        assert!(r.ajanlar.durum == "eksik" && !r.ajanlar.onarilir && r.beceriler.durum == "eksik" && !r.beceriler.onarilir, "{r:?}");
        onarim::setup(&d.0, &k, "Ornek").unwrap();
        let r = row("Ornek");
        assert!(r.kurallar.durum == "tamam" && r.bilgi.durum == "uyari", "{r:?}");
        assert!(baska.join("x.md").is_file() && a.join(".claude/skills/benim").is_dir());
    }
}
