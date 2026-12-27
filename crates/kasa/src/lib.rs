//! Windows Credential Manager (Windows kasası) üzerinden SAP kullanıcı/şifre saklama.
//!
//! Kayıt adı biçimi: `SAP-Kokpit:<Müşteri>:<MCP sunucusu>` (ör. `SAP-Kokpit:Ornek:SAP-Dev`).
//! Şifreler Windows oturumuna bağlı olarak şifreli saklanır, dosyaya yazılmaz.

use std::ptr;
use windows_sys::Win32::Security::Credentials::{
    CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

/// Kokpit'in kendi kayıtlarının ön eki.
pub const PREFIX: &str = "SAP-Kokpit:";

/// Kokpit'in kullandığı kayıt adı.
pub fn target(customer: &str, server: &str) -> String {
    format!("{PREFIX}{customer}:{server}")
}

/// Adı canlı sistem olduğunu söylüyor mu ("SAP-Prod", "Ornek CANLI", "Firma PRD")? Bu sistemlere onaysız bağlanılmaz.
pub fn is_live(name: &str) -> bool {
    let n = name.replace(['İ', 'I'], "i").to_lowercase();
    ["canl", "prod", "prd"].iter().any(|w| n.contains(w)) || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "live")
}

/// `SAP-Kokpit:<Müşteri>:<Sunucu>` kaydı canlı bir sistemin mi?
pub fn is_live_system(customer: &str, server: &str) -> bool {
    is_live(server) || customer.to_lowercase().contains("canl")
}

/// Seçilen dil ("tr" | "en"); seçilmemişse Windows'un görüntü dili: Türkçeyse Türkçe, değilse İngilizce.
pub fn language(chosen: Option<&str>) -> &'static str {
    match chosen {
        Some("tr") => "tr",
        Some("en") => "en",
        // SAFETY: parametresiz, yan etkisiz bir Windows çağrısı.
        _ => default_language(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }),
    }
}

/// Dil kodunun alt 10 biti ana dildir; 0x1F Türkçe.
fn default_language(langid: u16) -> &'static str {
    if langid & 0x3FF == 0x1F { "tr" } else { "en" }
}

const SETTINGS_KEY: &str = r"Software\SAP Kokpit";
const PROJECT: &str = "ProjeKlasoru";

/// Kurulumda veya Ayarlar'da seçilen proje klasörü. Program dosyalarından bağımsız tek kayıt budur;
/// geri kalan her şey o klasörün içindedir. Deneme için `SAP_KOKPIT_MCP` ortam değişkeni önceliklidir.
pub fn project_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SAP_KOKPIT_MCP").map(Into::into).or_else(|| read_setting(PROJECT).map(Into::into))
}

pub fn set_project_dir(dir: &std::path::Path) -> Result<(), String> {
    write_setting(PROJECT, &dir.to_string_lossy())
}

fn read_setting(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let (key, name) = (wide(SETTINGS_KEY), wide(name));
    let mut buf = vec![0u16; 32_768];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: tampon ve boyutu birlikte verilir; adlar sıfırla biter.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    let text = String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]);
    (r == 0 && !text.is_empty()).then_some(text)
}

/// Yeni açılan programların alacağı PATH: önce bilgisayarın, sonra kullanıcının. Bu süreç eskisini taşıyor olabilir.
pub fn path_setting() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let name = wide("Path");
    [(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"), (HKEY_CURRENT_USER, "Environment")].into_iter().filter_map(|(root, key)| {
        let key = wide(key);
        let mut buf = vec![0u16; 32_768];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: tampon ve boyutu birlikte verilir; adlar sıfırla biter. %DEĞİŞKEN%'leri Windows açar.
        let r = unsafe { RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
        // Değişkenler açılınca bildirilen boy metinden uzun olabilir; ilk sıfırda kesilir.
        (r == 0).then(|| String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default()))
    }).collect()
}

fn write_setting(name: &str, value: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let (key, name, value) = (wide(SETTINGS_KEY), wide(name), wide(value));
    // SAFETY: değer sıfırla biten metindir, boyutu bayt olarak verilir.
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) };
    if r == 0 { Ok(()) } else { Err(format!("Seçilen klasör kaydedilemedi ({r}).")) }
}

pub struct Credential {
    pub user: String,
    pub password: String,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn from_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// Kaydı okur; yoksa `None`.
pub fn read(target: &str) -> Option<Credential> {
    let name = wide(target);
    let mut p: *mut CREDENTIALW = ptr::null_mut();
    unsafe {
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
            return None;
        }
        let c = &*p;
        let user = from_wide(c.UserName);
        let bytes: &[u8] = if c.CredentialBlob.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
        };
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let password = String::from_utf16_lossy(&units);
        CredFree(p as *const _);
        Some(Credential { user, password })
    }
}

