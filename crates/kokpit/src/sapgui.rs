//! SAP GUI'nin sistem listesi (SAPUILandscape.xml). Yalnızca teknik alanlar okunur:
//! not (Memo) alanlarında açık şifre bulunabildiği için metin içerikleri hiç işlenmez.

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GuiSystem {
    pub ad: String,
    pub sid: String,
    pub host: String,
    /// SAP örnek numarası (3200 portu -> "00").
    pub instance: String,
    /// SAP GUI'deki klasör; sistem hiçbir klasörde değilse çalışma alanının adı (ör. "Local").
    pub grup: String,
    /// SAP GUI SAProuter üzerinden bağlanıyor. ADT (HTTP) doğrudan erişim ister; VPN ile yine de çalışabilir.
    pub router: bool,
    /// Önerilen müşteri adı, müşteri / şirket içi ayrımı ve rol ("Dev" | "Test" | "Prod").
    pub musteri: String,
    pub dis: bool,
    pub rol: String,
}

fn attr(e: &BytesStart, name: &str) -> String {
    e.try_get_attribute(name).ok().flatten().and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok()).map(|v| v.trim().to_string()).unwrap_or_default()
}

/// Sistemin rolü: önce ad, belirsizse SID'nin son harfi.
pub fn role(name: &str, sid: &str) -> &'static str {
    let n = name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| n.contains(w));
    if has(&["canl", "prod", "live"]) {
        "Prod"
    } else if has(&["dev", "geliş"]) {
        "Dev"
    } else if has(&["qa", "test", "kalite"]) {
        "Test"
    } else {
        match sid.chars().last() {
            Some('P') => "Prod",
            Some('Q') => "Test",
            _ => "Dev",
        }
    }
}

