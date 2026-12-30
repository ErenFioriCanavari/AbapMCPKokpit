//! "SAP GUI" düğmesi: sistemi SAP GUI'de açar ve kasadaki şifreyle giriş yapar.
//!
//! Giriş ekranı SAP GUI Scripting ile doldurulur; şifre komut satırına veya dosyaya yazılmaz. Sunucuda scripting
//! kapalıysa SAP kısayoluyla client ve kullanıcısı dolu ekran açılır, şifreyi kullanıcı yazar.
//! Şifre yalnızca adresi veya kullanıcının seçimi tutan kayda ve bir kez gönderilir.

use crate::musteri::System;
use crate::sapgui::{self, GuiSystem};
use crate::{bilgi, dosya, islem};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::net::{IpAddr, ToSocketAddrs};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::{BSTR, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoGetObject, CoInitializeEx, CoUninitialize, IDispatch, COINIT_MULTITHREADED, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO,
};
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SetForegroundWindow};

const DAY: i64 = 86_400_000;
/// Sunucuda scripting'in kapalı olduğu bu kadar hatırlanır; sonra yeniden denenir.
const RETRY: i64 = 7 * DAY;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    /// Kullanıcının seçtiği SAP Logon kaydı.
    kimlik: String,
    /// Sunucunun scripting'i kapalı bulunduğu an (Unix ms).
    script_kapali: i64,
}

#[derive(Serialize, Default, Debug)]
pub struct Outcome {
    /// giris | elle (kullanıcı tamamlar) | kapali (elle; sunucuda scripting kapalı) | red (SAP kabul etmedi) | sec (kayıt seçilmeli) | onay (canlı sistem)
    pub durum: &'static str,
    pub mesaj: String,
    /// `sec` için SAP Logon kayıtları; en olası olan önce.
    pub adaylar: Vec<GuiSystem>,
}

fn outcome(durum: &'static str, mesaj: impl Into<String>) -> Outcome {
    Outcome { durum, mesaj: mesaj.into(), adaylar: vec![] }
}

fn path(dir: &Path) -> PathBuf {
    dir.join(".kokpit").join("sapgui.json")
}

