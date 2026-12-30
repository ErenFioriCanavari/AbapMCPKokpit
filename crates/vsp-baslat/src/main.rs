//! vsp.exe'yi Windows kasasındaki SAP kullanıcı/şifresiyle başlatır.
//!
//! `.mcp.json` içinde:
//!   "command": "C:\\Program Files\\SAP Kokpit\\vsp-baslat.exe",
//!   "args": ["SAP-Kokpit:<Müşteri>:<Sunucu>", "<vsp.exe yolu>", ...vsp argümanları]
//!
//! ADT'si olmayan sistemde vsp yolunun yerinde `--sap-rfc` durur. O sunucu bu exe'nin içindedir ve yalnızca okur:
//!   "args": ["SAP-Kokpit:<Müşteri>:<Sunucu>", "--sap-rfc", "--url", "...", "--client", "...", "--read-only"]
//!
//! Şifre yalnızca vsp sürecinin ortam değişkenine (SAP_PASSWORD) verilir, diske yazılmaz.
//! vsp'nin --credential-cmd seçeneği yalnızca SAML girişinde çalıştığı için bu başlatıcı var.
//! Canlı sistemde bağlanmadan önce bilgisayar başındaki kişiye bir pencereyle sorulur; onay saklanmaz.
//! MCP istemcisi bu süreci kapattığında vsp de kapanır (Windows job object).

use std::os::windows::io::AsRawHandle;
use std::process::{exit, Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

fn fail(msg: &str) -> ! {
    eprintln!("[SAP Kokpit] {msg}");
    exit(1);
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxTimeoutW(owner: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32, lang: u16, ms: u32) -> i32;
}

/// MCP istemcileri sunucunun açılmasını yaklaşık 30 saniye bekler; pencere ondan önce kapanır.
const ASK_MS: u32 = 25_000;

/// Kokpit'in ayarları: seçilen proje klasöründeki `_kokpit\ayarlar.json`.
/// 1.7 ve öncesinin kurulumunda bu exe `_kokpit\bin` içindedir; orada ayar bir üst klasördedir.
fn settings_file() -> Option<std::path::PathBuf> {
    let bin = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let old = bin.filter(|b| b.ends_with(r"_kokpit\bin")).and_then(|b| Some(b.parent()?.join("ayarlar.json")));
    old.or_else(|| Some(kasa::project_dir()?.join("_kokpit").join("ayarlar.json")))
}

/// Kokpit'te seçilen dil.
fn language() -> &'static str {
    let chosen = settings_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok());
    kasa::language(chosen.as_ref().and_then(|v| v["language"].as_str()))
}

/// Onay penceresinin metni ve başlığı.
fn ask_text(lang: &str, customer: &str, server: &str) -> (String, &'static str) {
    let sec = ASK_MS / 1000;
    if lang == "en" {
        (format!("{customer} · {server}\n\nThis is a LIVE SAP system. Claude wants to connect.\n\nDo you allow the connection for this session?\n\nIf there is no answer within {sec} seconds, no connection is made."), "SAP Kokpit: live system approval")
    } else {
        (format!("{customer} · {server}\n\nBu CANLI bir SAP sistemi. Claude bağlanmak istiyor.\n\nBu oturum için bağlantıya izin veriyor musunuz?\n\n{sec} saniye içinde yanıt verilmezse bağlanılmaz."), "SAP Kokpit: canlı sistem onayı")
    }
}

/// Canlı sisteme bağlanma onayı. Yalnızca "Evet" onaydır; yanıt gelmezse veya pencere açılamazsa bağlanılmaz.
fn ask_live(customer: &str, server: &str) -> bool {
    const YES_NO: u32 = 0x4;
    const WARNING: u32 = 0x30;
    const DEFAULT_NO: u32 = 0x100;
    const FOREGROUND_TOPMOST: u32 = 0x1_0000 | 0x4_0000;
    const ID_YES: i32 = 6;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, caption) = ask_text(language(), customer, server);
    let (text, caption) = (wide(&text), wide(caption));
    unsafe {
        MessageBoxTimeoutW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), YES_NO | WARNING | DEFAULT_NO | FOREGROUND_TOPMOST, 0, ASK_MS) == ID_YES
    }
}

