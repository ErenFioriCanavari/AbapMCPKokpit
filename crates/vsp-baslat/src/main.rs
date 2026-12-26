//! vsp.exe'yi Windows kasasındaki SAP kullanıcı/şifresiyle başlatır.
//!
//! `.mcp.json` içinde:
//!   "command": "<MCP>\\_kokpit\\bin\\vsp-baslat.exe",
//!   "args": ["SAP-Kokpit:<Müşteri>:<Sunucu>", "<vsp.exe yolu>", ...vsp argümanları]
//!
//! Şifre yalnızca vsp sürecinin ortam değişkenine (SAP_PASSWORD) verilir, diske yazılmaz.
//! vsp'nin --credential-cmd seçeneği yalnızca SAML girişinde çalıştığı için bu başlatıcı var.
//! MCP istemcisi bu süreci kapattığında vsp de kapanır (Windows job object).

use std::os::windows::io::AsRawHandle;
use std::process::{exit, Command};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

fn fail(msg: &str) -> ! {
    eprintln!("[SAP Kokpit] {msg}");
    exit(1);
}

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
    let (env, notes) = adt_secrets(&json, &customer, kasa::read);
    for n in notes {
        eprintln!("sap-adt: {n}");
    }
    let mut cmd = Command::new("node");
    cmd.arg(server).env("SAP_ADT_MCP_CONFIG", &config).env("SAP_ADT_MCP_CUSTOMER", &customer);
    // Başlatıcı _kokpit\bin içindedir; kural ayarları bir üstte durur.
    // Ajan kiti kendi kopyasını kullanır; Kokpit'in ayarlarını dördüncü argümanla gösterir.
    let own = || Some(std::env::current_exe().ok()?.parent()?.parent()?.join("ayarlar.json"));
    if let Some(path) = settings.map(Into::into).or_else(own) {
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

fn run(mut cmd: Command, name: &str) -> ! {
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => fail(&format!("{name} başlatılamadı: {e}")),
    };
    drop(cmd);
    kill_with_parent(&child);
    match child.wait() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => fail(&format!("{name} beklenirken hata: {e}")),
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if_eq("--sap-adt").is_some() {
        run(adt_command(args), "Node.js (22.19 veya üstü gerekli)");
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

    // Ortam değişkenleri .env dosyasından önceliklidir; komut satırındaki --user ise her ikisinden de.
    let mut cmd = Command::new(&vsp);
    cmd.args(args).env("SAP_USER", &cred.user).env("SAP_PASSWORD", &cred.password);
    // start-claude.ps1 .env'i terminalin ortamına yükler; Kokpit'te sonradan değiştirilen ayarlar
    // o terminalde eski kalmasın diye güncel değerler her başlatmada dosyadan alınır.
    let env = std::fs::read_to_string(".env").unwrap_or_default();
    if let Some(ro) = env_read_only(&env) {
        cmd.env("SAP_READ_ONLY", if ro { "true" } else { "false" });
    }
    for key in ["SAP_URL", "SAP_CLIENT"] {
        if let Some(v) = env_value(&env, key) {
            cmd.env(key, v);
        }
    }
    drop(cred);
    run(cmd, &format!("vsp ({vsp})"));
}

#[cfg(test)]
mod tests {
    use super::{adt_secrets, env_read_only, env_value};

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
        });
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_deref());
        assert_eq!(get("SAP_DEV_PASSWORD"), Some(Some("p")));
        assert_eq!(get("SAP_TEST_PASSWORD"), Some(None));
        assert_eq!(get("SAP_YOK_PASSWORD"), Some(None));
        assert_eq!((get("PATH"), env.len(), notes.len()), (None, 3, 4));
        assert!(notes.iter().all(|n| !n.contains("gizli")));
    }
}
