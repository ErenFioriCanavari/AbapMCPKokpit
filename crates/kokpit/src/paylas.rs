//! Müşteri ayarlarını ekip arkadaşına aktarma. Dosyada kullanıcı adı ve şifre bulunmaz.

use crate::sistem::{self, NewSystem};
use crate::{adt, dosya, duzenle, musteri};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const KIND: &str = "sap-kokpit-musteri";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Shared {
    tur: String,
    pub ad: String,
    renk: String,
    sistemler: Vec<SharedSystem>,
    #[serde(default)]
    kurallar: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SharedSystem {
    ad: String,
    rol: String,
    url: String,
    client: String,
    #[serde(default)]
    sid: String,
    paketler: Vec<String>,
    #[serde(default)]
    dil: String,
}

fn role(name: &str) -> &'static str {
    match name {
        n if kasa::is_live(n) => "Prod",
        n if n.to_uppercase().contains("TEST") => "Test",
        _ => "Dev",
    }
}

/// Aktarılacak dosyanın içeriği.
pub fn export(mcp_dir: &Path, id: &str) -> Result<String, String> {
    let c = musteri::find(mcp_dir, id)?;
    if c.cloud.is_some() || c.systems.is_empty() {
        return Err("Yalnızca on-premise bağlantısı olan müşteriler dışa aktarılabilir.".into());
    }
    if musteri::is_rfc(&c) {
        return Err("ADT'siz (SOAP-RFC) müşteri henüz paylaşılamıyor.".into());
    }
    if c.systems.iter().any(|s| s.launcher == adt::LAUNCHER) {
        return Err("sap-adt'ye geçmiş müşteri paylaşılamaz: kuralları ve sistem bilgisi karşı tarafta vsp ile çalışmaz.".into());
    }
    let mut systems: Vec<SharedSystem> = c.systems.iter().map(|s| SharedSystem {
        ad: s.name.clone(),
        // Kilitli salt okunur bağlantı, karşı tarafta da kilitli eklensin.
        rol: match role(&s.name) { "Dev" if s.read_only_source == "flag" => "Test", r => r }.into(),
        url: s.url.clone(), client: s.client.clone(), sid: s.sid.clone(), paketler: s.packages.clone(), dil: s.dil.clone(),
    }).collect();
    systems.sort_by_key(|s| s.rol != "Dev");
    let v = Shared {
        tur: KIND.into(), ad: c.id, renk: c.color, sistemler: systems,
        // Sistemden okunan bölüm karşı tarafta ilk bağlantıda yeniden yazılır.
        kurallar: crate::bilgi::without_block(&dosya::read_text(&mcp_dir.join(id).join("CLAUDE.md")).unwrap_or_default()),
    };
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// İçe aktarmadan önce kullanıcıya gösterilen özet.
#[derive(Serialize)]
pub struct Preview {
    pub ad: String,
    pub sistemler: Vec<String>,
    pub kurallar: String,
}

fn parse(text: &str) -> Result<Shared, String> {
    let v: Shared = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "Bu dosya bir Kokpit müşteri dosyası değil.")?;
    if v.tur != KIND || v.sistemler.is_empty() || v.sistemler.len() > 20 {
        return Err("Bu dosya bir Kokpit müşteri dosyası değil.".into());
    }
    Ok(v)
}

pub fn preview(text: &str) -> Result<Preview, String> {
    let v = parse(text)?;
    let sistemler = v.sistemler.iter().map(|s| format!("{} · {} · client {} · {}", s.ad, s.url, s.client, if s.paketler == [crate::musteri::ALL_PACKAGES] { "tüm paketler".to_string() } else { s.paketler.join(", ") })).collect();
    Ok(Preview { ad: v.ad, sistemler, kurallar: v.kurallar })
}

