//! `AGENTS.md` içindeki müşteri bilgilerini (sunucu, client, dil, SID, sürümler, ortam adresleri) bugünkü bağlantı
//! ayarlarıyla eşitler. Yalnızca var olan tablo satırlarının değeri değişir; kalan metne dokunulmaz, önce yedek alınır.

use crate::musteri::{Customer, System};
use crate::{adt, bilgi, dosya, kit, kural, musteri, sapgui};
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Yalnızca doldurulmamış (`<...>`) alanlar.
    Bos,
    /// Bağlantı ayarları yazılır; SAP'den okunanlar yalnızca boş alanlara.
    Baglanti,
    /// SAP'den okunan SID ve sürümler de yazılır ("Yeniden kur").
    Hepsi,
}

/// Değişen bir satır; kurulum sonucunda gösterilir.
#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    pub alan: String,
    pub eski: String,
    pub yeni: String,
}

const TYPE: &str = "Sistem tipi";
const RELEASE: &str = "ABAP release (SAP_BASIS)";
/// Sunucuya bağlı alanlar ve bilinmediklerinde yazılan değer.
const UNKNOWN: [(&str, &str); 3] = [(TYPE, "<S/4HANA on-premise ...>"), (RELEASE, "<755 / 758 ...>"), ("SAPUI5 sürümü (sistem)", "<1.96 / 1.108 ...>")];
const SERVER: &str = "MCP sunucusu";

/// Değeri değiştirir; Kokpit'in sistem özellikleri bölümüne dokunmaz. Satır yoksa None.
fn set(t: &str, label: &str, value: &str) -> Option<String> {
    let (a, b) = bilgi::find_block(t).unwrap_or((t.len(), t.len()));
    match adt::set_cell(&t[..a], label, value) {
        Some(x) => Some(x + &t[a..]),
        None => adt::set_cell(&t[b..], label, value).map(|x| format!("{}{x}", &t[..b])),
    }
}

/// Sunucu değişti: eski sunucudan okunmuş değerler boşaltılır, yenisi okununca dolar.
/// sap-adt sunucusu yazmadan önce SID'yi karşılaştırdığı için orada `sid` kalır.
pub fn moved(t: &str, sid: bool) -> String {
    let labels = UNKNOWN.iter().copied().chain(sid.then_some(("SID", "<SID>")));
    labels.fold(t.to_string(), |t, (l, v)| set(&t, l, v).unwrap_or(t))
}

/// `| DEV | host | kullanım |` satırındaki adres; sonraki sütunlar kalır.
fn set_host(t: &str, env: &str, host: &str) -> Option<String> {
    let mut done = false;
    let out = t.split_inclusive('\n').map(|l| {
        let p: Vec<&str> = l.splitn(4, '|').collect();
        if done || p.len() < 4 || !p[0].trim().is_empty() || p[1].trim() != env {
            return l.to_string();
        }
        done = true;
        format!("{}|{}| {host} |{}", p[0], p[1], p[3])
    }).collect();
    done.then_some(out)
}

/// Tablonun anlattığı sistem; hiçbirini anlatmıyorsa ana sistem. sap-adt sunucusu hep ana sistemi karşılaştırır.
fn described<'a>(c: &'a Customer, url: &str, client: &str) -> Option<&'a System> {
    let main = kit::main_of(c)?;
    if main.launcher == adt::LAUNCHER {
        return Some(main);
    }
    c.systems.iter().find(|s| !s.live && !url.is_empty() && bilgi::address(&s.url) == bilgi::address(url) && client.get(..3) == Some(s.client.as_str())).or(Some(main))
}