const REFUSED: &str = "canlı sisteme bağlantı onaylanmadı. Kullanıcı istemeden yeniden denemeyin.";

/// .env metnindeki değer (tırnaksız, sondaki açıklama atılmış). Anahtar yoksa ya da boşsa `None`.
fn env_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then_some(value)
    })?;
    let value = value.split(" #").next().unwrap_or("").trim().trim_matches(['"', '\'']);
    (!value.is_empty()).then_some(value)
}

/// SAP_READ_ONLY değeri. Anahtar yoksa ya da değer tanınmıyorsa `None`.
fn env_read_only(text: &str) -> Option<bool> {
    match env_value(text, "SAP_READ_ONLY")?.to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// Kokpit'te verilen süreli yazma izninin bitişi (Unix saniye). Okunamayan değer dolmuş sayılır.
fn write_until(text: &str) -> Option<u64> {
    env_value(text, "KOKPIT_YAZMA_BITIS").map(|v| v.parse().unwrap_or(0))
}

/// Süreli yazma izni şu anda geçerli mi? İzin süreli değilse `None`.
fn timed_write_open(text: &str, now: u64) -> Option<bool> {
    write_until(text).map(|t| now < t && env_read_only(text) != Some(true))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(u64::MAX, |d| d.as_secs())
}

/// Bu süreç kapanınca (normal ya da zorla) alt süreçlerin de kapanmasını sağlar.
fn kill_with_parent(child: &std::process::Child) {
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        AssignProcessToJobObject(job, child.as_raw_handle() as _);
        // job tanıtıcısı bilerek kapatılmaz: süreç bitince Windows kapatır, vsp de onunla biter.
    }
}

/// config.json'daki her sistemin şifresi: `"password": "env:AD"` için (AD, şifre).
/// Kasada kaydı olmayan ya da kullanıcısı uyuşmayan sistem atlanır; sunucu onu kapalı gösterir, diğerleri çalışır.
/// Kullanıcı uyuşmazlığında şifre verilmez: yanlış kullanıcıyla deneme SAP hesabını kilitleyebilir.
fn adt_secrets(
    config: &serde_json::Value,
    customer: &str,
    read: impl Fn(&str) -> Option<kasa::Credential>,
    approve: impl Fn(&str) -> bool,
) -> (Vec<(String, Option<String>)>, Vec<String>) {
    let (mut env, mut notes) = (vec![], vec![]);
    for (name, s) in config["systems"].as_object().into_iter().flatten() {
        let var = s["password"].as_str().and_then(|p| p.strip_prefix("env:")).unwrap_or("");
        // Yalnızca SAP_ ile başlayan ad: config.json PATH gibi bir değişkeni değiştiremesin.
        if !var.starts_with("SAP_") || !var.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            notes.push(format!("{name}: password \"env:SAP_...\" biçiminde olmalı."));
            continue;
        }
        let target = kasa::target(customer, name);
        let secret = match read(&target) {
            None => Err(format!("{name}: Windows kasasında kayıt yok ({target}). SAP Kokpit'te \"Şifre gir\" ile girin.")),
            Some(c) if c.password.is_empty() => Err(format!("{name}: kasadaki şifre boş ({target}).")),
            Some(c) if !c.user.eq_ignore_ascii_case(s["user"].as_str().unwrap_or("")) => {
                Err(format!("{name}: kasadaki kullanıcı config.json'dakiyle aynı değil. SAP Kokpit'te şifreyi yeniden girin."))
            }
            Some(_) if kasa::is_live_system(customer, name) && !approve(name) => Err(format!("{name}: {REFUSED}")),
            Some(c) => Ok(c.password),
        };
        match secret {
            Ok(p) => env.push((var.to_string(), Some(p))),
            Err(e) => {
                notes.push(e);
                env.push((var.to_string(), None)); // terminalde kalmış eski bir değer kullanılmasın
            }
        }
    }
    (env, notes)
}

