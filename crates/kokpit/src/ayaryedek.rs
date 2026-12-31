//! Ayarların tek dosyalık yedeği: Kokpit ayarları, müşterilerin bağlantı ve kural dosyaları, elle değiştirilmiş ortak
//! kurallar ve geçmiş. Şifreler, uygulama kodları ve belgeler girmez. Geri yükleme var olan müşteriye dokunmaz.

use crate::{ayar, dosya, gecmis, kit, kural, kurulum, musteri, onarim, sistem, tasi};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

const KIND: &str = "sap-kokpit-yedek";
const VERSION: u32 = 1;
const LOCAL: &str = ".ai-rules\\local";
const SKIP: [&str; 2] = ["package.json", "package-lock.json"];

#[derive(Serialize, Deserialize)]
struct Bundle {
    tur: String,
    surum: u32,
    zaman: String,
    /// Yedeğin alındığı proje ve program klasörleri; dosyalardaki yollar geri yüklenirken yenilerine çevrilir.
    kok: PathBuf,
    program: PathBuf,
    ayarlar: Value,
    gecmis: gecmis::Store,
    /// Elle değiştirilmiş ortak kural dosyaları.
    ortak: BTreeMap<String, String>,
    musteriler: BTreeMap<String, Folder>,
}

#[derive(Serialize, Deserialize, Default)]
struct Folder {
    dosyalar: BTreeMap<String, String>,
    /// vsp müşterisine kopyalanan ajanların özetleri; olmadan ajanlar kullanıcının dosyası sanılır.
    ajanlar: Option<String>,
}

#[derive(Serialize)]
pub struct Made {
    pub metin: String,
    pub musteri: usize,
    pub uyarilar: Vec<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub zaman: String,
    /// Eklenecek ve burada zaten olduğu için atlanacak müşteriler.
    pub yeni: Vec<String>,
    pub var: Vec<String>,
    pub degisiklik: usize,
    /// Bu bilgisayarda kaydedilmiş ayar var; geri yüklenirse yerlerine yedektekiler geçer.
    pub ayar_var: bool,
}

#[derive(Serialize, Debug)]
pub struct Restored {
    pub eklenen: Vec<String>,
    pub uyarilar: Vec<String>,
}

// ---------- Şifre temizliği ----------

/// Gerçek değer değil de yer tutucu mu: `env:SIFRE`, `${SIFRE}`, `%SIFRE%`.
fn reference(v: &str) -> bool {
    let v = v.trim().trim_matches(['"', '\'']);
    v.is_empty() || v.starts_with("env:") || v.starts_with('$') || v.starts_with('%')
}

fn secret(key: &str) -> bool {
    dosya::is_secret_key(key) || key.to_uppercase().contains("AUTHORIZATION")
}

fn clean_json(v: &mut Value) -> bool {
    let mut hit = false;
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x {
                    Value::String(s) if secret(k) && !reference(s) => {
                        *s = String::new();
                        hit = true;
                    }
                    _ => hit |= clean_json(x),
                }
            }
        }
        Value::Array(l) => {
            let mut after = false; // önceki öğe `--password` idi
            for x in l {
                let Value::String(s) = x else {
                    hit |= clean_json(x);
                    after = false;
                    continue;
                };
                let flag = s.starts_with('-') && secret(s.split('=').next().unwrap_or(""));
                if after && !s.starts_with('-') && !reference(s) {
                    *s = String::new();
                    hit = true;
                } else if let Some((k, _)) = s.clone().split_once('=').filter(|(_, val)| flag && !reference(val)) {
                    *s = format!("{k}=");
                    hit = true;
                }
                after = flag && !s.contains('=');
            }
        }
        _ => {}
    }
    hit
}

/// `ANAHTAR=değer` satırlarındaki şifreyi siler. Betiklerde yalnızca düz atamalara dokunulur.
fn clean_lines(t: &str, script: bool) -> String {
    t.split_inclusive('\n').map(|l| {
        let body = l.trim_end_matches(['\r', '\n']);
        let head = body.trim_start().to_lowercase();
        let plain = !script || head.starts_with("set ") || head.starts_with("@set ") || head.starts_with("$env:");
        match body.find('=') {
            Some(i) if plain && !head.starts_with(['#', ';']) && secret(&body[..i]) && !reference(&body[i + 1..]) => {
                let quote = if body[i + 1..].trim_start().starts_with('"') { " \"\"" } else { "" };
                format!("{}{quote}{}", &body[..=i], &l[body.len()..])
            }
            _ => l.to_string(),
        }
    }).collect()
}