fn load(dir: &Path) -> HashMap<String, Saved> {
    dosya::read_text(&path(dir)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(dir: &Path, key: &str, change: impl FnOnce(&mut Saved)) {
    let mut all = load(dir);
    change(all.entry(key.into()).or_default());
    // Kaydedilemezse yalnızca yeniden sorulur.
    if let Ok(t) = serde_json::to_string_pretty(&all) {
        let _ = fs::create_dir_all(dir.join(".kokpit"));
        let _ = dosya::write_safe(&path(dir), &(t + "\n"));
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn resolve(host: &str) -> Vec<IpAddr> {
    (host, 0).to_socket_addrs().map(|l| l.map(|a| a.ip()).collect()).unwrap_or_default()
}

/// Sistemin SAP Logon kaydı: adresi aynı olan ve SID'si çelişmeyen tek kayıt. Yalnızca SID yetmez:
/// aynı SID başka müşteride de bulunur ve şifre oraya gitmemelidir. Emin olunamazsa sıralı liste döner.
fn find(url: &str, sid: &str, list: &[GuiSystem], resolve: impl Fn(&str) -> Vec<IpAddr>) -> Result<GuiSystem, Vec<GuiSystem>> {
    let host = islem::host_port(url).map(|h| h.0.to_lowercase()).unwrap_or_default();
    let ips = if host.is_empty() { vec![] } else { resolve(&host) };
    let same_sid = |g: &GuiSystem| !sid.is_empty() && g.sid.eq_ignore_ascii_case(sid);
    let same_host = |g: &GuiSystem| {
        !host.is_empty() && (g.host.eq_ignore_ascii_case(&host) || match g.host.parse::<IpAddr>() {
            Ok(ip) => ips.contains(&ip),
            // Bütün adları çözmek uzun sürer; yalnızca SID'si tutanlar çözülür.
            Err(_) => same_sid(g) && resolve(&g.host).iter().any(|ip| ips.contains(ip)),
        })
    };
    let score: Vec<u8> = list.iter().map(|g| {
        let contradicts = !sid.is_empty() && !g.sid.is_empty() && !same_sid(g);
        match (same_host(g) && !g.router, contradicts) { (true, false) => 3, (true, true) => 1, _ => 2 * u8::from(same_sid(g)) }
    }).collect();
    let sure: Vec<&GuiSystem> = list.iter().zip(&score).filter(|x| *x.1 == 3).map(|x| x.0).collect();
    if let [one] = sure[..] {
        return Ok(one.clone());
    }
    let mut all: Vec<(u8, GuiSystem)> = score.into_iter().zip(list.iter().cloned()).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.ad.to_lowercase().cmp(&b.1.ad.to_lowercase())));
    Err(all.into_iter().map(|x| x.1).collect())
}

/// Sistemi SAP GUI'de açar. `approved`: canlı sistem için kullanıcı onay verdi. `choice`: kullanıcının seçtiği kayıt.
/// `retry`: sunucuda scripting'in kapalı olduğu hatırlansa da yeniden bakılır.
pub fn open(dir: &Path, s: &System, approved: bool, choice: Option<&str>, retry: bool) -> Result<Outcome, String> {
    if s.live && !approved {
        return Ok(outcome("onay", ""));
    }
    let list = sapgui::list();
    if list.is_empty() {
        return Err("SAP Logon'da kayıtlı sistem bulunamadı.".into());
    }
    let key = bilgi::key(&s.url, &s.client);
    let saved = load(dir).remove(&key).unwrap_or_default();
    let sid = s.bilgi.as_ref().map(|i| i.sid.clone()).filter(|x| !x.is_empty()).unwrap_or(s.sid.clone());
    let by_id = |id: &str| list.iter().find(|g| !id.is_empty() && g.kimlik == id).cloned();
    let entry = match choice.map(|c| by_id(c).ok_or("Seçilen kayıt SAP Logon'da bulunamadı.")).transpose()?.or_else(|| by_id(&saved.kimlik)) {
        Some(g) => g,
        None => match find(&s.url, &sid, &list, resolve) {
            Ok(g) => g,
            Err(adaylar) => return Ok(Outcome { durum: "sec", mesaj: String::new(), adaylar }),
        },
    };
    if !sid.is_empty() && !entry.sid.is_empty() && !entry.sid.eq_ignore_ascii_case(&sid) {
        return Err(format!("{} kaydı {} sistemi; {} ise {sid}. Açılmadı.", entry.ad, entry.sid, s.name));
    }
    // Kokpit'teki adında Canlı geçmese de SAP Logon'daki kayıt veya client canlı olabilir.
    if !approved && (kasa::is_live(&entry.ad) || s.bilgi.as_ref().is_some_and(|i| i.rol == "P")) {
        return Ok(outcome("onay", format!("SAP Logon kaydı: {}", entry.ad)));
    }
    if choice.is_some() {
        save(dir, &key, |x| x.kimlik = entry.kimlik.clone());
    }
    let port = 3200 + entry.instance.parse::<u16>().unwrap_or(0);
    if !entry.router && !islem::tcp_check(&entry.host, port, Duration::from_secs(4)).ok {
        return Err(format!("{} sunucusuna ulaşılamadı ({}:{port}). VPN açık mı?", entry.ad, entry.host));
    }
    let bin = install_dir().ok_or("Bu bilgisayarda SAP GUI bulunamadı.")?;

    let cred = s.cred_target.as_deref().and_then(kasa::read);
    let user = if s.user.is_empty() { cred.as_ref().map(|c| c.user.clone()).unwrap_or_default() } else { s.user.clone() };
    // Reddedilmiş veya başka kullanıcıya ait şifre gönderilmez: hesap kilitlenebilir.
    let password = cred.filter(|c| !s.giris_red && !c.password.is_empty() && c.user.eq_ignore_ascii_case(&user)).map(|c| c.password);
    let login = Login { entry: &entry, sid: &sid, client: &s.client, user: &user, password: password.as_deref() };
    let mut server_off = !retry && now() - saved.script_kapali <= RETRY;
    if !server_off {
        match std::thread::scope(|t| t.spawn(|| scripted(&bin, &login)).join()).unwrap_or(Err(Stop::NoScript { server: false })) {
            Ok(o) => {
                if o.durum == "red" {
                    bilgi::set_rejected(dir, s, true);
                }
                return Ok(o);
            }
            Err(Stop::Fail(e)) => return Err(e),
            Err(Stop::NoScript { server: true }) => {
                server_off = true;
                save(dir, &key, |x| x.script_kapali = now());
            }
            Err(Stop::NoScript { server: false }) => {}
        }
    }
    let args = shortcut_args(&login)?;
    Command::new(bin.join("sapshcut.exe")).raw_arg(args).spawn().map_err(|e| format!("SAP GUI açılamadı: {e}"))?;
    Ok(if server_off {
        outcome("kapali", "Client ve kullanıcı dolu geldi; şifreyi siz yazın. Bu SAP sunucusunda SAP GUI Scripting kapalı olduğu için Kokpit şifreyi yazamıyor. Basis ekibi RZ11'de sapgui/user_scripting parametresini TRUE yaparsa Yeniden dene'ye basın.")
    } else {
        outcome("elle", "Şifreyi Kokpit yazamadı: bu bilgisayarda SAP GUI Scripting kapalı veya izin verilmedi. Client ve kullanıcı dolu geldi; şifreyi siz yazın.")
    })
}

fn install_dir() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"].iter().filter_map(|v| std::env::var_os(v))
        .map(|p| PathBuf::from(p).join("SAP").join("FrontEnd").join("SAPGUI")).find(|p| p.join("saplogon.exe").is_file())
}

struct Login<'a> {
    entry: &'a GuiSystem,
    sid: &'a str,
    client: &'a str,
    user: &'a str,
    password: Option<&'a str>,
}