/// sap-adt sunucusu: `--sap-adt <Müşteri> <sap-adt-mcp.mjs> <config.json> [ayarlar.json]`
fn adt_command(mut args: impl Iterator<Item = String>) -> Command {
    let (Some(customer), Some(server), Some(config)) = (args.next(), args.next(), args.next()) else {
        fail("Kullanım: vsp-baslat.exe --sap-adt <Müşteri> <sap-adt-mcp.mjs> <config.json> [ayarlar.json]");
    };
    let settings = args.next();
    let text = std::fs::read_to_string(&config).unwrap_or_else(|e| fail(&format!("{config} okunamadı: {e}")));
    let json = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .unwrap_or_else(|e| fail(&format!("{config} geçerli JSON değil: {e}")));
    let (env, notes) = adt_secrets(&json, &customer, kasa::read, |s| ask_live(&customer, s));
    for n in notes {
        eprintln!("sap-adt: {n}");
    }
    let mut cmd = Command::new("node");
    cmd.arg(server).env("SAP_ADT_MCP_CONFIG", &config).env("SAP_ADT_MCP_CUSTOMER", &customer);
    // Kural ayarlarının yeri dördüncü argümanla gelir; eski kayıtlarda yoktur, seçilen klasörden bulunur.
    if let Some(path) = settings.map(Into::into).or_else(settings_file) {
        cmd.env("SAP_ADT_MCP_SETTINGS", path);
    }
    for (k, v) in env {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    cmd
}

fn start(mut cmd: Command, name: &str) -> Child {
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => fail(&format!("{name} başlatılamadı: {e}")),
    };
    drop(cmd);
    kill_with_parent(&child);
    child
}

fn finish(mut child: Child, name: &str) -> ! {
    match child.wait() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => fail(&format!("{name} beklenirken hata: {e}")),
    }
}