/// Müşteriyi kurar. Bütün bağlantılar salt okunur eklenir; şifreler sonra kartlardan girilir.
pub fn import(mcp_dir: &Path, kokpit_dir: &Path, text: &str, user: &str) -> Result<String, String> {
    let v = parse(text)?;
    let id = sistem::folder_name(&v.ad)?;
    if mcp_dir.join(&id).exists() {
        return Err(format!("{id} adında bir müşteri zaten var."));
    }
    let result = v.sistemler.iter().try_for_each(|s| {
        // Adı canlı olan sistem, dosyada ne yazarsa yazsın canlı eklenir.
        let rol = if kasa::is_live(&s.ad) { "Prod".into() } else { s.rol.clone() };
        let r = NewSystem {
            musteri: v.ad.clone(), ad: s.ad.clone(), rol, url: s.url.clone(), sid: s.sid.clone(), client: s.client.clone(),
            kullanici: user.into(), sifre: String::new(), paketler: s.paketler.clone(), dil: s.dil.clone(), tur: String::new(),
        };
        let added = sistem::add(mcp_dir, kokpit_dir, &r, |_, _, _| Ok(()))?;
        // Canlı eklenenin adı ancak yine canlı bir adla değişir; onay penceresi ada bakar.
        if added.sistem != s.ad && (kasa::is_live(&s.ad) || !kasa::is_live(&added.sistem)) {
            let e = duzenle::EditSystem { ad: s.ad.clone(), url: s.url.clone(), client: s.client.clone(), sid: s.sid.clone(), dil: s.dil.clone() };
            duzenle::update_system(mcp_dir, kokpit_dir, &id, &added.sistem, &e, |_, _| Ok(()))?;
        }
        Ok(())
    });
    let result = result.and_then(|_| {
        sistem::set_color(mcp_dir, kokpit_dir, &id, &v.renk)?;
        if v.kurallar.trim().is_empty() { Ok(()) } else { sistem::write(&mcp_dir.join(&id).join("CLAUDE.md"), &v.kurallar) }
    });
    if let Err(e) = result {
        // Klasör bu işlemde oluşturuldu: yarım müşteri kalmasın.
        let _ = fs::remove_dir_all(mcp_dir.join(&id));
        return Err(e);
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn aktarilan_musteri_ayni_kurulur() {
        let (a, b) = (Gecici::new("ver"), Gecici::new("al"));
        for d in [&a, &b] {
            fs::create_dir_all(d.0.join("_kokpit/tools/vsp")).unwrap();
            fs::write(d.0.join("_kokpit/tools/vsp/vsp.exe"), "sahte").unwrap();
        }
        let k = |d: &Gecici| d.0.join("_kokpit");
        for (rol, url) in [("Prod", "https://10.0.0.2:44300"), ("Dev", "https://10.0.0.1:44300")] {
            let r = NewSystem { dil: String::new(), musteri: "Ornek".into(), ad: String::new(), rol: rol.into(), url: url.into(), sid: "ABC".into(), client: "100".into(),
                kullanici: "GIZLIKUL".into(), sifre: String::new(), paketler: vec!["ZPP".into()], tur: String::new() };
            sistem::add(&a.0, &k(&a), &r, |_, _, _| Ok(())).unwrap();
        }
        let e = duzenle::EditSystem { ad: "SAP-Ozel".into(), url: "https://10.0.0.1:44300".into(), client: "100".into(), sid: "ABC".into(), dil: String::new() };
        duzenle::update_system(&a.0, &k(&a), "Ornek", "SAP-Dev", &e, |_, _| Ok(())).unwrap();
        sistem::set_color(&a.0, &k(&a), "Ornek", "#123456").unwrap();
        fs::write(a.0.join("Ornek/CLAUDE.md"), "# Özel kural\n").unwrap();

        let t = export(&a.0, "Ornek").unwrap();
        assert!(!t.contains("GIZLIKUL"), "{t}");
        assert_eq!(preview(&t).unwrap().sistemler.len(), 2);
        assert_eq!(import(&b.0, &k(&b), &t, "YENI").unwrap(), "Ornek");
        let c = musteri::find(&b.0, "Ornek").unwrap();
        assert!(c.problems.is_empty() && c.color == "#123456", "{:?}", c.problems);
        let s: Vec<_> = c.systems.iter().map(|s| (s.name.as_str(), s.url.as_str(), s.read_only, s.sid.as_str())).collect();
        assert_eq!(s, [("SAP-Ozel", "https://10.0.0.1:44300", true, "ABC"), ("SAP-Prod", "https://10.0.0.2:44300", true, "ABC")]);
        assert_eq!(c.systems[0].user, "YENI");
        assert_eq!(fs::read_to_string(b.0.join("Ornek/CLAUDE.md")).unwrap(), "# Özel kural\n");
        assert!(import(&b.0, &k(&b), &t, "YENI").unwrap_err().contains("zaten var"));

        // Adı canlı olan sistem kilitli salt okunur eklenir.
        let canli = t.replace("\"Ornek\"", "\"Diger\"").replace("SAP-Ozel", "ASIL-CANLI");
        import(&b.0, &k(&b), &canli, "YENI").unwrap();
        let c = musteri::find(&b.0, "Diger").unwrap();
        assert!(c.systems.iter().all(|s| s.live && s.read_only_source == "flag"));

        // Bozuk bir bağlantı yarım müşteri bırakmaz.
        let bozuk = t.replace("\"Ornek\"", "\"Yarim\"").replace("https://10.0.0.2:44300", "ftp://x");
        assert!(import(&b.0, &k(&b), &bozuk, "YENI").is_err() && !b.0.join("Yarim").exists());
        assert!(import(&b.0, &k(&b), "{}", "YENI").is_err());
    }
}
