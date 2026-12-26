//! Windows bildirimleri. Yalnızca Kokpit açıkken gönderilir.

use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

const APP_ID: &str = "com.teampro.sapkokpit";

/// Kurulum paketi olmayan uygulamanın adı bildirimde görünsün diye Windows'a tanıtılır (yalnızca bu kullanıcı).
fn register() {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name, value) = (wide(&format!("Software\\Classes\\AppUserModelId\\{APP_ID}")), wide("DisplayName"), wide("SAP Kokpit"));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) };
}

fn escape(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).map(|c| match c {
        '&' => "&amp;".into(),
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '"' => "&quot;".into(),
        c => c.to_string(),
    }).collect()
}

pub fn show(title: &str, text: &str) -> Result<(), String> {
    register();
    let send = || -> windows::core::Result<()> {
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
            escape(title), escape(text)
        )))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&ToastNotification::CreateToastNotification(&xml)?)
    };
    send().map_err(|e| format!("Bildirim gösterilemedi: {e}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn metin_xml_bozmaz() {
        assert_eq!(super::escape("A & <b> \"x\"\n"), "A &amp; &lt;b&gt; &quot;x&quot;");
    }
}
