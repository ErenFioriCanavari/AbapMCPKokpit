//! Var olan bir klasörü müşteri olarak ekleme. Proje klasörünün içindeki klasör yerinde kalır; dışarıdaki kopyalanır,
//! aslına dokunulmaz.

use crate::tasi::{self, Kind};
use crate::{dosya, kurulum, musteri, onarim, sistem};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, PartialEq)]
pub struct Plan {
    pub yol: String,
    /// Önerilen müşteri adı; yerinde eklenen klasörde klasörün kendi adıdır ve değişmez.
    pub ad: String,
    /// "ekli" (zaten müşteri) | "yerinde" | "kopya"
    pub durum: &'static str,
    /// Klasörde SAP bağlantısı tanımlı mı?
    pub baglanti: bool,
    pub boyut: String,
    pub dosya: usize,
}

#[derive(Serialize, Debug)]
pub struct Done {
    pub id: String,
    /// Bağlantısı olan klasörde kurulumun sonucu.
    pub rapor: Option<onarim::Report>,
    pub uyarilar: Vec<String>,
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().to_string()
}

/// Seçilen klasör eklenebilir mi, nasıl eklenir? Hiçbir şey yazmaz.
pub fn inspect(mcp: &Path, chosen: &str) -> Result<Plan, String> {
    let dir = tasi::clean(chosen)?;
    if !dir.is_dir() {
        return Err("Klasör bulunamadı.".into());
    }
    if dir.parent().is_none() {
        return Err("Sürücünün kendisi seçilemez; içinde bir klasör seçin.".into());
    }
    if tasi::inside(mcp, &dir) {
        return Err("Bu, proje klasörünün kendisi veya onu içeren bir klasör; içindeki tek bir müşteri klasörünü seçin.".into());
    }
    if dir.join("_kokpit").is_dir() {
        return Err("Bu ayrı bir Kokpit klasörü. İçindeki tek bir müşteriyi seçin veya Ayarlar > Genel > Proje klasörü ile bu klasöre geçin.".into());
    }
    let baglanti = dir.join(".mcp.json").is_file();
    let plan = |ad, durum| Plan { yol: dir.to_string_lossy().to_string(), ad, durum, baglanti, boyut: String::new(), dosya: 0 };
    if tasi::inside(&dir, mcp) {
        if !dir.parent().is_some_and(|p| tasi::same(p, mcp)) {
            return Err("Bu klasör bir müşterinin veya Kokpit'in klasörünün içinde; ayrı bir müşteri olarak eklenemez.".into());
        }
        if !musteri::is_project_dir(&dir) {
            return Err("Bu klasör müşteri olamaz: adı _ veya . ile başlıyor.".into());
        }
        return Ok(plan(name(&dir), if musteri::is_customer_dir(&dir) { "ekli" } else { "yerinde" }));
    }
    if !musteri::is_customer_dir(&dir) {
        let l = tasi::customers(&dir);
        if !l.is_empty() {
            return Err(format!("Bu klasörün içinde müşteri klasörleri var: {}. Eklemek istediğinizi seçin.", l.join(", ")));
        }
    }
    let list = tasi::tree(&dir)?;
    let sizes: Vec<u64> = list.iter().filter_map(|(_, k)| if let Kind::File(n) = k { Some(*n) } else { None }).collect();
    let ad = sistem::folder_name(&name(&dir)).unwrap_or_default();
    Ok(Plan { boyut: tasi::size_text(sizes.iter().sum()), dosya: sizes.len(), ..plan(ad, "kopya") })
}

/// Klasörü ekler. Klasör yerine konduktan sonraki aksaklıklar eklemeyi geri almaz, uyarı olarak döner.
pub fn add(mcp: &Path, kokpit: &Path, chosen: &str, ad: &str, say: tasi::Say) -> Result<Done, String> {
    let plan = inspect(mcp, chosen)?;
    let mut warn = vec![];
    let id = match plan.durum {
        "ekli" => return Err(format!("{} zaten ekli.", plan.ad)),
        "yerinde" => plan.ad,
        _ => {
            let id = sistem::folder_name(ad)?;
            copy(mcp, kokpit, Path::new(&plan.yol), &id, say, &mut warn)?;
            id
        }
    };
    say("Kurallar ve ajanlar kuruluyor…");
    warn.extend(sistem::create_workspace(mcp, kokpit, &id).err());
    let mut rapor = None;
    if musteri::find(mcp, &id)?.systems.is_empty() {
        // Bağlantı yokken kurulacak kural da yoktur; ilk sistem eklenince kurulur.
    } else {
        match onarim::setup(mcp, kokpit, &id) {
            Ok(r) => rapor = Some(r),
            Err(e) => warn.push(e),
        }
    }
    Ok(Done { id, rapor, uyarilar: warn })
}