/// Dosyanın şifresiz hâli. Şifre içerebilecek ama çözülemeyen dosya `None`.
fn clean(rel: &str, t: String) -> Option<String> {
    let ext = rel.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "json" | "jsonc" | "code-workspace" => match dosya::parse_jsonc(&t) {
            Some(mut v) => Some(if clean_json(&mut v) { sistem::pretty(&v) } else { t }),
            None => (!dosya::is_secret_key(&t)).then_some(t),
        },
        "env" | "toml" => Some(clean_lines(&t, false)),
        "cmd" | "bat" | "ps1" => Some(clean_lines(&t, true)),
        _ => Some(t),
    }
}

// ---------- Yedekleme ----------

/// Yedeğe girebilecek dosya mı? Geri yüklerken de denetlenir: yedek, başka bir yere yazdıramaz.
fn wanted(rel: &str) -> bool {
    let l = rel.to_lowercase().replace('/', "\\");
    let p = Path::new(rel);
    let safe = !rel.contains(':') && !rel.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)));
    let place = !l.contains('\\') || [".sap-adt\\", ".claude\\", ".vscode\\", ".codex\\", ".cursor\\", ".ai-rules\\local\\"].iter().any(|d| l.starts_with(d));
    let kind = tasi::is_text(&l) || (l.ends_with(".pem") && l.starts_with(".sap-adt\\"));
    safe && place && kind && !SKIP.contains(&l.as_str())
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut l = tasi::customer_files(dir);
    // Bağlantıyla başka yere açılan klasör müşterinin kendi dosyası değildir.
    let own = |rel: &str| fs::symlink_metadata(dir.join(rel)).is_ok_and(|m| m.is_dir());
    if own(".ai-rules") && own(LOCAL) {
        tasi::text_files(&dir.join(LOCAL), true, &mut l);
    }
    if own(".sap-adt") {
        l.extend(fs::read_dir(dir.join(".sap-adt")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pem")));
    }
    l
}

pub fn make(mcp: &Path, kokpit: &Path) -> Result<Made, String> {
    let mut uyarilar = vec![];
    let mut musteriler = BTreeMap::new();
    for id in tasi::customers(mcp) {
        let dir = mcp.join(&id);
        let mut f = Folder { ajanlar: dosya::read_text(&kit::agent_manifest(kokpit, &id)), ..Default::default() };
        for p in files(&dir) {
            let rel = p.strip_prefix(&dir).map_err(|e| e.to_string())?.to_string_lossy().to_string();
            if !wanted(&rel) {
                continue;
            }
            match dosya::read_text(&p).and_then(|t| clean(&rel, t)) {
                Some(t) => drop(f.dosyalar.insert(rel, t)),
                None => uyarilar.push(format!("{id}: {rel} okunamadığı için yedeğe girmedi.")),
            }
        }
        musteriler.insert(id, f);
    }
    let b = Bundle {
        tur: KIND.into(), surum: VERSION, zaman: dosya::timestamp(), kok: mcp.into(), program: kurulum::program_dir(kokpit),
        ayarlar: ayar::raw(kokpit)?, gecmis: gecmis::load(&gecmis::data_dir(kokpit))?, ortak: kit::own_shared(mcp).into_iter().collect(), musteriler,
    };
    let metin = serde_json::to_string(&b).map_err(|e| e.to_string())?;
    Ok(Made { metin, musteri: b.musteriler.len(), uyarilar })
}

// ---------- Geri yükleme ----------

fn parse(text: &str) -> Result<Bundle, String> {
    const BAD: &str = "Bu dosya bir Kokpit ayar yedeği değil.";
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| BAD)?;
    if v["tur"] != KIND {
        return Err(BAD.into());
    }
    if v["surum"].as_u64().is_none_or(|s| s > u64::from(VERSION)) {
        return Err("Bu yedek daha yeni bir Kokpit ile alınmış; önce Kokpit'i güncelleyin.".into());
    }
    let b: Bundle = serde_json::from_value(v).map_err(|_| "Yedek dosyası bozuk.")?;
    if let Some(id) = b.musteriler.keys().find(|id| !musteri::is_customer_name(id) || id.ends_with(['.', ' ']) || id.contains(['<', '>', '"', '|', '?', '*'])) {
        return Err(format!("Yedekteki müşteri adı geçersiz: {id}"));
    }
    let inner = b.musteriler.values().flat_map(|f| f.dosyalar.keys()).find(|r| !wanted(r));
    if let Some(r) = inner.or(b.ortak.keys().find(|r| !kit::is_shared(r))) {
        return Err(format!("Yedekte beklenmeyen bir dosya var: {r}"));
    }
    Ok(b)
}