pub fn text(old: &str, c: &Customer, mode: Mode) -> (String, Vec<Change>) {
    let own = bilgi::without_block(old);
    let get = |l: &str| bilgi::cell(&own, l);
    let (url, client) = (get("ADT URL"), get(adt::CLIENT_ROW));
    let Some(s) = described(c, &url, &client) else { return (old.into(), vec![]) };
    let is_adt = s.launcher == adt::LAUNCHER;
    let info = s.bilgi.clone().unwrap_or_default();
    let same_url = url.is_empty() || bilgi::address(&url) == bilgi::address(&s.url);
    if mode == Mode::Bos && !(same_url && (client.is_empty() || client.get(..3) == Some(s.client.as_str()))) {
        return (old.into(), vec![]); // tablo başka bir sistemi anlatıyor; onun boşları bununla doldurulmaz
    }
    let new_host = !url.is_empty() && !kit::host(&url).eq_ignore_ascii_case(&kit::host(&s.url));
    let (mut t, mut changes) = (if new_host { moved(old, !is_adt) } else { old.to_string() }, vec![]);
    // Karşılaştırma ilk değerle yapılır: boşaltılıp aynı değerle dolan alan değişmiş sayılmaz.
    let mut put = |label: &str, value: String, over: bool| {
        let now = bilgi::cell(&bilgi::without_block(&t), label);
        let flat = |x: &str| x.replace(['`', ' '], "").to_uppercase();
        if value.is_empty() || (!now.is_empty() && (!over || flat(&now) == flat(&value))) {
            return;
        }
        if let Some(x) = set(&t, label, &value.replace('|', "/")) {
            t = x;
        }
    };
    let force = mode != Mode::Bos;
    if !is_adt && !get(SERVER).is_empty() && !get(SERVER).contains("abap-remote-fs") {
        put("Bağlantı adı", s.name.clone(), force);
        put("MCP bağlantı kimliği", s.name.clone(), force);
        put(SERVER, format!("`{}` → .mcp.json", s.name), force);
    }
    if !same_url || url.is_empty() {
        put("ADT URL", s.url.clone(), force);
    }
    // Dil ayarda yazmıyorsa tabloda yazan kalır.
    let lang = if s.dil.is_empty() { client.split_once('/').map(|x| x.1.trim()).filter(|x| !x.is_empty()).unwrap_or(adt::language_of(s)) } else { &s.dil };
    put(adt::CLIENT_ROW, format!("{} / {lang}", s.client), force);
    if s.sid.is_empty() { put("SID", info.sid.clone(), mode == Mode::Hepsi) } else { put("SID", s.sid.clone(), force) }
    let all = mode == Mode::Hepsi;
    // Elle ayrıntılandırılmış sistem tipi, sürüm aynıysa kalır.
    put(TYPE, kit::system_type(&info), all && !info.release.is_empty() && info.release != get(RELEASE));
    put(RELEASE, info.release.clone(), all);
    put(UNKNOWN[2].0, info.ui5.clone(), all);

    let hosts = |f: &dyn Fn(&&System) -> bool| c.systems.iter().filter(|x| x.name != s.name && f(x)).map(|x| kit::host(&x.url)).collect::<Vec<_>>();
    let test = hosts(&|x| !x.live && sapgui::role(&x.name, "") == "Test");
    for (env, list) in [("DEV", vec![kit::host(&s.url)]), ("QA", test), ("PRD", hosts(&|x| x.live))] {
        let now = bilgi::cell(&t, env);
        let known = list.iter().any(|h| now.to_lowercase().contains(&h.to_lowercase()));
        if let Some(h) = list.first().filter(|h| !h.is_empty() && !known && (force || now.is_empty())) {
            t = set_host(&t, env, h).unwrap_or(t);
        }
    }

    let now = bilgi::without_block(&t);
    let labels = ["Bağlantı adı", "MCP bağlantı kimliği", SERVER, "ADT URL", adt::CLIENT_ROW, "SID", TYPE, RELEASE, UNKNOWN[2].0, "DEV", "QA", "PRD"];
    for l in labels {
        let (a, b) = (get(l).replace('`', ""), bilgi::cell(&now, l).replace('`', ""));
        if a != b {
            changes.push(Change { alan: l.into(), eski: a, yeni: b });
        }
    }
    (t, changes)
}