/// sapshcut ayarları. Şifre bilerek yoktur.
fn shortcut_args(l: &Login) -> Result<String, String> {
    let safe = |v: &str| v.chars().all(|c| c.is_ascii_alphanumeric() || "_.-/$#@".contains(c));
    if l.entry.ad.contains(['"', '\\']) || l.entry.ad.chars().any(char::is_control) || ![l.client, l.user, &l.entry.sid].iter().all(|v| safe(v)) {
        return Err("Sistem adı veya kullanıcıda SAP kısayoluna verilemeyen bir karakter var.".into());
    }
    let mut a = format!("-sysname=\"{}\"", l.entry.ad);
    for (k, v) in [("system", l.entry.sid.as_str()), ("client", l.client), ("user", l.user)] {
        if !v.is_empty() {
            a += &format!(" -{k}={v}");
        }
    }
    Ok(a)
}

// ---------- SAP GUI Scripting ----------

enum Stop {
    /// Scripting kullanılamıyor; `server`: sunucu ayarı kapalı.
    NoScript { server: bool },
    Fail(String),
}

/// SAP GUI'nin scripting nesnesi.
struct Obj(IDispatch);

type Com<T> = windows::core::Result<T>;

impl Obj {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Com<VARIANT> {
        let wide = HSTRING::from(name);
        let start = Instant::now();
        let busy = |e: &windows::core::Error| [0x8001_0001u32, 0x8001_010A].contains(&(e.code().0 as u32)) && start.elapsed() < Duration::from_secs(30);
        loop {
            let r = self.once(&wide, flags, args);
            match r {
                Err(e) if busy(&e) => std::thread::sleep(Duration::from_millis(200)),
                r => return r,
            }
        }
    }