pub fn preview(mcp: &Path, kokpit: &Path, text: &str) -> Result<Preview, String> {
    let b = parse(text)?;
    let (var, yeni) = b.musteriler.into_keys().partition(|id| fs::symlink_metadata(mcp.join(id)).is_ok());
    Ok(Preview {
        zaman: b.zaman, yeni, var, degisiklik: b.gecmis.change_count(),
        ayar_var: ayar::raw(kokpit).map_or(true, |v| v.as_object().is_some_and(|o| !o.is_empty())),
    })
}

fn write_customer(mcp: &Path, id: &str, f: &Folder, fix: &dyn Fn(&str) -> String) -> Result<(), String> {
    let (tmp, dir) = (mcp.join(format!(".{id}.kokpit-gecici")), mcp.join(id));
    let _ = fs::remove_dir_all(&tmp);
    let result = f.dosyalar.iter().try_for_each(|(rel, t)| {
        let p = tmp.join(rel);
        fs::create_dir_all(p.parent().unwrap_or(&tmp)).and_then(|_| dosya::write_safe(&p, &fix(t))).map_err(|e| format!("{rel} yazılamadı: {e}"))
    }).and_then(|_| fs::create_dir_all(&tmp).and_then(|_| fs::rename(&tmp, &dir)).map_err(|e| format!("Klasör oluşturulamadı: {e}")));
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result
}

/// `with_settings`: Kokpit ayarları da geri yüklensin (var olanlar yedeklenir). Bağlantılar salt okunur gelir.
pub fn restore(mcp: &Path, kokpit: &Path, text: &str, with_settings: bool) -> Result<Restored, String> {
    let b = parse(text)?;
    let mut warn = vec![];
    let program = kurulum::program_dir(kokpit);
    let roots = [(b.program.to_string_lossy().to_string(), program.to_string_lossy().to_string()), (b.kok.to_string_lossy().to_string(), mcp.to_string_lossy().to_string())];
    let fix = |t: &str| roots.iter().filter(|(old, _)| !old.is_empty()).fold(t.to_string(), |s, (old, new)| tasi::replace_root(&s, old, new));

    let existing = tasi::customers(mcp);
    if with_settings {
        // Burada zaten olan müşterilerde neyin kapatıldığını yedek değil, bu bilgisayardaki kayıt bilir.
        let here = ayar::extensions(kokpit).map(|e| e.applied).unwrap_or_default();
        ayar::restore(kokpit, &b.ayarlar)?;
        for id in &existing {
            ayar::set_closed(kokpit, id, here.get(id).cloned())?;
        }
    }
    if let Err(e) = gecmis::import(&gecmis::data_dir(kokpit), b.gecmis, &b.kok) {
        warn.push(e);
    }
    let mut eklenen = vec![];
    for (id, f) in b.musteriler.iter().filter(|(id, _)| fs::symlink_metadata(mcp.join(id)).is_err()) {
        if let Err(e) = write_customer(mcp, id, f, &fix) {
            warn.push(format!("{id}: {e}"));
            continue;
        }
        eklenen.push(id.clone());
        if let Some(a) = &f.ajanlar {
            let p = kit::agent_manifest(kokpit, id);
            let done = fs::create_dir_all(p.parent().unwrap_or(kokpit)).and_then(|_| dosya::write_safe(&p, a));
            warn.extend(done.err().map(|e| format!("{id}: {e}")));
        }
        let c = musteri::find(mcp, id)?;
        // Yazma izni yeni bilgisayarda kendiliğinden açık gelmesin.
        for s in c.systems.iter().filter(|s| !s.read_only && s.read_only_source != "flag") {
            warn.extend(musteri::set_read_only(mcp, kokpit, id, &s.name, true, None).err().map(|e| format!("{id} · {}: {e}", s.name)));
        }
        if c.systems.is_empty() {
            warn.extend(sistem::create_workspace(mcp, kokpit, id).err().map(|e| format!("{id}: {e}")));
            continue;
        }
        match onarim::setup(mcp, kokpit, id) {
            Ok(r) => warn.extend(r.uyarilar.into_iter().map(|u| format!("{id}: {u}"))),
            Err(e) => warn.push(format!("{id}: {e}")),
        }
    }
    // Ortak dosyalar kit kurulduktan sonra yazılır: Kokpit onları elle değiştirilmiş olarak tanır ve ezmez.
    for (rel, t) in &b.ortak {
        let p = mcp.join(rel);
        let now = dosya::read_text(&p);
        if now.as_ref() == Some(t) {
            continue;
        }
        if p.exists() && now != kit::shared_text(rel) {
            warn.push(format!("{rel} burada da değiştirilmiş; yedekteki hâli yazılmadı."));
            continue;
        }
        if let Err(e) = fs::create_dir_all(p.parent().unwrap_or(mcp)).and_then(|_| dosya::write_safe(&p, t)) {
            warn.push(format!("{rel} yazılamadı: {e}"));
        }
    }
    if with_settings {
        for id in existing {
            warn.extend(kural::sync_known(mcp, kokpit, &id).err().map(|e| format!("{id}: {e}")));
        }
    }
    Ok(Restored { eklenen, uyarilar: warn })
}