fn copy(mcp: &Path, kokpit: &Path, from: &Path, id: &str, say: tasi::Say, warn: &mut Vec<String>) -> Result<(), String> {
    let dir = mcp.join(id);
    if fs::symlink_metadata(&dir).is_ok() {
        return Err(format!("{id} adında bir klasör veya dosya var; başka bir müşteri adı yazın."));
    }
    say("Klasör okunuyor…");
    let list = tasi::tree(from)?;
    tasi::check_space(mcp, &list)?;
    // Önce geçici klasöre: yarım kalan kopya müşteri olarak görünmesin.
    let tmp = mcp.join(format!(".{id}.kokpit-gecici"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp).map_err(|e| format!("Önceki yarım kurulum temizlenemedi: {e}"))?;
    }
    say("Klasör kopyalanıyor…");
    let result = tasi::copy_all(from, &tmp, &list)
        .and_then(|_| fs::rename(&tmp, &dir).map_err(|e| format!("Klasör oluşturulamadı: {e}")));
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    // Klasör başka bir Kokpit klasöründen geliyorsa ortak kurallar da buradakileri göstermeli.
    let root = from.parent().filter(|p| tasi::is_root(p));
    let pairs: Vec<(String, &Path)> = std::iter::once((from.to_string_lossy().to_string(), dir.as_path()))
        .chain(root.map(|r| (r.to_string_lossy().to_string(), mcp))).collect();
    for (rel, kind) in &list {
        let Kind::Link(to) = kind else { continue };
        let to: PathBuf = pairs.iter().find_map(|(old, new)| tasi::moved(to, old, new)).unwrap_or_else(|| to.clone());
        if let Err(e) = tasi::junction(&dir.join(rel), &to) {
            warn.push(format!("{} klasör bağlantısı kurulamadı ({e}).", rel.display()));
        }
    }
    for f in tasi::customer_files(&dir) {
        let Ok(before) = fs::read_to_string(&f) else { continue };
        let after = pairs.iter().fold(before.clone(), |s, (old, new)| tasi::replace_root(&s, old, &new.to_string_lossy()));
        if after != before {
            if let Err(e) = dosya::write_safe(&f, &after) {
                warn.push(format!("{} içindeki yol yenilenemedi ({e}).", f.strip_prefix(&dir).unwrap_or(&f).display()));
            }
        }
    }
    if root.is_some() {
        kurulum::adopt(mcp, kokpit); // eski düzendeki program yolları
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn yaz(p: PathBuf, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let mcp = d.0.join("Kok");
        yaz(mcp.join("Var/.mcp.json"), "{}");
        let k = mcp.join("_kokpit");
        fs::create_dir_all(&k).unwrap();
        (d, mcp, k)
    }
    fn s(p: &Path) -> String {
        p.to_string_lossy().to_string()
    }

    #[test]
    fn uygun_olmayan_klasor_reddedilir() {
        let (d, mcp, _) = kur("ekle-ret");
        for p in ["Kok/Var/alt", "Kok/_ortak", "Baska/M1", "Kokpitli/_kokpit"] {
            fs::create_dir_all(d.0.join(p)).unwrap();
        }
        yaz(d.0.join("Baska/M1/.mcp.json"), "{}");
        let hata = |p: &str| inspect(&mcp, &s(&d.0.join(p))).unwrap_err();
        assert!(hata("Kok").contains("kendisi") && hata("").contains("içeren"));
        assert!(hata("Kok/Var/alt").contains("içinde") && hata("Kok/_ortak").contains("müşteri olamaz"));
        assert!(hata("Baska").contains("M1") && hata("Kokpitli").contains("ayrı bir Kokpit") && hata("yok").contains("bulunamadı"));
        assert_eq!(inspect(&mcp, &s(&mcp.join("Var"))).unwrap().durum, "ekli");
    }

    #[test]
    fn icerideki_klasor_yerinde_eklenir() {
        let (_d, mcp, k) = kur("ekle-yerinde");
        yaz(mcp.join("Örnek Proje/webapp/a.js"), "x");
        yaz(mcp.join("Örnek Proje/CLAUDE.md"), "benim");
        let p = s(&mcp.join("Örnek Proje"));
        assert_eq!(inspect(&mcp, &p).unwrap().durum, "yerinde");
        let r = add(&mcp, &k, &p, "", &|_| {}).unwrap();
        assert_eq!((r.id.as_str(), r.uyarilar.len(), r.rapor.is_none()), ("Örnek Proje", 0, true));
        assert!(musteri::scan(&mcp).iter().any(|c| c.id == "Örnek Proje"));
        assert_eq!(fs::read_to_string(mcp.join("Örnek Proje/CLAUDE.md")).unwrap(), "benim");
    }

    #[test]
    fn disaridaki_klasor_kopyalanir_asli_kalir() {
        let (d, mcp, k) = kur("ekle-kopya");
        let (asil, dis) = (d.0.join("İş Klasörü"), d.0.join("dis"));
        let j = s(&asil).replace('\\', "\\\\");
        yaz(dis.join("d.txt"), "dış");
        yaz(asil.join("AGENTS.md"), "ajan");
        yaz(asil.join("webapp/a.js"), "kod");
        let ws = format!(r#"{{"folders":[{{"path":"{j}\\webapp"}}]}}"#);
        yaz(asil.join("x.code-workspace"), &ws);
        tasi::junction(&asil.join("ic"), &asil.join("webapp")).unwrap();
        tasi::junction(&asil.join("dis"), &dis).unwrap();
        let p = inspect(&mcp, &s(&asil)).unwrap();
        assert_eq!((p.durum, p.ad.as_str(), p.dosya), ("kopya", "Is-Klasoru", 3));
        assert!(add(&mcp, &k, &s(&asil), "Var", &|_| {}).unwrap_err().contains("başka bir müşteri adı"));
        let r = add(&mcp, &k, &s(&asil), "Yeni Ad", &|_| {}).unwrap();
        let yeni = mcp.join("Yeni-Ad");
        assert_eq!((r.id.as_str(), r.uyarilar.len()), ("Yeni-Ad", 0));
        assert_eq!(fs::read_to_string(yeni.join("AGENTS.md")).unwrap(), "ajan");
        assert_eq!((fs::read_link(yeni.join("ic")).unwrap(), fs::read_link(yeni.join("dis")).unwrap()), (yeni.join("webapp"), dis));
        assert!(fs::read_to_string(yeni.join("x.code-workspace")).unwrap().contains("Yeni-Ad"));
        assert_eq!(fs::read_to_string(asil.join("x.code-workspace")).unwrap(), ws, "aslına dokunulmaz");
        assert!(fs::read_dir(&mcp).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("gecici")));
    }

    #[test]
    fn baska_kokpitten_gelen_musterinin_kurallari_buradan_baglanir() {
        let (d, mcp, k) = kur("ekle-kokpit");
        let (eski, ad) = (d.0.join("Eski"), "Ornek");
        let a = eski.join(ad);
        let j = s(&a).replace('\\', "\\\\");
        yaz(eski.join("_kokpit/x"), "");
        yaz(a.join(".mcp.json"), &format!(r#"{{"mcpServers":{{"sap-adt":{{"command":"vsp-baslat.exe","args":["--sap-adt","{ad}","s.mjs","{j}\\.sap-adt\\config.json"]}}}}}}"#));
        yaz(a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local:44300","client":"100","user":"U","password":"env:X"}},"packages":{"allow":["ZPP"]}}"#);
        crate::guncelle::write_rules(&eski).unwrap();
        crate::kural::sync(&eski, &eski.join("_kokpit"), ad).unwrap();
        fs::write(a.join("CLAUDE.md"), fs::read_to_string(a.join("CLAUDE.md")).unwrap() + "\nBENİM NOTUM\n").unwrap();
        let link = ".claude/agents";
        assert!(tasi::inside(&fs::read_link(a.join(link)).unwrap(), &eski));

        let r = add(&mcp, &k, &s(&a), ad, &|_| {}).unwrap();
        let yeni = mcp.join(ad);
        assert!(r.uyarilar.is_empty() && r.rapor.is_some(), "{r:?}");
        assert!(tasi::inside(&fs::read_link(yeni.join(link)).unwrap(), &mcp));
        assert!(yeni.join(".claude/agents/sap-developer.md").is_file() && yeni.join(".ai-rules/shared/AgentRules/common.md").is_file());
        assert!(fs::read_to_string(yeni.join(".mcp.json")).unwrap().contains(&s(&yeni).replace('\\', "\\\\")));
        assert!(fs::read_to_string(yeni.join("CLAUDE.md")).unwrap().contains("BENİM NOTUM"));
        assert!(tasi::inside(&fs::read_link(a.join(link)).unwrap(), &eski), "aslına dokunulmaz");
    }
}
