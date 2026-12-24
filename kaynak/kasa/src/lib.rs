//! Windows Credential Manager (Windows kasası) üzerinden SAP kullanıcı/şifre saklama.
//!
//! Kayıt adı biçimi: `SAP-Kokpit:<Müşteri>:<MCP sunucusu>` (ör. `SAP-Kokpit:Alpet:SAP-Dev`).
//! Şifreler Windows oturumuna bağlı olarak şifreli saklanır, dosyaya yazılmaz.

use std::ptr;
use windows_sys::Win32::Security::Credentials::{
    CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};

/// Kokpit'in kendi kayıtlarının ön eki.
pub const PREFIX: &str = "SAP-Kokpit:";

/// Kokpit'in kullandığı kayıt adı.
pub fn target(customer: &str, server: &str) -> String {
    format!("{PREFIX}{customer}:{server}")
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