    fn once(&self, name: &HSTRING, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Com<VARIANT> {
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect(); // COM sırası terstir
        let mut put = DISPID_PROPERTYPUT;
        let mut p = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        if flags == DISPATCH_PROPERTYPUT {
            (p.rgdispidNamedArgs, p.cNamedArgs) = (&mut put, 1);
        }
        let (mut id, mut out, mut info) = (0, VARIANT::default(), EXCEPINFO::default());
        // SAFETY: işaretçiler çağrı boyunca yaşayan yerel değişkenleri gösterir.
        unsafe {
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)?;
            self.0.Invoke(id, &GUID::zeroed(), 0, flags, &p, Some(&mut out), Some(&mut info), None)?;
        }
        Ok(out)
    }

    fn call(&self, name: &str, args: &[VARIANT]) -> Com<VARIANT> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }

    /// Sonucu kullanılmayan metot çağrısı.
    fn run(&self, name: &str, args: &[VARIANT]) -> Com<()> {
        self.invoke(name, DISPATCH_METHOD, args).map(|_| ())
    }

    fn set(&self, name: &str, value: VARIANT) -> Com<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[value]).map(|_| ())
    }

    /// Nesne döndüren çağrı; boş dönerse None.
    fn obj(&self, name: &str, args: &[VARIANT]) -> Option<Obj> {
        self.call(name, args).ok().and_then(|v| IDispatch::try_from(&v).ok()).map(Obj)
    }

    fn text(&self, name: &str) -> String {
        self.call(name, &[]).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string().trim().to_string()).unwrap_or_default()
    }

    fn flag(&self, name: &str) -> bool {
        self.call(name, &[]).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
    }

    fn at(&self, id: &str) -> Option<Obj> {
        self.obj("findById", &[id.into(), false.into()])
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: aynı iş parçacığındaki CoInitializeEx ile eşleşir.
        unsafe { CoUninitialize() }
    }
}

