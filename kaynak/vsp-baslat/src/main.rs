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

/// .env metnindeki SAP_READ_ONLY değeri. Anahtar yoksa ya da değer tanınmıyorsa `None`.
fn env_read_only(text: &str) -> Option<bool> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "SAP_READ_ONLY").then_some(value)
    })?;
    let value = value.split(" #").next().unwrap_or("").trim().trim_matches(['"', '\'']);
    match value.to_ascii_lowercase().as_str() {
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
    cmd.args(args).env("SAP_USER", &cred.user).env("SAP_PASSWORD", &cred.password);
    // start-claude.ps1 .env'i terminalin ortamına yükler; Kokpit'te sonradan değiştirilen salt okunur
    // ayarı o terminalde eski kalmasın diye güncel değer her başlatmada dosyadan alınır.
    if let Some(ro) = std::fs::read_to_string(".env").ok().and_then(|t| env_read_only(&t)) {
        cmd.env("SAP_READ_ONLY", if ro { "true" } else { "false" });
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => fail(&format!("vsp başlatılamadı ({vsp}): {e}")),
    };
    drop(cred);
    kill_with_parent(&child);

    match child.wait() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => fail(&format!("vsp beklenirken hata: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::env_read_only;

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