/// Tabloda satırı olup doldurulmamış sistem bilgileri.
pub fn blanks(t: &str) -> Vec<&'static str> {
    let own = bilgi::without_block(t);
    let open = |label: &str| own.lines().any(|l| {
        let mut p = l.trim().trim_start_matches('|').split('|').map(|x| x.trim().trim_matches('`').trim());
        p.next() == Some(label) && p.next().is_some_and(|v| v.is_empty() || v.starts_with('<'))
    });
    ["ADT URL", adt::CLIENT_ROW, "SID", TYPE, RELEASE, UNKNOWN[2].0].into_iter().filter(|l| open(l)).collect()
}

/// Müşterinin `AGENTS.md` dosyasını eşitler; değişen satırları döndürür. Dosya yoksa bir şey yapmaz.
pub fn apply(mcp: &Path, kokpit: &Path, id: &str, mode: Mode) -> Result<Vec<Change>, String> {
    let c = musteri::find(mcp, id)?;
    let path = mcp.join(&c.id).join("AGENTS.md");
    let Some(old) = dosya::read_text(&path) else {
        return if path.exists() { Err("AGENTS.md okunamadı.".into()) } else { Ok(vec![]) };
    };
    let (new, changes) = text(&old, &c, mode);
    if new != old {
        dosya::backup(kokpit, &c.id, &path)?;
        dosya::write_safe(&path, &new).map_err(|e| format!("AGENTS.md yazılamadı: {e}"))?;
    }
    Ok(changes)
}