/// Kaydı oluşturur veya günceller.
pub fn write(target: &str, user: &str, password: &str) -> Result<(), String> {
    let name = wide(target);
    let user_w = wide(user);
    let comment = wide("SAP Kokpit");
    let mut blob: Vec<u8> = password.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut c: CREDENTIALW = unsafe { std::mem::zeroed() };
    c.Type = CRED_TYPE_GENERIC;
    c.TargetName = name.as_ptr() as *mut u16;
    c.UserName = user_w.as_ptr() as *mut u16;
    c.Comment = comment.as_ptr() as *mut u16;
    c.Persist = CRED_PERSIST_LOCAL_MACHINE;
    c.CredentialBlobSize = blob.len() as u32;
    c.CredentialBlob = blob.as_mut_ptr();
    let ok = unsafe { CredWriteW(&c, 0) } != 0;
    // Şifrenin bellekteki kopyasını temizle.
    blob.iter_mut().for_each(|b| *b = 0);
    if ok {
        Ok(())
    } else {
        Err(format!("Windows kasasına yazılamadı ({})", std::io::Error::last_os_error()))
    }
}

/// Kaydı siler. Yalnızca kokpitin kendi kayıtları silinebilir.
pub fn delete(target: &str) -> Result<(), String> {
    if !target.starts_with(PREFIX) {
        return Err(format!("Bu kayıt SAP Kokpit'e ait değil: {target}"));
    }
    let name = wide(target);
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
        Ok(())
    } else {
        Err(format!("Windows kasasından silinemedi ({})", std::io::Error::last_os_error()))
    }
}

/// Kaydı yeni ada taşır. Yenisi yazılamazsa eskisi yerinde kalır.
pub fn rename(old: &str, new: &str) -> Result<(), String> {
    let c = read(old).ok_or("Kayıt Windows kasasında bulunamadı.")?;
    // Kasa büyük/küçük harf ayırmaz: yalnızca harf büyüklüğü değişiyorsa önce eskisi silinmeli.
    if old.eq_ignore_ascii_case(new) {
        delete(old)?;
        return write(new, &c.user, &c.password).or_else(|e| write(old, &c.user, &c.password).and(Err(e)));
    }
    write(new, &c.user, &c.password)?;
    delete(old)
}

/// Filtreye uyan kayıtların adı ve kullanıcısı (şifre okunmaz). Ör. filtre: `SAP-Kokpit:*`.
pub fn list(filter: &str) -> Vec<(String, String)> {
    let f = wide(filter);
    let mut count: u32 = 0;
    let mut arr: *mut *mut CREDENTIALW = ptr::null_mut();
    let mut out = Vec::new();
    unsafe {
        if CredEnumerateW(f.as_ptr(), 0, &mut count, &mut arr) == 0 {
            return out;
        }
        for i in 0..count as usize {
            let c = &**arr.add(i);
            out.push((from_wide(c.TargetName), from_wide(c.UserName)));
        }
        CredFree(arr as *const _);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dil() {
        assert_eq!((language(Some("tr")), language(Some("en"))), ("tr", "en"));
        assert_eq!([0x041F, 0x0409, 0x0407].map(default_language), ["tr", "en", "en"]);
        assert_eq!(language(Some("de")), language(None));
    }

    #[test]
    fn canli_sistem_addan_taninir() {
        for ad in ["SAP-Prod", "SAP-PROD-300", "Ornek CANLI Fiori", "Firma Canlı", "canli", "Firma - S4HANA - PRD", "SAP Live"] {
            assert!(super::is_live(ad), "{ad}");
        }
        for ad in ["SAP-Dev", "SAP-Test-200", "Delivery DEV", "Kalite"] {
            assert!(!super::is_live(ad), "{ad}");
        }
        assert!(super::is_live_system("Ornek-CANLI", "SAP-Dev") && !super::is_live_system("Prodea", "SAP-Dev"));
    }

    #[test]
    fn yaz_oku_sil() {
        let t = target(&format!("_Test{}", std::process::id()), "X");
        write(&t, "kullanıcı", "şifre").unwrap();
        let c = read(&t).unwrap();
        assert_eq!((c.user.as_str(), c.password.as_str()), ("kullanıcı", "şifre"));
        delete(&t).unwrap();
        assert!(read(&t).is_none());
        assert!(delete(&t).is_err());
    }

    #[test]
    fn kayit_tasinir() {
        let (a, b) = (target(&format!("_Tasi{}", std::process::id()), "X-Dev"), target(&format!("_Tasi{}", std::process::id()), "Y"));
        write(&a, "k", "ş1").unwrap();
        rename(&a, &b).unwrap();
        assert!(read(&a).is_none());
        let kucuk = b.replace(":Y", ":y");
        rename(&b, &kucuk).unwrap();
        assert!(list(&format!("{PREFIX}_Tasi{}:*", std::process::id())).iter().any(|(t, _)| *t == kucuk));
        assert_eq!(read(&kucuk).unwrap().password, "ş1");
        delete(&kucuk).unwrap();
        assert!(rename(&a, &b).is_err());
    }

    #[test]
    fn baska_uygulamanin_kaydi_silinmez() {
        assert!(delete("SAP-Kokpit-Eski:X").unwrap_err().contains("ait değil"));
    }
}