pub fn parse(xml: &str) -> Vec<GuiSystem> {
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<String> = Vec::new(); // açık çalışma alanı ve klasör adları, dıştan içe
    let mut groups: HashMap<String, String> = HashMap::new(); // servis -> klasör
    let mut services: Vec<(String, GuiSystem)> = Vec::new();
    loop {
        let (e, open) = match reader.read_event() {
            Ok(Event::Start(e)) => (e, true),
            Ok(Event::Empty(e)) => (e, false),
            Ok(Event::End(e)) => {
                if matches!(e.name().as_ref(), "Workspace" | "Node") {
                    stack.pop();
                }
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        match e.name().as_ref() {
            "Workspace" | "Node" if open => stack.push(attr(&e, "name")),
            "Item" => {
                // Müşteri klasörü, çalışma alanının hemen altındaki klasördür; onun alt klasörleri aynı müşteriye aittir.
                if let Some(g) = stack.get(1).or(stack.first()) {
                    groups.entry(attr(&e, "serviceid")).or_insert_with(|| g.clone());
                }
            }
            "Service" if attr(&e, "type") == "SAPGUI" => {
                let server = attr(&e, "server");
                let (host, port) = server.rsplit_once(':').unwrap_or((&server, ""));
                if host.is_empty() {
                    continue; // mesaj sunucusu (yük dağıtımı) kaydı: tek bir adresi yok
                }
                let (ad, sid) = (attr(&e, "name"), attr(&e, "systemid").to_uppercase());
                services.push((
                    attr(&e, "uuid"),
                    GuiSystem {
                        rol: role(&ad, &sid).into(),
                        ad,
                        sid,
                        host: host.to_string(),
                        instance: port.strip_prefix("32").filter(|p| p.len() == 2).unwrap_or("00").to_string(),
                        grup: String::new(),
                        router: !attr(&e, "routerid").is_empty(),
                        musteri: String::new(),
                        dis: true,
                    },
                ));
            }
            _ => {}
        }
    }
    services
        .into_iter()
        .map(|(id, mut s)| {
            s.grup = groups.remove(&id).unwrap_or_default();
            // "Local" SAP GUI'nin varsayılan çalışma alanı: içinde klasöre konmamış sistemler şirket içi sayılır.
            s.dis = !s.grup.eq_ignore_ascii_case("local");
            s.musteri = if !s.dis {
                format!("Local-{}", s.sid)
            } else if s.grup.is_empty() {
                s.ad.split_whitespace().next().unwrap_or("").to_string()
            } else {
                s.grup.clone()
            };
            s
        })
        .collect()
}

pub fn list() -> Vec<GuiSystem> {
    let Ok(base) = std::env::var("APPDATA") else { return Vec::new() };
    let path = std::path::Path::new(&base).join("SAP").join("Common").join("SAPUILandscape.xml");
    crate::dosya::read_text(&path).map(|t| parse(&t)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_okunur_notlar_okunmaz() {
        let x = r#"<?xml version="1.0"?><Landscape><Workspaces>
          <Workspace name="Örnek &amp; Oğlu"><Item serviceid="1"/><Item serviceid="2"/></Workspace>
          <Workspace name="Local"><Item serviceid="3"/><Node name="Boş"/><Node name="Deneme A.Ş."><Item serviceid="6"/><Node name="Fiori"><Item serviceid="7"/></Node></Node><Item serviceid="8"/></Workspace></Workspaces><Services>
          <Service type="SAPGUI" uuid="1" name="Örnek DEV" systemid="ord" server="10.0.0.1:3201"><Memo>GIZLISIFRE</Memo></Service>
          <Service type="SAPGUI" uuid="2" name="Örnek Canlı" systemid="ORP" server="10.0.0.2:3200" routerid="r"/>
          <Service type="SAPGUI" uuid="3" name="Bizim" systemid="ISX" server="10.0.0.3:3200"/>
          <Service type="SAPGUI" uuid="4" name="Yalnız Test" systemid="YLQ" server="sap.ornek.com:3200"/>
          <Service type="SAPGUI" uuid="6" name="DEV" systemid="DED" server="10.0.0.6:3200"/>
          <Service type="SAPGUI" uuid="7" name="DEV Fiori" systemid="DFD" server="10.0.0.7:3200"/>
          <Service type="SAPGUI" uuid="8" name="Son" systemid="SON" server="10.0.0.8:3200"/>
          <Service type="SAPGUI" uuid="5" name="Mesaj" systemid="MSG" msid="m"/></Services></Landscape>"#;
        let l = parse(x);
        assert_eq!(l.len(), 7);
        assert!(!format!("{l:?}").contains("GIZLISIFRE"));
        assert_eq!((l[0].sid.as_str(), l[0].host.as_str(), l[0].instance.as_str()), ("ORD", "10.0.0.1", "01"));
        assert_eq!((l[0].musteri.as_str(), l[0].dis, l[0].router), ("Örnek & Oğlu", true, false));
        assert_eq!((l[1].grup.as_str(), l[1].router, l[1].rol.as_str()), ("Örnek & Oğlu", true, "Prod"));
        assert_eq!((l[2].musteri.as_str(), l[2].dis), ("Local-ISX", false));
        assert_eq!((l[3].musteri.as_str(), l[3].rol.as_str()), ("Yalnız", "Test"));
        // Klasör adı müşteri adıdır; alt klasör aynı müşteride kalır, kapanan klasör sonrakine bulaşmaz.
        assert_eq!((l[4].grup.as_str(), l[4].musteri.as_str(), l[4].dis), ("Deneme A.Ş.", "Deneme A.Ş.", true));
        assert_eq!(l[5].musteri, "Deneme A.Ş.");
        assert_eq!((l[6].grup.as_str(), l[6].musteri.as_str(), l[6].dis), ("Local", "Local-SON", false));
        assert!(parse("bozuk <").is_empty());
    }

    #[test]
    fn rol_addan_bulunur() {
        for (ad, sid, r) in [("X DEV/TEST", "XXQ", "Dev"), ("X CANLI S4", "S4P", "Prod"), ("X QA", "X", "Test"), ("X", "ABP", "Prod"), ("X", "S4H", "Dev")] {
            assert_eq!(role(ad, sid), r, "{ad}");
        }
    }
}