/// `--sap-rfc` kaydının bağlantısı. `--read-only` ve `--expect` Kokpit içindir: bu sunucu zaten yazamaz.
fn rfc_conn(args: &[String], cred: kasa::Credential) -> Result<rfc::Conn, String> {
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).filter(|v| !v.starts_with("--")).cloned();
    let need = |name: &str| value(name).ok_or(format!(".mcp.json kaydında {name} değeri yok."));
    Ok(rfc::Conn {
        url: need("--url")?,
        client: need("--client")?,
        language: value("--language").unwrap_or_default(),
        insecure: args.iter().any(|a| a == "--insecure"),
        user: cred.user,
        password: cred.password,
    })
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if_eq("--sap-adt").is_some() {
        let name = "Node.js (22.19 veya üstü gerekli)";
        finish(start(adt_command(args), name), name);
    }
    let (Some(target), Some(vsp)) = (args.next(), args.next()) else {
        fail("Kullanım: vsp-baslat.exe SAP-Kokpit:<Müşteri>:<Sunucu> <vsp.exe> [vsp argümanları]");
    };
    if !target.starts_with(kasa::PREFIX) {
        fail(&format!("Kayıt adı {}<Müşteri>:<Sunucu> biçiminde olmalı: {target}", kasa::PREFIX));
    }
    let Some(cred) = kasa::read(&target) else {
        fail(&format!(
            "Windows kasasında kayıt yok: {target}. SAP Kokpit'te ilgili sistemin \"Şifre gir\" butonuyla girin."
        ));
    };
    if cred.user.is_empty() || cred.password.is_empty() {
        fail(&format!("Kasadaki kayıtta kullanıcı veya şifre boş: {target}"));
    }
    let (customer, server) = target[kasa::PREFIX.len()..].split_once(':').unwrap_or(("", &target));
    if kasa::is_live_system(customer, server) && !ask_live(customer, server) {
        fail(&format!("{customer} · {server}: {REFUSED}"));
    }
    if vsp == "--sap-rfc" {
        let args: Vec<String> = args.collect();
        match rfc_conn(&args, cred).and_then(|c| rfc::Client::new(c).map_err(|e| e.to_string())) {
            Ok(c) => rfc::mcp::serve(&c),
            Err(e) => fail(&format!("{customer} · {server}: {e}")),
        }
        return;
    }

    // Ortam değişkenleri .env dosyasından önceliklidir; komut satırındaki --user ise her ikisinden de.
    let mut cmd = Command::new(&vsp);
    let args: Vec<String> = args.collect();
    let flag_read_only = args.iter().any(|a| a == "--read-only");
    cmd.args(args).env("SAP_USER", &cred.user).env("SAP_PASSWORD", &cred.password);
    // start-claude.ps1 .env'i terminalin ortamına yükler; Kokpit'te sonradan değiştirilen ayarlar
    // o terminalde eski kalmasın diye güncel değerler her başlatmada dosyadan alınır.
    let env = std::fs::read_to_string(".env").unwrap_or_default();
    let timed = timed_write_open(&env, now());
    if timed == Some(false) {
        cmd.env("SAP_READ_ONLY", "true");
    } else if let Some(ro) = env_read_only(&env) {
        cmd.env("SAP_READ_ONLY", if ro { "true" } else { "false" });
    }
    for key in ["SAP_URL", "SAP_CLIENT"] {
        if let Some(v) = env_value(&env, key) {
            cmd.env(key, v);
        }
    }
    drop(cred);
    let name = format!("vsp ({vsp})");
    let mut child = start(cmd, &name);

    // Süreli yazma izni: vsp ayarı yalnızca açılışta okur, bu yüzden süre dolunca bağlantı kapatılır.
    // Yeniden bağlanınca salt okunur açılır. Kokpit'te uzatılan veya erken kapatılan izin de dikkate alınır.
    if timed == Some(true) && !flag_read_only {
        let mut checked = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => exit(status.code().unwrap_or(1)),
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(e) => fail(&format!("vsp beklenirken hata: {e}")),
            }
            if checked.elapsed() < Duration::from_secs(5) {
                continue;
            }
            checked = Instant::now();
            // Dosya o anda yazılıyor olabilir: okunamazsa son bilinen süre geçerlidir.
            let text = std::fs::read_to_string(".env").unwrap_or_else(|_| env.clone());
            match timed_write_open(&text, now()) {
                Some(true) => {}
                None if env_read_only(&text) != Some(true) => break, // izin süresize çevrilmiş
                _ => {
                    let _ = child.kill();
                    fail("Yazma izninin süresi doldu; bağlantı kapatıldı. Yeniden bağlanınca (/mcp) salt okunur açılır.");
                }
            }
        }
    }

    finish(child, &name)
}

#[cfg(test)]
mod tests {
    use super::{adt_secrets, env_read_only, env_value, rfc_conn, timed_write_open};

    #[test]
    fn rfc_baglantisi_argumanlardan_kurulur() {
        let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let cred = || kasa::Credential { user: "KUL".into(), password: "p".into() };
        let c = rfc_conn(&a("--url http://a:8000 --client 100 --insecure --read-only --expect ABC.100 --language TR"), cred()).unwrap();
        assert_eq!((c.url.as_str(), c.client.as_str(), c.language.as_str(), c.insecure), ("http://a:8000", "100", "TR", true));
        assert_eq!((c.user.as_str(), c.password.as_str()), ("KUL", "p"));
        assert!(!rfc_conn(&a("--url http://a:8000 --client 100"), cred()).unwrap().insecure);
        assert!(rfc_conn(&a("--client 100"), cred()).is_err_and(|e| e.contains("--url")));
        assert!(rfc_conn(&a("--url --client 100"), cred()).is_err());
    }

