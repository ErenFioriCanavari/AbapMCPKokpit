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
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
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

fn main() {
    let mut args = std::env::args().skip(1);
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
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => fail(&format!("vsp başlatılamadı ({vsp}): {e}")),
    };
    drop(cred);
    kill_with_parent(&child);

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

    match child.wait() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => fail(&format!("vsp beklenirken hata: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{env_read_only, env_value, timed_write_open};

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
}