/// Yedek dosyasının adı.
pub fn file_name() -> String {
    format!("SAP-Kokpit-yedek-{}.json", dosya::timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use serde_json::json;

    fn yaz(p: PathBuf, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
    fn oku(p: PathBuf) -> String {
        fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }
    fn kur(ad: &str) -> (Gecici, PathBuf, PathBuf) {
        let d = Gecici::new(ad);
        let m = d.0.join("Kok");
        fs::create_dir_all(m.join("_kokpit")).unwrap();
        let k = m.join("_kokpit");
        (d, m, k)
    }

    #[test]
    fn yedek_baska_bilgisayarda_acilir() {
        let (_d, m, k) = kur("ayedek");
        let a = m.join("Ornek");
        let program = kurulum::program_dir(&k).join("vsp-baslat.exe");
        yaz(a.join(".mcp.json"), &json!({"mcpServers":{"sap-adt":{"command":program,"args":["--sap-adt","Ornek","s.mjs",a.join(".sap-adt").join("config.json")]}}}).to_string());
        yaz(a.join(".sap-adt/config.json"), r#"{"defaultSystem":"SAP-Dev","systems":{"SAP-Dev":{"host":"https://dev.ornek.local:44300","client":"100","user":"U","password":"env:SAP_X","readOnly":false}},"packages":{"allow":["ZPP"]}}"#);
        yaz(a.join("app/webapp/index.html"), "<html>");
        yaz(a.join("docs/not.md"), "BELGEMETNI");
        let r = onarim::setup(&m, &k, "Ornek").unwrap();
        assert!(m.join(".ai-rules").is_dir(), "{r:?}");
        yaz(a.join(".env"), "SAP_USER=U\r\nSAP_PASSWORD=COKGIZLI\r\n");
        yaz(a.join(".ai-rules/local/Overrides/benim.md"), "kuralım");
        ayar::set_developer(&k, "BEN").unwrap();
        let ortak = ".ai-rules\\AgentRules\\common.md";
        let degisik = oku(m.join(ortak)) + "\nekledim\n";
        yaz(m.join(ortak), &degisik);

        let y = make(&m, &k).unwrap();
        assert!(!y.metin.contains("COKGIZLI") && !y.metin.contains("<html>") && !y.metin.contains("BELGEMETNI"));
        assert!(y.uyarilar.is_empty() && y.musteri == 1);

        let (_d2, m2, k2) = kur("ayedek2");
        let p = preview(&m2, &k2, &y.metin).unwrap();
        assert_eq!((p.yeni, p.var.len(), p.ayar_var), (vec!["Ornek".to_string()], 0, false));
        let r = restore(&m2, &k2, &y.metin, true).unwrap();
        assert_eq!((r.eklenen, r.uyarilar), (vec!["Ornek".to_string()], Vec::<String>::new()));
        let c = musteri::find(&m2, "Ornek").unwrap();
        assert!(c.systems[0].read_only && c.systems[0].client == "100" && c.systems[0].user == "U");
        let mcp = oku(m2.join("Ornek/.mcp.json"));
        assert!(!mcp.contains(&sistem::pretty(&json!(m)).trim().trim_matches('"').to_string()), "eski yol kaldı: {mcp}");
        assert_eq!(oku(m2.join("Ornek/.env")), "SAP_USER=U\r\nSAP_PASSWORD=\r\n");
        assert_eq!(oku(m2.join("Ornek/.ai-rules/local/Overrides/benim.md")), "kuralım");
        assert_eq!((oku(m2.join(ortak)), ayar::read(&k2).gelistirici.as_str()), (degisik.clone(), "BEN"));
        // Sonraki kurulum, geri gelen elle değişikliği ezmez ve uyarı çıkarmaz.
        onarim::setup(&m2, &k2, "Ornek").unwrap();
        assert_eq!(oku(m2.join(ortak)), degisik);
        assert!(!m2.join(format!("{ortak}.yeni")).exists());

        // İkinci kez: var olan müşteriye dokunulmaz.
        yaz(m2.join("Ornek/CLAUDE.md"), "benim");
        let r = restore(&m2, &k2, &y.metin, false).unwrap();
        assert!(r.eklenen.is_empty() && oku(m2.join("Ornek/CLAUDE.md")) == "benim");
    }

    /// Bu bilgisayardaki gerçek proje klasöründe, yalnızca okuyarak; sayılar dışında bir şey yazmaz.
    #[test]
    #[ignore]
    fn gercek_klasorun_durumu_ve_yedegi() {
        let mcp = kasa::project_dir().unwrap();
        for r in crate::kdurum::list(&mcp, &mcp) {
            println!("durum: {} {} {} {}", r.kurallar.durum, r.ajanlar.durum, r.beceriler.durum, r.bilgi.durum);
        }
        let y = make(&mcp, &mcp.join("_kokpit")).unwrap();
        let b = parse(&y.metin).unwrap();
        println!("yedek: {} müşteri, {} dosya, {} ortak, {} KB, {} uyarı", y.musteri, b.musteriler.values().map(|f| f.dosyalar.len()).sum::<usize>(), b.ortak.len(), y.metin.len() / 1024, y.uyarilar.len());
    }

    #[test]
    fn sifreler_silinir_yer_tutucular_kalir() {
        let c = |n: &str, t: &str| clean(n, t.into()).unwrap();
        assert_eq!(c(".env", "A=1\nSAP_PASSWORD=x\n# API_KEY=y\nTOKEN=${T}\n"), "A=1\nSAP_PASSWORD=\n# API_KEY=y\nTOKEN=${T}\n");
        let j = c(".mcp.json", r#"{"a":{"args":["--user","U","--password","x","--token=y","-v"],"env":{"API_KEY":"k","P":"1"},"headers":{"Authorization":"Bearer z"}},"password":"env:S"}"#);
        let v: Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["a"]["args"], json!(["--user", "U", "--password", "", "--token=", "-v"]));
        assert_eq!((&v["a"]["env"], &v["a"]["headers"]["Authorization"], &v["password"]), (&json!({"API_KEY":"","P":"1"}), &json!(""), &json!("env:S")));
        assert_eq!(c("x.toml", "api_key = \"k\"\nb = 1\n"), "api_key = \"\"\nb = 1\n");
        assert_eq!(c("b.cmd", "set SAP_PASSWORD=x\r\nif \"%TOKEN%\"==\"\" goto a\r\nset P_TOKEN=%1\r\n"), "set SAP_PASSWORD=\r\nif \"%TOKEN%\"==\"\" goto a\r\nset P_TOKEN=%1\r\n");
        assert!(clean("bozuk.json", "{ \"password\": \"x\"".into()).is_none());
    }

    #[test]
    fn yedek_klasor_disina_yazdiramaz() {
        let (_d, m, k) = kur("ayedek3");
        let y: Value = serde_json::from_str(&make(&m, &k).unwrap().metin).unwrap();
        let dene = |f: &dyn Fn(&mut Value)| {
            let mut v = y.clone();
            f(&mut v);
            restore(&m, &k, &v.to_string(), true).unwrap_err()
        };
        for r in ["..\\x.md", "C:\\x.md", "a/../../x.md", "kur.exe", "app\\x.md", ".claude\\..\\..\\x.md"] {
            assert!(dene(&|v| v["musteriler"]["A"] = json!({"dosyalar":{r:"x"},"ajanlar":null})).contains("beklenmeyen"), "{r}");
        }
        for r in ["AGENTS.md", ".ai-rules\\..\\..\\x.md", "_kokpit\\ayarlar.json"] {
            assert!(dene(&|v| v["ortak"][r] = json!("x")).contains("beklenmeyen"), "{r}");
        }
        for id in ["_kokpit", ".git", "..", "a\\b"] {
            assert!(dene(&|v| v["musteriler"][id] = json!({"dosyalar":{},"ajanlar":null})).contains("geçersiz"), "{id}");
        }
        assert!(dene(&|v| v["surum"] = json!(9)).contains("güncelleyin"));
        assert!(restore(&m, &k, "{}", true).is_err() && !m.join("A").exists());
    }
}