    #[test]
    fn sureli_yazma_izni() {
        let t = |s: &str| timed_write_open(s, 1000);
        assert_eq!(t("SAP_READ_ONLY=false\nKOKPIT_YAZMA_BITIS=1001"), Some(true));
        assert_eq!(t("SAP_READ_ONLY=false\nKOKPIT_YAZMA_BITIS=1000"), Some(false));
        assert_eq!(t("SAP_READ_ONLY=true\nKOKPIT_YAZMA_BITIS=1001"), Some(false));
        assert_eq!(t("SAP_READ_ONLY=false\nKOKPIT_YAZMA_BITIS=x"), Some(false));
        assert_eq!(t("SAP_READ_ONLY=false\nKOKPIT_YAZMA_BITIS="), None);
        assert_eq!(t("SAP_READ_ONLY=false"), None);
    }

    #[test]
    fn adres_ve_client_okunur() {
        let t = "\u{feff}SAP_URL=https://a:44300\r\nSAP_CLIENT = \"200\" # not\r\nSAP_BOS=\r\n";
        assert_eq!(env_value(t, "SAP_URL"), Some("https://a:44300"));
        assert_eq!(env_value(t, "SAP_CLIENT"), Some("200"));
        assert_eq!(env_value(t, "SAP_BOS"), None);
        assert_eq!(env_value(t, "YOK"), None);
    }

    #[test]
    fn salt_okunur_degeri_okunur() {
        assert_eq!(env_read_only("SAP_URL=https://x\r\nSAP_READ_ONLY=true\r\n"), Some(true));
        assert_eq!(env_read_only("\u{feff}SAP_READ_ONLY = \"False\""), Some(false));
        assert_eq!(env_read_only("SAP_READ_ONLY=1 # açıklama"), Some(true));
    }

    #[test]
    fn yoksa_veya_taninmiyorsa_dokunulmaz() {
        assert_eq!(env_read_only("SAP_URL=https://x"), None);
        assert_eq!(env_read_only("#SAP_READ_ONLY=false"), None);
        assert_eq!(env_read_only("SAP_READ_ONLY="), None);
        assert_eq!(env_read_only("SAP_READ_ONLY=belki"), None);
    }

    #[test]
    fn adt_sifreleri_yalniz_dogru_kullaniciya_verilir() {
        let sys = |user: &str, var: &str| serde_json::json!({ "user": user, "password": var });
        let config = serde_json::json!({ "systems": {
            "SAP-Dev": sys("ALI", "env:SAP_DEV_PASSWORD"), "SAP-Test": sys("VELI", "env:SAP_TEST_PASSWORD"),
            "Yok": sys("ALI", "env:SAP_YOK_PASSWORD"), "Yol": sys("ALI", "env:PATH"), "Acik": sys("ALI", "gizli")
        }});
        let (env, notes) = adt_secrets(&config, "A", |t| {
            (t != "SAP-Kokpit:A:Yok").then(|| kasa::Credential { user: "ali".into(), password: "p".into() })
        }, |_| panic!("canlı olmayan sistem için sorulmaz"));
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_deref());
        assert_eq!(get("SAP_DEV_PASSWORD"), Some(Some("p")));
        assert_eq!(get("SAP_TEST_PASSWORD"), Some(None));
        assert_eq!(get("SAP_YOK_PASSWORD"), Some(None));
        assert_eq!((get("PATH"), env.len(), notes.len()), (None, 3, 4));
        assert!(notes.iter().all(|n| !n.contains("gizli")));
    }

    #[test]
    fn canli_sisteme_onaysiz_sifre_verilmez() {
        let config = serde_json::json!({ "systems": {
            "SAP-Dev": { "user": "A", "password": "env:SAP_D" }, "Asıl CANLI": { "user": "A", "password": "env:SAP_C" }
        }});
        let cred = |_: &str| Some(kasa::Credential { user: "A".into(), password: "p".into() });
        for onay in [false, true] {
            let (env, notes) = adt_secrets(&config, "A", cred, |s| { assert_eq!(s, "Asıl CANLI"); onay });
            let get = |k: &str| env.iter().find(|(n, _)| n == k).unwrap().1.is_some();
            assert!(get("SAP_D") && get("SAP_C") == onay && notes.len() == usize::from(!onay));
        }
    }
}