/// Bağlantı değişince: tablo, `CLAUDE.md`'deki bağlantı satırı, sistem özellikleri ve uygulama ayrıntıları yenilenir.
/// Yazılamadıysa nedenini döndürür; bağlantı değişikliği yine geçerlidir.
pub fn after_change(mcp: &Path, kokpit: &Path, id: &str) -> Option<String> {
    let r = apply(mcp, kokpit, id, Mode::Baglanti).and_then(|_| kural::sync_known(mcp, kokpit, id)).and_then(|_| bilgi::sync(mcp, kokpit, id));
    r.err().map(|e| format!("Talimat dosyaları güncellenemedi: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use crate::duzenle::{update_system, EditSystem};
    use std::fs;
    use std::path::PathBuf;

    fn oku(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap()
    }

    /// vsp müşterisi: yazılabilir geliştirme ve kilitli test sistemi; talimatları kurulmuş.
    fn vsp(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        fs::create_dir_all(a.join(".kokpit")).unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{
            "SAP-Dev":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:Ornek:SAP-Dev","yok/vsp.exe","--url","https://10.0.0.1:44300","--client","100","--allowed-packages","ZPP"]},
            "SAP-Test":{"command":"vsp-baslat.exe","args":["SAP-Kokpit:Ornek:SAP-Test","yok/vsp.exe","--url","https://qas.ornek.local","--client","200","--read-only"]}}}"#).unwrap();
        fs::write(a.join(".kokpit/sistemler.json"), r#"{"sistemler":[{"url":"https://10.0.0.1:44300","client":"100","sid":"ABC","urun":"S/4HANA 2023","release":"758","ui5":"1.120.7"},
            {"url":"https://sap.yeni.local:44301","client":"300","sid":"XYZ","urun":"ECC","release":"750","ui5":"1.71.40"}]}"#).unwrap();
        fs::write(a.join("CLAUDE.md"), "# Ornek: Proje Kuralları\n\n## Sistem\n- Bağlantı: MCP sunucusu `SAP-Dev` (geliştirme sistemi), client 100. Notum client 100.\n").unwrap();
        kural::sync(&d.0, &k, "Ornek").unwrap();
        (d, k, a)
    }

    fn duzenle(d: &Gecici, k: &Path, r: EditSystem) {
        update_system(&d.0, k, "Ornek", "SAP-Dev", &r, |_, _| Ok(())).unwrap();
        assert_eq!(after_change(&d.0, k, "Ornek"), None);
    }

    #[test]
    fn baglanti_degisince_talimatlar_guncellenir() {
        let (d, k, a) = vsp("esitle-vsp");
        let var = |x: &str| { let t = oku(a.join("AGENTS.md")); assert!(t.contains(x), "{x}\n{t}") };
        for x in ["| SID | ABC |", "| Client / dil | 100 / TR |", "| DEV | 10.0.0.1 |", "| QA | qas.ornek.local |"] {
            var(x);
        }
        fs::write(a.join("AGENTS.md"), oku(a.join("AGENTS.md")) + "\n## Benim\n\nkalsın 100\n").unwrap();
        let r = |url: &str, client: &str, sid: &str, dil: &str| EditSystem { ad: "SAP-Dev".into(), url: url.into(), client: client.into(), sid: sid.into(), dil: dil.into() };

        // Client ve dil: aynı sunucu olduğu için sürümler kalır.
        duzenle(&d, &k, r("https://10.0.0.1:44300", "110", "ABC", "EN"));
        for x in ["| SID | ABC |", "| Client / dil | 110 / EN |", "| ABAP release (SAP_BASIS) | 758 |", "kalsın 100"] {
            var(x);
        }
        assert!(oku(a.join("CLAUDE.md")).contains("client 110."), "{}", oku(a.join("CLAUDE.md")));

        // Bilinmeyen sunucu: eski sunucunun SID'si ve sürümleri kalmaz.
        duzenle(&d, &k, r("https://bilinmeyen.local:44300", "110", "", "EN"));
        for x in ["| SID | <SID> |", "| ABAP release (SAP_BASIS) | <", "| DEV | bilinmeyen.local |", "| ADT URL | https://bilinmeyen.local:44300 |"] {
            var(x);
        }
        // Özellikleri okunmuş sunucu; ad da değişir.
        duzenle(&d, &k, EditSystem { ad: "SAP-Yeni".into(), ..r("https://sap.yeni.local:44301", "300", "xyz", "TR") });
        for x in ["| SID | XYZ |", "| Client / dil | 300 / TR |", "| ABAP release (SAP_BASIS) | 750 |", "| SAPUI5 sürümü (sistem) | 1.71.40 |", "| Sistem tipi | ECC |",
            "| DEV | sap.yeni.local | ADT", "| MCP bağlantı kimliği | SAP-Yeni |", "| MCP sunucusu | `SAP-Yeni` → .mcp.json |", "kalsın 100"] {
            var(x);
        }
    }

    #[test]
    fn yeniden_kur_eskimis_bilgiyi_duzeltir() {
        let (d, k, a) = vsp("esitle-kur");
        let dogru = oku(a.join("AGENTS.md"));
        let eski = dogru.replace("| Client / dil | 100 / TR |", "| Client / dil | 900 / DE |").replace("https://10.0.0.1:44300", "https://eski.local")
            .replace("| SID | ABC |", "| SID | ESK |").replace("| DEV | 10.0.0.1 |", "| DEV | eski.local |").replace("(SAP_BASIS) | 758", "(SAP_BASIS) | 740");
        fs::write(a.join("AGENTS.md"), &eski).unwrap();
        fs::write(a.join("CLAUDE.md"), oku(a.join("CLAUDE.md")).replace("(geliştirme sistemi), client 100", "(geliştirme sistemi), client 900")).unwrap();
        let r = crate::onarim::setup(&d.0, &k, "Ornek").unwrap();
        // Dil .mcp.json'da yazmıyor: tablodaki kalır.
        assert_eq!(oku(a.join("AGENTS.md")), dogru.replace("100 / TR", "100 / DE"));
        assert!(oku(a.join("CLAUDE.md")).contains("(geliştirme sistemi), client 100. Notum client 100."));
        assert!(r.degisen.contains(&Change { alan: "SID".into(), eski: "ESK".into(), yeni: "ABC".into() }), "{r:?}");
        assert!(crate::onarim::setup(&d.0, &k, "Ornek").unwrap().degisen.is_empty());
    }

    #[test]
    fn sap_adt_musterisi_de_guncellenir() {
        let d = Gecici::new("esitle-adt");
        let (k, a) = (d.0.join("_kokpit"), d.0.join("Ornek"));
        fs::create_dir_all(a.join(".sap-adt")).unwrap();
        fs::write(a.join(".mcp.json"), r#"{"mcpServers":{"sap-adt":{"command":"vsp-baslat.exe","args":["--sap-adt","Ornek","s.mjs","c.json"]}}}"#).unwrap();
        fs::write(a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local","client":"100","language":"TR","user":"U","password":"env:X"}},"packages":{"allow":["ZPP"]}}"#).unwrap();
        kural::sync(&d.0, &k, "Ornek").unwrap();
        let t = oku(a.join("AGENTS.md")).replace("| SID | <SID> |", "| SID | ABC |").replace("(SAP_BASIS) | <755 / 758 ...>", "(SAP_BASIS) | 758");
        fs::write(a.join("AGENTS.md"), t).unwrap();
        duzenle(&d, &k, EditSystem { ad: "SAP-Dev".into(), url: "https://yeni.local:44300".into(), client: "300".into(), sid: String::new(), dil: "EN".into() });
        let t = oku(a.join("AGENTS.md"));
        // Sunucu SID'yi karşılaştırır: bilinmeyen SID'nin yerine boş yazılmaz.
        for x in ["| ADT URL | https://yeni.local:44300 |", "| Client / dil | 300 / EN |", "| DEV | yeni.local |", "| SID | ABC |", "(SAP_BASIS) | <", "| MCP bağlantı kimliği | sap-dev |"] {
            assert!(t.contains(x), "{x}\n{t}");
        }
        assert!(oku(a.join("CLAUDE.md")).contains("sap-adt"));
    }

    #[test]
    fn kurallar_ortak_olanla_esitlenir() {
        let (d, k, a) = vsp("esitle-kural");
        crate::ayar::set_rule(&k, Some("Ornek"), "SELECT_STAR", false).unwrap();
        crate::ayar::set_rule(&k, Some("Baska"), "SELECT_STAR", false).unwrap();
        let (ezme, ajan) = (a.join(".ai-rules/local/Overrides/isim.md"), a.join(".claude/agents/sap-reviewer.md"));
        let kit_ajani = oku(ajan.clone());
        fs::write(&ezme, "# İsim\n\nfarklı").unwrap();
        fs::write(&ajan, "benim").unwrap();
        fs::write(a.join(".ai-rules/local/SapProcess/surec.md"), "süreç").unwrap();
        kural::sync(&d.0, &k, "Ornek").unwrap();
        assert!(oku(a.join("AGENTS.md")).contains("Overrides/isim.md") && oku(a.join(".ai-rules/local/Overrides/kokpit.md")).contains("## Kapalı kurallar"));

        let o = kural::own(&d.0, &k, "Ornek").unwrap();
        assert_eq!((o.kapali.len(), o.acik.len()), (1, 0));
        assert_eq!(o.dosyalar, [".ai-rules/local/Overrides/isim.md", ".claude/agents/sap-reviewer.md"]);
        kural::reset(&d.0, &k, "Ornek").unwrap();
        assert!(!ezme.exists() && oku(ajan) == kit_ajani);
        assert!(!oku(a.join("AGENTS.md")).contains("isim.md") && !oku(a.join(".ai-rules/local/Overrides/kokpit.md")).contains("## Kapalı kurallar"));
        // Süreç bilgisi kural değildir; başka müşterinin seçimi de kalır.
        assert!(a.join(".ai-rules/local/SapProcess/surec.md").is_file() && crate::ayar::read(&k).customers["Baska"].is_object());
        let yedek: Vec<String> = fs::read_dir(k.join("yedek/Ornek")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(yedek.iter().any(|n| n.ends_with("-isim.md")) && yedek.iter().any(|n| n.ends_with("-sap-reviewer.md")), "{yedek:?}");
        let o = kural::own(&d.0, &k, "Ornek").unwrap();
        assert!(o.kapali.is_empty() && o.dosyalar.is_empty());
    }
}