fn wait<T>(limit: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    loop {
        if let Some(x) = f() {
            return Some(x);
        }
        if start.elapsed() > limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Çalışan SAP Logon'un scripting nesnesi; SAP Logon açık değilse None. SAP GUI kullanıcıdan izin isterse yanıtı
/// bekler. İzin verilmezse veya scripting kapalıysa hata döner, yeniden sorulmaz.
fn engine() -> Option<Result<Obj, Stop>> {
    // SAFETY: COM bu iş parçacığında başlatılmıştır; pencere önceliği SAP GUI'ye bırakılır ki izin penceresi önde açılsın.
    let gui: IDispatch = unsafe {
        let _ = AllowSetForegroundWindow(u32::MAX);
        CoGetObject(&HSTRING::from("SAPGUI"), None)
    }.ok()?;
    Some(Obj(gui).obj("GetScriptingEngine", &[]).ok_or(Stop::NoScript { server: false }))
}

fn scripted(bin: &Path, l: &Login) -> Result<Outcome, Stop> {
    // SAFETY: iş parçacığı bu işe özeldir; Apartment kapanışı sağlar.
    let hr: HRESULT = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    hr.ok().map_err(|_| Stop::NoScript { server: false })?;
    let _com = Apartment;
    let app = match engine() {
        Some(a) => a,
        None => {
            Command::new(bin.join("saplogon.exe")).spawn().map_err(|e| Stop::Fail(format!("SAP Logon açılamadı: {e}")))?;
            wait(Duration::from_secs(15), engine).ok_or(Stop::NoScript { server: false })?
        }
    }?;
    // SAFETY: pencere önceliğini SAP GUI'ye bırakır; bellek kullanmaz.
    let _ = unsafe { AllowSetForegroundWindow(u32::MAX) };
    let conn = app.obj("OpenConnection", &[l.entry.ad.as_str().into(), true.into(), false.into()])
        .ok_or_else(|| Stop::Fail(format!("SAP GUI {} bağlantısını açamadı.", l.entry.ad)))?;
    login(&conn, l)
}

fn login(conn: &Obj, l: &Login) -> Result<Outcome, Stop> {
    let off = |conn: &Obj| {
        let _ = conn.run("CloseConnection", &[]);
        Err(Stop::NoScript { server: true })
    };
    if conn.flag("DisabledByServer") {
        return off(conn);
    }
    let Some(ses) = wait(Duration::from_secs(8), || conn.obj("Children", &[0i32.into()])) else {
        if conn.flag("DisabledByServer") {
            return off(conn);
        }
        return Ok(outcome("elle", "SAP GUI açıldı ama giriş ekranına ulaşılamadı; girişi siz tamamlayın."));
    };
    let front = || {
        let handle = ses.at("wnd[0]").and_then(|w| w.call("Handle", &[]).ok()).and_then(|v| i32::try_from(&v).ok());
        if let Some(h) = handle {
            // SAFETY: geçersiz pencere numarası yalnızca hata döndürür.
            let _ = unsafe { SetForegroundWindow(HWND(h as isize as *mut _)) };
        }
    };
    let info = |name: &str| ses.obj("Info", &[]).map(|i| i.text(name)).unwrap_or_default();
    if !info("User").is_empty() {
        front();
        return Ok(outcome("giris", format!("SAP GUI açıldı: {}.", l.entry.ad)));
    }
    let system = info("SystemName");
    if !l.sid.is_empty() && !system.is_empty() && !system.eq_ignore_ascii_case(l.sid) {
        let _ = conn.run("CloseConnection", &[]);
        return Err(Stop::Fail(format!("{} kaydı {system} sistemine bağlandı, beklenen {}. Şifre gönderilmedi, pencere kapatıldı.", l.entry.ad, l.sid)));
    }
    let manual = |m: &str| {
        front();
        Ok(outcome("elle", m))
    };
    let field = |id: &str| ses.at(&format!("wnd[0]/usr/{id}"));
    let (Some(user), Some(pass)) = (field("txtRSYST-BNAME"), field("pwdRSYST-BCODE")) else {
        return manual("SAP GUI açıldı ama giriş ekranı tanınmadı; girişi siz tamamlayın.");
    };
    let set = |o: &Obj, v: &str| v.is_empty() || o.set("Text", v.into()).is_ok();
    let client_ok = l.client.is_empty() || field("txtRSYST-MANDT").is_some_and(|m| set(&m, l.client));
    if !client_ok || !set(&user, l.user) {
        return manual("Giriş ekranı doldurulamadı; girişi siz tamamlayın.");
    }
    let Some(password) = l.password else {
        let _ = pass.run("SetFocus", &[]);
        return manual("Client ve kullanıcı dolu geldi; şifreyi siz yazın. Kokpit'te geçerli bir şifre kayıtlı değil.");
    };
    if !set(&pass, password) || ses.at("wnd[0]").is_none_or(|w| w.run("sendVKey", &[0i32.into()]).is_err()) {
        return manual("Şifre yazılamadı; girişi siz tamamlayın.");
    }
    wait(Duration::from_secs(30), || (!ses.flag("Busy")).then_some(()));
    front();
    // Birden çok oturum, lisans, bilgi penceresi: seçim kullanıcınındır.
    if ses.at("wnd[1]").is_some() {
        return Ok(outcome("elle", "SAP bir pencere gösteriyor; seçimi SAP GUI'de siz yapın."));
    }
    if !info("User").is_empty() {
        return Ok(outcome("giris", format!("SAP GUI açıldı: {}.", l.entry.ad)));
    }
    let bar = ses.at("wnd[0]/sbar");
    let (kind, text) = bar.map(|b| (b.text("MessageType"), b.text("Text"))).unwrap_or_default();
    if kind == "E" || kind == "A" {
        return Ok(outcome("red", format!("SAP girişi kabul etmedi: {text}. Hesap kilitlenmesin diye yeniden denenmedi.")));
    }
    Ok(outcome("elle", "SAP bir adım daha istiyor (ör. şifre değişikliği); SAP GUI'de siz tamamlayın."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(ad: &str, sid: &str, host: &str) -> GuiSystem {
        GuiSystem { kimlik: ad.into(), ad: ad.into(), sid: sid.into(), host: host.into(), instance: "00".into(), grup: String::new(), router: false, musteri: String::new(), rol: "Dev".into() }
    }

    fn dns(h: &str) -> Vec<IpAddr> {
        match h {
            "dev.ornek.com" | "dev" => vec!["10.0.0.1".parse().unwrap()],
            _ => h.parse().into_iter().collect(),
        }
    }

    #[test]
    fn kayit_adresle_eslesir_yalniz_sid_yetmez() {
        let l = [g("Baska DEV", "S4D", "10.9.9.9"), g("Ornek DEV", "S4D", "10.0.0.1"), g("Ornek TEST", "S4Q", "10.0.0.2"), g("Ayni sunucu", "XYZ", "10.0.0.1")];
        let ad = |url: &str, sid: &str, l: &[GuiSystem]| find(url, sid, l, dns).map(|x| x.ad).map_err(|v| v[0].ad.clone());
        assert_eq!(ad("https://dev.ornek.com:443", "S4D", &l), Ok("Ornek DEV".into()));
        assert_eq!(ad("https://10.0.0.2", "", &l), Ok("Ornek TEST".into()));
        assert_eq!(ad("https://dev.ornek.com", "S4D", &[g("Kısa ad", "S4D", "dev")]), Ok("Kısa ad".into()));
        // SID tutsa da adres başkaysa, aynı sunucuda iki kayıt varsa veya SID çelişiyorsa sorulur.
        assert_eq!(ad("https://10.5.5.5", "S4D", &l), Err("Baska DEV".into()));
        assert!(ad("https://10.0.0.1", "", &l).is_err());
        assert!(ad("https://10.0.0.1", "ABC", &l[..3]).is_err());
        let mut r = g("Yonlendirici", "S4D", "10.0.0.1");
        r.router = true;
        assert!(ad("https://10.0.0.1", "S4D", &[r]).is_err());
    }

    #[test]
    fn kisayolda_sifre_olmaz_ve_ad_disari_tasmaz() {
        let e = g("Ornek DEV", "S4D", "h");
        let l = |ad: &GuiSystem, user: &str| shortcut_args(&Login { entry: ad, sid: "S4D", client: "200", user, password: Some("GIZLI") });
        assert_eq!(l(&e, "ALI").unwrap(), "-sysname=\"Ornek DEV\" -system=S4D -client=200 -user=ALI");
        assert!(l(&e, "ALI -pw=x").is_err() && l(&g("a\" -pw=\"b", "S4D", "h"), "ALI").is_err());
    }

    #[test]
    fn secim_ve_kapali_scripting_hatirlanir() {
        let d = crate::dosya::tests::Gecici::new("sapgui");
        save(&d.0, "a", |x| x.kimlik = "u1".into());
        save(&d.0, "a", |x| x.script_kapali = 5);
        let s = load(&d.0).remove("a").unwrap();
        assert_eq!((s.kimlik.as_str(), s.script_kapali), ("u1", 5));
    }

    /// Giriş adımlarını sahte bir SAP GUI nesnesiyle (Windows betik bileşeni) dener:
    /// cargo test -p kokpit sahte_sapgui -- --ignored
    #[test]
    #[ignore]
    fn sahte_sapgui_ile_giris() {
        let d = crate::dosya::tests::Gecici::new("sahte-gui");
        let f = d.0.join("sahte.sct");
        fs::write(&f, r#"<?xml version="1.0"?><component><public><method name="Yeni"><parameter name="tur"/></method></public><script language="JScript"><![CDATA[
function Yeni(tur) {
  var o = { Gunluk: "" };
  var info = { User: "", SystemName: tur == "baska" ? "XXX" : "ABC" };
  var bar = { MessageType: "", Text: "" };
  function alan() { return { Text: "", SetFocus: function () { o.Gunluk += "odak;"; } }; }
  var f = { "wnd[0]/usr/txtRSYST-MANDT": alan(), "wnd[0]/usr/txtRSYST-BNAME": alan(), "wnd[0]/usr/pwdRSYST-BCODE": alan(), "wnd[0]/sbar": bar };
  f["wnd[0]"] = { Handle: 0, sendVKey: function (k) {
    o.Gunluk += "tus" + k + ":" + f["wnd[0]/usr/txtRSYST-MANDT"].Text + "/" + f["wnd[0]/usr/txtRSYST-BNAME"].Text + "/" + f["wnd[0]/usr/pwdRSYST-BCODE"].Text + ";";
    if (tur == "red") { bar.MessageType = "E"; bar.Text = "Ad veya parola hatali"; }
    else if (tur == "pencere") f["wnd[1]"] = {};
    else if (tur != "adim") info.User = "ALI";
  } };
  var ses = { Busy: false, Info: info, findById: function (id, raise) { return f[id] || null; } };
  o.DisabledByServer = tur == "kapali";
  o.Children = function (i) { return i == 0 ? ses : null; };
  o.CloseConnection = function () { o.Gunluk += "kapat;"; };
  return o;
}
]]></script></component>"#).unwrap();
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let _com = Apartment;
        let fabrika = Obj(unsafe { CoGetObject(&HSTRING::from(format!("script:{}", f.display())), None) }.unwrap());
        let e = g("Ornek", "ABC", "h");
        let dene = |tur: &str, sifre: Option<&str>| {
            let c = fabrika.obj("Yeni", &[tur.into()]).unwrap();
            let r = match login(&c, &Login { entry: &e, sid: "ABC", client: "200", user: "ALI", password: sifre }) {
                Ok(o) => o.durum.to_string(),
                Err(Stop::NoScript { server }) => format!("kapali {server}"),
                Err(Stop::Fail(m)) => m,
            };
            (r, c.text("Gunluk"))
        };
        let gitti = "tus0:200/ALI/p\"w;".to_string();
        assert_eq!(dene("tamam", Some("p\"w")), ("giris".into(), gitti.clone()));
        assert_eq!(dene("red", Some("p\"w")), ("red".into(), gitti.clone()));
        assert_eq!(dene("pencere", Some("p\"w")), ("elle".into(), gitti.clone()));
        assert_eq!(dene("adim", Some("p\"w")), ("elle".into(), gitti));
        assert_eq!(dene("tamam", None), ("elle".into(), "odak;".into()));
        assert_eq!(dene("kapali", Some("x")), ("kapali true".into(), "kapat;".into()));
        let (m, log) = dene("baska", Some("x"));
        assert!(m.contains("Şifre gönderilmedi") && log == "kapat;", "{m} {log}");
    }

    /// Gerçek SAP GUI'de giriş ekranını açar, şifresiz doldurup kapatır:
    /// SAPGUI_KAYIT="<SAP Logon adı>" cargo test -p kokpit gercek_giris -- --ignored --nocapture
    #[test]
    #[ignore]
    fn gercek_giris_ekrani() {
        let ad = std::env::var("SAPGUI_KAYIT").unwrap();
        let entry = sapgui::list().into_iter().find(|x| x.ad == ad).unwrap();
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let _com = Apartment;
        let app = engine().expect("SAP Logon açık olmalı").ok().expect("izin");
        let conn = app.obj("OpenConnection", &[ad.as_str().into(), true.into(), false.into()]).expect("bağlantı");
        println!("sunucuda kapalı: {}", conn.flag("DisabledByServer"));
        match login(&conn, &Login { entry: &entry, sid: &entry.sid, client: "200", user: "DENEME", password: None }) {
            Ok(o) => println!("{o:?}"),
            Err(Stop::NoScript { server }) => println!("scripting yok, sunucu: {server}"),
            Err(Stop::Fail(e)) => println!("hata: {e}"),
        }
        if let Some(s) = conn.obj("Children", &[0i32.into()]) {
            let i = s.obj("Info", &[]).unwrap();
            println!("sistem {:?} program {:?} client {:?} kullanıcı {:?}", i.text("SystemName"), i.text("Program"),
                s.at("wnd[0]/usr/txtRSYST-MANDT").map(|x| x.text("Text")), s.at("wnd[0]/usr/txtRSYST-BNAME").map(|x| x.text("Text")));
        }
        println!("kapandı: {}", conn.run("CloseConnection", &[]).is_ok());
    }
}
