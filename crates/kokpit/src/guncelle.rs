//! Güncelleme ve ilk kurulum. Sürümler GitHub Releases'tan indirilir ve yalnızca yayıncının
//! imzası doğrulanırsa kurulur. İmzalama tarafı: `betikler/imzala.mjs` (GitHub) ve `yayinla.ps1` (elle).

use crate::{dosya, kurulum};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use windows_sys::Win32::Security::Cryptography::{
    BCryptDestroyKey, BCryptHash, BCryptImportKeyPair, BCryptVerifySignature, BCRYPT_ECCPUBLIC_BLOB,
    BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RELEASES: &str = "https://github.com/ErenFioriCanavari/AbapMCPKokpit/releases";
/// Her satır bir yayıncı anahtarı: elle yayınlayan bilgisayarınki ve GitHub'daki. Birinin imzası yeter.
const PUBLIC_KEYS: &str = include_str!("../imza.pub");
const MANIFEST: &str = "surum.json";
/// Program Files'a kuran dosya. Güncelleme de onunla yapılır.
const SETUP: &str = "SAP-Kokpit-Setup.exe";

/// vsp'nin kendi sürüm sayfası; dosyanın özeti sabittir, değişirse kurulmaz.
const VSP_URL: &str = "https://github.com/oisee/vibing-steampunk/releases/download/v2.61.0/vsp-windows-amd64.exe";
const VSP_SHA256: &str = "60c6de8551f8036cee9b8c9299a314f57684d45b133898e5592c280e8c3f2586";

const AGENTS: &str = include_str!("../sablon/AGENTS.md");
const CLAUDE: &str = include_str!("../sablon/CLAUDE.md");

#[derive(Deserialize, Debug)]
pub struct Release {
    pub surum: String,
    #[serde(default)]
    pub notlar: String,
    dosyalar: BTreeMap<String, String>,
}

/// Arayüze giden güncelleme bilgisi.
#[derive(Serialize)]
pub struct Update {
    pub surum: String,
    pub notlar: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    let len = u32::try_from(data.len()).map_err(|_| "Dosya çok büyük.")?;
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, ptr::null(), 0, data.as_ptr(), len, out.as_mut_ptr(), 32) };
    if r == 0 { Ok(out) } else { Err(format!("Özet hesaplanamadı ({r:#x})")) }
}

/// Metnin SHA-256 özeti.
pub fn text_hash(text: &str) -> Result<String, String> {
    Ok(hex(&sha256(text.as_bytes())?))
}

fn file_hash(path: &Path) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("{} okunamadı: {e}", path.display()))?;
    Ok(hex(&sha256(&data)?))
}

/// İmza bu verinin ve bilinen anahtarlardan birinin mi?
fn signed(data: &[u8], signature: &str) -> bool {
    PUBLIC_KEYS.lines().any(|key| signed_by(key, data, signature))
}

/// ECDSA P-256 / SHA-256 imzası bu anahtarla bu veriye mi atılmış?
fn signed_by(key: &str, data: &[u8], signature: &str) -> bool {
    let (Some(key), Some(sig), Ok(hash)) = (unhex(key), unhex(signature), sha256(data)) else { return false };
    if key.len() != 72 || sig.len() != 64 {
        return false;
    }
    unsafe {
        let mut handle = ptr::null_mut();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, ptr::null_mut(), BCRYPT_ECCPUBLIC_BLOB, &mut handle, key.as_ptr(), 72, 0) != 0 {
            return false;
        }
        let r = BCryptVerifySignature(handle, ptr::null(), hash.as_ptr(), 32, sig.as_ptr(), 64, 0);
        BCryptDestroyKey(handle);
        r == 0
    }
}

fn version(s: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = s.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

fn newer(a: &str, b: &str) -> bool {
    matches!((version(a), version(b)), (Some(a), Some(b)) if a > b)
}

/// İmzası doğrulanmış sürüm bilgisi.
fn parse_release(text: &[u8], signature: &str) -> Result<Release, String> {
    if !signed(text, signature) {
        return Err("Sürümün imzası doğrulanamadı; güvenlik için kurulmadı.".into());
    }
    let r: Release = serde_json::from_slice(text).map_err(|_| "Sürüm bilgisi okunamadı.")?;
    if version(&r.surum).is_none() || !r.dosyalar.contains_key(SETUP) {
        return Err("Sürüm bilgisi eksik.".into());
    }
    Ok(r)
}

/// Windows'un kendi curl'ü ile indirir. Dosya yoksa (404) `false`.
fn download(url: &str, to: &Path, seconds: u32) -> Result<bool, String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let out = Command::new(Path::new(&root).join("System32").join("curl.exe"))
        .args(["-q", "-sSL", "--proto", "=https", "--proto-redir", "=https", "--ssl-revoke-best-effort", "--connect-timeout", "10"])
        .args(["--max-filesize", "104857600", "--max-time", &seconds.to_string(), "-w", "%{http_code}", "-o"])
        .arg(to)
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("İndirme başlatılamadı: {e}"))?;
    let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
    match (out.status.success(), code.as_str()) {
        (true, "200") => Ok(true),
        (true, "404") => {
            let _ = fs::remove_file(to);
            Ok(false)
        }
        _ => {
            let _ = fs::remove_file(to);
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("GitHub'dan indirilemedi. İnternet bağlantısını kontrol edin. ({})", if why.is_empty() { code } else { why }))
        }
    }
}

/// Bitince silinen geçici klasör.
struct Temp(PathBuf);
impl Temp {
    fn new() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("sap-kokpit-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&d).map_err(|e| format!("Geçici klasör oluşturulamadı: {e}"))?;
        Ok(Temp(d))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sürüm bilgisini ve imzasını indirir. Yayınlanmış sürüm yoksa `None`.
fn fetch_release(base: &str) -> Result<Option<Release>, String> {
    let tmp = Temp::new()?;
    let (m, s) = (tmp.0.join("m"), tmp.0.join("s"));
    if !download(&format!("{base}/{MANIFEST}"), &m, 30)? || !download(&format!("{base}/{MANIFEST}.imza"), &s, 30)? {
        return Ok(None);
    }
    let text = fs::read(&m).map_err(|e| e.to_string())?;
    parse_release(&text, &fs::read_to_string(&s).unwrap_or_default()).map(Some)
}

fn newest(current: &str) -> Result<Option<Release>, String> {
    Ok(fetch_release(&format!("{RELEASES}/latest/download"))?.filter(|r| newer(&r.surum, current)))
}

/// Yeni sürüm varsa bilgisi.
pub fn check(current: &str) -> Result<Option<Update>, String> {
    Ok(newest(current)?.map(|r| Update { surum: r.surum, notlar: r.notlar }))
}

/// Dosyayı indirir ve özeti tutmuyorsa siler.
fn fetch_file(get: &dyn Fn(&str, &Path) -> Result<bool, String>, name: &str, to: &Path, hash: &str) -> Result<(), String> {
    if !get(name, to)? {
        return Err(format!("{name} bu sürümde bulunamadı."));
    }
    if file_hash(to)? != hash {
        let _ = fs::remove_file(to);
        return Err(format!("{name} beklenen dosya değil; güvenlik için kurulmadı."));
    }
    Ok(())
}

/// Çalışan exe'nin üzerine yazılamaz ama adı değiştirilebilir. Biri olmazsa hepsi eski haline döner.
fn swap(bin: &Path, names: &[&str]) -> Result<(), String> {
    let time = dosya::timestamp();
    let old = |n: &str| bin.join(format!("{n}.{time}.eski"));
    let mut done: Vec<&str> = vec![];
    for name in names {
        let target = bin.join(name);
        let had = target.exists();
        let r = if had { fs::rename(&target, old(name)) } else { Ok(()) };
        let r = r.and_then(|_| {
            fs::rename(bin.join(format!("{name}.yeni")), &target).inspect_err(|_| {
                if had {
                    let _ = fs::rename(old(name), &target);
                }
            })
        });
        if let Err(e) = r {
            for d in done {
                let _ = fs::remove_file(bin.join(d));
                let _ = fs::rename(old(d), bin.join(d));
            }
            return Err(format!("{name} değiştirilemedi, eski sürüm geri kondu: {e}"));
        }
        done.push(name);
    }
    // Her exe'nin yalnızca bir önceki sürümü kalır; hâlâ çalışan silinemezse sonraki güncellemede silinir.
    for name in names {
        let mut olds: Vec<PathBuf> = fs::read_dir(bin).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with(&format!("{name}.")) && f.ends_with(".eski")))
            .collect();
        olds.sort();
        olds.pop();
        for p in olds {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

/// Kurulum başladığını bu adla bildirir (`betikler\kurulum.iss`).
const SETUP_MUTEX: &str = "SAP-Kokpit-Kurulum";

/// Kurulum dosyası yönetici izniyle çalışmaya başladı mı?
fn setup_running() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::{OpenMutexW, PROCESS_SYNCHRONIZE};
    let name: Vec<u16> = SETUP_MUTEX.encode_utf16().chain([0]).collect();
    // SAFETY: ad sıfırla biter; açılan tanıtıcı kapatılır.
    unsafe {
        let h = OpenMutexW(PROCESS_SYNCHRONIZE, 0, name.as_ptr());
        if h.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED; // yöneticinin açtığı kilit vardır ama okunamaz
        }
        CloseHandle(h);
        true
    }
}

/// Kurulumu başlatır ve kullanıcı Windows'un izin sorusunu yanıtlayana kadar bekler.
fn launch_setup(setup: &Path, args: &[String], running: impl Fn() -> bool) -> Result<(), String> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::process::CommandExt as _;
    // Özeti doğrulanan dosya, izin sorusu ekrandayken başkasıyla değiştirilemesin: yalnızca okumaya açık tutulur.
    let _held = fs::OpenOptions::new().read(true).share_mode(1).open(setup).map_err(|e| format!("Kurulum dosyası açılamadı: {e}"))?;
    let mut cmd = Command::new(setup);
    for a in args {
        cmd.raw_arg(a);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Kurulum başlatılamadı: {e}"))?;
    loop {
        if running() {
            return Ok(());
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Kurulum başlamadı; Windows'un izin sorusuna Evet denmesi gerekir. Hiçbir şey değişmedi.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Son sürümün (yoksa bu sürümün) kurulum dosyasını indirir, imzasını doğrular ve başlatır.
/// Proje klasörü kurulumda yeniden sorulmaz. Başarılıysa Kokpit kapanmalıdır; kurulum bitince yeniden açılır.
pub fn install(mcp: &Path, current: &str) -> Result<(), String> {
    let r = match newest(current)? {
        Some(r) => r,
        None => fetch_release(&format!("{RELEASES}/download/v{current}"))?.filter(|r| r.surum == current)
            .ok_or_else(|| format!("Sürüm {current} GitHub'da bulunamadı."))?,
    };
    // Kurulum bizden uzun yaşar: dosyası sonraki güncellemede silinir.
    let dir = std::env::temp_dir().join("SAP-Kokpit-kurulum");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Geçici klasör oluşturulamadı: {e}"))?;
    let setup = dir.join(SETUP);
    // "latest" bu sırada değişebilir; dosya imzası doğrulanan sürümün kendi adresinden alınır.
    let base = format!("{RELEASES}/download/v{}", r.surum);
    fetch_file(&|name, to| download(&format!("{base}/{name}"), to, 600), SETUP, &setup, &r.dosyalar[SETUP])?;
    let mut args: Vec<String> = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"].map(String::from).into();
    args.push(format!("/PROJE=\"{}\"", mcp.display()));
    launch_setup(&setup, &args, setup_running)
}

/// Boş bilgisayarda önerilen klasör. Masaüstü ve Belgeler OneDrive'a eşitlenebildiği için kullanılmaz.
pub fn default_dir() -> String {
    std::env::var("USERPROFILE").map(|p| format!("{p}\\MCP")).unwrap_or_else(|_| r"C:\MCP".into())
}

/// Klasörü proje klasörü yapar. Var olan dosyalara (kurallar, müşteriler) dokunulmaz.
pub fn setup(mcp: &Path) -> Result<(), String> {
    fs::create_dir_all(mcp.join("_kokpit")).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    write_rules(mcp)
}

/// Önceki sürümlerin GENEL_KURALLAR.md şablonları (satır sonu LF iken SHA-256).
const OLD_RULES: [&str; 3] = [
    "1270c478f7314a3dcdfc08b19bee842bf10df4b1be753677de66939abfab4acf",
    "5fabef9134bc0d16f4f3be2555eb06a4614a63e7ad0f4d7a3833593ac2fe977b",
    "b13b4e89610f60c2ccf3828e6e9dbc12a1f720fca9086340a01f75579df8c467",
];
/// O sürümlerin ana klasöre yazdığı CLAUDE.md.
const OLD_CLAUDE: &str = "57eb0700d68cefaaa22f4ab55961fd456a9dac6f2fb416f36b4cf2cf0b82a046";
const OLD_FILE: &str = "GENEL_KURALLAR.md";
/// AGENTS.md içindeki bu satır klasörü Kokpit kökü yapar.
const ROOT_MARK: &str = "<!-- KOKPIT:KOK";

/// Kokpit'in ana klasörü mü? Önceki sürümlerde işaret GENEL_KURALLAR.md dosyasıydı.
pub fn is_marked(dir: &Path) -> bool {
    dir.join(OLD_FILE).is_file() || dosya::read_text(&dir.join("AGENTS.md")).is_some_and(|t| t.contains(ROOT_MARK))
}

/// Tek parça GENEL_KURALLAR.md'den geçiş: hiç değiştirilmemişse kaldırılır, kullanıcının düzenlediği kalır.
pub fn upgrade_rules(mcp: &Path) {
    let old = mcp.join(OLD_FILE);
    let is = |p: &Path, list: &[&str]| dosya::read_text(p).is_some_and(|t| sha256(t.replace("\r\n", "\n").as_bytes()).is_ok_and(|h| list.contains(&hex(&h).as_str())));
    let unchanged = is(&old, &OLD_RULES);
    if old.exists() && !unchanged {
        let _ = write_rules(mcp); // CLAUDE.md onu yüklemeyi sürdürür
        return;
    }
    let claude = mcp.join("CLAUDE.md");
    // Yazılamazsa sonraki açılışta yeniden denenir; işaret yerine konmadan eskisi silinmez.
    if is(&claude, &[OLD_CLAUDE]) && dosya::write_safe(&claude, CLAUDE).is_err() {
        return;
    }
    if write_rules(mcp).is_ok() && unchanged {
        let _ = fs::remove_file(&old);
    }
}

/// AGENTS.md en son yazılır: klasör ancak kurulum tamamsa ana klasör sayılır. Var olan metin kalır.
pub fn write_rules(mcp: &Path) -> Result<(), String> {
    let claude = mcp.join("CLAUDE.md");
    if !claude.exists() {
        dosya::write_safe(&claude, CLAUDE).map_err(|e| format!("CLAUDE.md yazılamadı: {e}"))?;
    }
    let p = mcp.join("AGENTS.md");
    let old = dosya::read_text(&p);
    if old.is_none() && p.exists() {
        return Err("AGENTS.md okunamadı.".into());
    }
    let new = match old {
        Some(t) if t.contains(ROOT_MARK) => return Ok(()),
        Some(t) if !t.trim().is_empty() => format!("{}\n\n{AGENTS}", t.trim_end()),
        _ => AGENTS.to_string(),
    };
    dosya::write_safe(&p, &new).map_err(|e| format!("AGENTS.md yazılamadı: {e}"))
}

/// Kokpit'in denenmiş vsp sürümü ve klasörlerdeki sürümler.
#[derive(Serialize)]
pub struct VspState {
    pub surum: String,
    /// (klasör, sürüm, eski mi)
    pub klasorler: Vec<(String, String, bool)>,
}

fn vsp_version() -> &'static str {
    VSP_URL.split("/download/v").nth(1).and_then(|s| s.split('/').next()).unwrap_or("")
}

/// `vsp version v2.61.0 (commit: ...)` -> 2.61.0
fn parse_vsp_version(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|w| w.strip_prefix('v').filter(|v| version(v).is_some())).map(String::from)
}

fn vsp_files(mcp: &Path) -> Vec<(String, PathBuf)> {
    let mut l: Vec<_> = fs::read_dir(mcp).into_iter().flatten().flatten()
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path().join("tools").join("vsp").join("vsp.exe")))
        .filter(|(n, p)| (n == "_kokpit" || !n.starts_with(['_', '.'])) && p.is_file()).collect();
    l.sort();
    l
}

fn vsp_state_with(mcp: &Path, hash: &str, ask: &dyn Fn(&Path) -> Option<String>) -> VspState {
    let klasorler = vsp_files(mcp).into_iter().map(|(name, p)| {
        if file_hash(&p).is_ok_and(|h| h == hash) {
            return (name, vsp_version().to_string(), false);
        }
        let v = ask(&p);
        // Elle konmuş daha yeni bir sürüm eskitilmez.
        let old = v.as_deref().is_some_and(|v| newer(vsp_version(), v));
        (name, v.unwrap_or_else(|| "bilinmiyor".into()), old)
    }).collect();
    VspState { surum: vsp_version().into(), klasorler }
}

fn ask_vsp(p: &Path) -> Option<String> {
    let out = Command::new(p).arg("--version").current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    parse_vsp_version(&String::from_utf8_lossy(&out.stdout))
}

pub fn vsp_state(mcp: &Path) -> VspState {
    vsp_state_with(mcp, VSP_SHA256, &ask_vsp)
}

fn update_vsp_with(mcp: &Path, hash: &str, ask: &dyn Fn(&Path) -> Option<String>, get: &dyn Fn(&str, &Path) -> Result<bool, String>) -> Result<Vec<String>, String> {
    let state = vsp_state_with(mcp, hash, ask);
    let old: Vec<_> = state.klasorler.into_iter().filter(|k| k.2).map(|k| k.0).collect();
    if old.is_empty() {
        return Ok(old);
    }
    let tmp = Temp::new()?;
    let new = tmp.0.join("vsp.exe");
    fetch_file(get, "vsp.exe", &new, hash)?;
    let mut done = vec![];
    for name in old {
        let dir = mcp.join(&name).join("tools").join("vsp");
        let r = fs::copy(&new, dir.join("vsp.exe.yeni")).map_err(|e| e.to_string()).and_then(|_| swap(&dir, &["vsp.exe"]));
        if let Err(e) = r {
            let _ = fs::remove_file(dir.join("vsp.exe.yeni"));
            return Err(format!("{name}: {e}{}", if done.is_empty() { String::new() } else { format!(" Güncellenenler: {}", done.join(", ")) }));
        }
        done.push(name);
    }
    Ok(done)
}

/// Eski vsp.exe'leri günceller; açık oturumlar kapanana kadar eskisiyle çalışır. Güncellenen klasörleri döner.
pub fn update_vsp(mcp: &Path) -> Result<Vec<String>, String> {
    let own = kurulum::program_dir(&mcp.join("_kokpit")).join("tools").join("vsp").join("vsp.exe");
    update_vsp_with(mcp, VSP_SHA256, &ask_vsp, &|_, to| {
        if fs::copy(&own, to).is_ok() { Ok(true) } else { download(VSP_URL, to, 600) }
    })
}

/// Masaüstüne "SAP Kokpit" kısayolu koyar.
pub fn desktop_shortcut(exe: &Path) -> Result<(), String> {
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; $w = New-Object -ComObject WScript.Shell; \
        $s = $w.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'SAP Kokpit.lnk')); \
        $s.TargetPath = $env:KOKPIT_EXE; $s.WorkingDirectory = Split-Path $env:KOKPIT_EXE; $s.Save()";
    let ok = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("KOKPIT_EXE", exe)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("Masaüstü kısayolu oluşturulamadı.".into()) }
}

/// Masaüstü, Başlat menüsü ve görev çubuğundaki Kokpit kısayollarını yeni exe'ye çevirir.
pub fn retarget_shortcuts(old: &Path, new: &Path) {
    const SCRIPT: &str = "$w = New-Object -ComObject WScript.Shell; \
        $d = [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'), \
            (Join-Path $env:APPDATA 'Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar'); \
        foreach ($f in Get-ChildItem -LiteralPath $d -Filter *.lnk -ErrorAction SilentlyContinue) { \
            $s = $w.CreateShortcut($f.FullName); \
            if ($s.TargetPath -eq $env:KOKPIT_ESKI) { $s.TargetPath = $env:KOKPIT_EXE; $s.WorkingDirectory = Split-Path $env:KOKPIT_EXE; $s.Save() } }";
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("KOKPIT_ESKI", old)
        .env("KOKPIT_EXE", new)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

const WAIT_ARG: &str = "--bekle=";

/// Yeni exe'yi başlatır; o, bu süreç kapanana kadar bekler (aynı anda tek Kokpit çalışabilir).
pub fn start_after_exit(exe: &Path) -> Result<(), String> {
    // Çalışma klasörü exe'nin yanı olur; eski kurulumun klasörünü açık tutmaz.
    Command::new(exe).arg(format!("{WAIT_ARG}{}", std::process::id())).current_dir(exe.parent().unwrap_or(exe)).spawn().map(|_| ())
        .map_err(|e| format!("Kokpit yeniden başlatılamadı; elle açın: {e}"))
}

/// Windows bu sürece klasör bağlantılarını kapatmış mı. Kurulum programı bu kısıtla çalışır ve başlattığı her sürece geçirir;
/// öyle açılan Kokpit, ondan açılan Claude ve VS Code da ortak kuralları okuyamaz ("güvenilmeyen bağlama noktası").
pub fn links_blocked() -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessMitigationPolicy, ProcessRedirectionTrustPolicy};
    let mut v = 0u32;
    unsafe { GetProcessMitigationPolicy(GetCurrentProcess(), ProcessRedirectionTrustPolicy, (&raw mut v).cast(), 4) != 0 && v & 1 != 0 }
}

/// Kısıtlı açılmışsa Kokpit'i Gezgin'e açtırır; onun başlattığı süreç kısıtı almaz. `true`: bu süreç kapanmalı.
pub fn restart_unblocked() -> bool {
    if !links_blocked() {
        return false;
    }
    // Gezgin'den açılan da kısıtlıysa sonsuz döngüye girilmez.
    let mark = std::env::temp_dir().join("sap-kokpit-yeniden.txt");
    let recent = fs::metadata(&mark).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 60));
    if recent || fs::write(&mark, "").is_err() {
        return false;
    }
    std::env::current_exe().and_then(|exe| Command::new("explorer.exe").arg(exe).spawn()).is_ok()
}

pub fn wait_for_previous(args: &[String]) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let Some(pid) = args.iter().find_map(|a| a.strip_prefix(WAIT_ARG)?.parse::<u32>().ok()) else { return };
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    /// "deneme" metninin yayıncı anahtarıyla atılmış imzası.
    const IMZA: &str = "07a79afce367222b1bbbb1434c1b789a50d0086ba03a1f5293706fe599e2622e93db7c727be6a80a8bb57f7194a1406fbda85e9a72f9b98ca33c225d8035c249";

    #[test]
    fn imza_yalniz_ozgun_metni_kabul_eder() {
        assert_eq!(hex(&sha256(b"abc").unwrap()), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(signed(b"deneme", IMZA) && signed(b"deneme", &format!("{IMZA}\r\n")));
        assert!(!signed(b"deneme2", IMZA));
        let degisik = format!("{}{}", if IMZA.starts_with('0') { "1" } else { "0" }, &IMZA[1..]);
        for bozuk in ["", "zz", "şş", &IMZA[2..], &degisik] {
            assert!(!signed(b"deneme", bozuk), "{bozuk}");
        }
        assert!(parse_release(b"{}", IMZA).unwrap_err().contains("imzası"));
    }

    /// `imza.pub` satırları geçerli anahtar olmalı: bozuk satır, o anahtarla imzalanan her sürümü reddettirir.
    #[test]
    fn anahtar_listesi_ve_github_imzasi() {
        for key in PUBLIC_KEYS.lines().map(str::trim).filter(|l| !l.is_empty()) {
            assert!(key.len() == 144 && key.starts_with("4543533120000000") && unhex(key).is_some(), "{key}");
        }
        // betikler/imzala.mjs'in yöntemiyle, yalnızca bu deneme için üretilmiş bir anahtarla atılmış imza.
        const KEY: &str = "4543533120000000ac4afef304c6c8827c061946913a0dfee75229944cd923d464adfad01b9a4bd090be4e2b4eeed9b66823f7ea9e4ca4ec607d23e1ae5505ca7c7b20f2cf3a98e4";
        const SIG: &str = "4241086ecd18cacd5f844a31f4f51b1917a83f2e9e240c61b31429e3fd8ec0dcff8ce9b0a1b7be6184c36a2cc6b6248388ba916fd84e2c64380040729ac6e05b";
        assert!(signed_by(KEY, b"deneme", SIG) && !signed_by(KEY, b"deneme2", SIG));
        assert!(!signed(b"deneme", SIG), "listede olmayan anahtar kabul edilmez");
    }

    #[test]
    fn surum_karsilastirma() {
        assert!(newer("1.10.0", "1.9.9") && newer("2.0.0", "1.99.99"));
        for (a, b) in [("1.0.0", "1.0.0"), ("1.0.0", "1.0.1"), ("x", "1.0.0"), ("1.2", "1.0.0"), ("1.2.3.4", "1.0.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn bozuk_veya_eksik_dosya_calistirilmaz() {
        let d = Gecici::new("bozuk");
        let (f, hash) = (d.0.join(SETUP), hex(&sha256(b"s1").unwrap()));
        let get = |m: &'static str| move |_: &str, to: &Path| fs::write(to, m).map(|_| true).map_err(|e| e.to_string());
        assert!(fetch_file(&get("virus"), SETUP, &f, &hash).unwrap_err().contains("beklenen dosya değil"));
        assert!(!f.exists());
        assert!(fetch_file(&|_, _| Ok(false), SETUP, &f, &hash).is_err());
        fetch_file(&get("s1"), SETUP, &f, &hash).unwrap();
    }

    #[test]
    fn izin_verilmezse_kokpit_kapanmaz() {
        let cmd = PathBuf::from(std::env::var("ComSpec").unwrap());
        let args = |s: &str| vec!["/d".to_string(), "/c".into(), s.into()];
        assert!(launch_setup(&cmd, &args("exit 1"), || false).unwrap_err().contains("izin sorusuna"));
        launch_setup(&cmd, &args("exit 0"), || true).unwrap();
        assert!(!setup_running());
    }

    #[test]
    fn dosya_degisimi_yarim_kalmaz() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Gecici::new("geri");
        let oku = |f: &str| fs::read_to_string(d.0.join(f)).unwrap();
        for f in ["a.exe", "b.exe"] {
            fs::write(d.0.join(f), "1").unwrap();
            fs::write(d.0.join(format!("{f}.yeni")), "2").unwrap();
        }
        let kilit = fs::OpenOptions::new().read(true).share_mode(1).open(d.0.join("b.exe")).unwrap();
        assert!(swap(&d.0, &["a.exe", "b.exe"]).unwrap_err().contains("geri kondu"));
        assert_eq!((oku("a.exe"), oku("b.exe")), ("1".into(), "1".into()));
        drop(kilit);
        fs::write(d.0.join("a.exe.yeni"), "2").unwrap();
        fs::write(d.0.join("a.exe.20200101-000000.eski"), "0").unwrap();
        swap(&d.0, &["a.exe", "b.exe"]).unwrap();
        assert_eq!((oku("a.exe"), oku("b.exe")), ("2".into(), "2".into()));
        let eski = fs::read_dir(&d.0).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".eski")).count();
        assert_eq!(eski, 2, "her dosyanın yalnızca bir önceki sürümü kalır");
    }

    #[test]
    fn ilk_kurulum_ve_tekrari() {
        let d = Gecici::new("kurulum");
        let mcp = d.0.join("MCP");
        setup(&mcp).unwrap();
        assert!(is_marked(&mcp) && !mcp.join(OLD_FILE).exists() && fs::read_to_string(mcp.join("CLAUDE.md")).unwrap().contains("@AGENTS.md"));
        assert!(crate::musteri::scan(&mcp).is_empty());

        // Önceki sürümün kullanıcıca düzenlenen dosyası kalır.
        fs::write(mcp.join(OLD_FILE), "# benim\n").unwrap();
        upgrade_rules(&mcp);
        assert_eq!(fs::read_to_string(mcp.join(OLD_FILE)).unwrap(), "# benim\n");
        fs::remove_file(mcp.join(OLD_FILE)).unwrap();

        // Yeni kurulumda hiç müşteri yokken sistem eklenebilir (vsp.exe programla gelir).
        let vsp = kurulum::program_dir(&mcp.join("_kokpit")).join("tools").join("vsp");
        fs::create_dir_all(&vsp).unwrap();
        fs::write(vsp.join("vsp.exe"), "vsp").unwrap();
        let yeni = crate::sistem::NewSystem {
            musteri: "Ilk".into(), ad: String::new(), rol: "Dev".into(), url: "https://10.0.0.1:44300".into(), sid: "ABC".into(),
            client: "100".into(), kullanici: "KUL".into(), sifre: String::new(), dil: String::new(), paketler: vec!["ZPP".into()], tur: String::new(),
        };
        crate::sistem::add(&mcp, &mcp.join("_kokpit"), &yeni, |_, _, _| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(mcp.join("Ilk/tools/vsp/vsp.exe")).unwrap(), "vsp");
        assert!(crate::musteri::find(&mcp, "Ilk").unwrap().problems.is_empty());

        // Yeniden kurulumda kullanıcının dosyaları kalır.
        let benim = format!("benim\n\n{ROOT_MARK} -->\n");
        fs::write(mcp.join("AGENTS.md"), &benim).unwrap();
        setup(&mcp).unwrap();
        assert_eq!(fs::read_to_string(mcp.join("AGENTS.md")).unwrap(), benim);
    }

    #[test]
    fn yeni_surec_oncekinin_kapanmasini_bekler() {
        let mut onceki = Command::new("ping.exe").args(["-n", "3", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        wait_for_previous(&["Kokpit.exe".into(), format!("{WAIT_ARG}{}", onceki.id())]);
        assert!(onceki.try_wait().unwrap().is_some());
        wait_for_previous(&["Kokpit.exe".into(), format!("{WAIT_ARG}x")]);
    }

    /// `yayinla.ps1` hazırladığı paketi yayından önce bununla doğrular (KOKPIT_PAKET = paket klasörü).
    #[test]
    #[ignore]
    fn paket_dogrulanir() {
        let paket = PathBuf::from(std::env::var("KOKPIT_PAKET").expect("KOKPIT_PAKET yok"));
        let oku = |ad: &str| fs::read(paket.join(ad)).unwrap();
        let r = parse_release(&oku(MANIFEST), &String::from_utf8(oku("surum.json.imza")).unwrap()).unwrap();
        assert_eq!(r.surum, env!("CARGO_PKG_VERSION"));
        for (ad, ozet) in &r.dosyalar {
            assert_eq!(&file_hash(&paket.join(ad)).unwrap(), ozet, "{ad}");
        }
        // 1.7 ve öncesi yalnızca bu dosyaları tanır; onlarla güncellenip kurulumu tamamlamayı önerir.
        for ad in ["Kokpit.exe", "vsp-baslat.exe", crate::adt::SERVER_FILE] {
            assert!(r.dosyalar.contains_key(ad), "{ad}");
        }
    }

    #[test]
    fn vsp_yalniz_eskiyse_guncellenir() {
        assert_eq!(vsp_version(), "2.61.0");
        assert_eq!(parse_vsp_version("vsp version v2.61.0 (commit: 6e)").as_deref(), Some("2.61.0"));
        let d = Gecici::new("vsp");
        for (ad, icerik) in [("A", "1.0.0"), ("B", "yeni"), ("C", "99.0.0"), ("D", "?"), ("_kurulum", "1.0.0")] {
            let p = d.0.join(ad).join("tools/vsp");
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("vsp.exe"), icerik).unwrap();
        }
        let hash = hex(&sha256(b"yeni").unwrap());
        let ask = |p: &Path| fs::read_to_string(p).ok().filter(|v| version(v).is_some());
        let oku = |ad: &str| fs::read_to_string(d.0.join(ad).join("tools/vsp/vsp.exe")).unwrap();
        // Yanlış dosya inerse hiçbir şey değişmez.
        assert!(update_vsp_with(&d.0, &hash, &ask, &|_, to| fs::write(to, "sahte").map(|_| true).map_err(|e| e.to_string())).is_err());
        assert_eq!(oku("A"), "1.0.0");
        let get = |_: &str, to: &Path| fs::write(to, "yeni").map(|_| true).map_err(|e| e.to_string());
        assert_eq!(update_vsp_with(&d.0, &hash, &ask, &get).unwrap(), ["A"]);
        assert_eq!((oku("A").as_str(), oku("C").as_str(), oku("D").as_str(), oku("_kurulum").as_str()), ("yeni", "99.0.0", "?", "1.0.0"));
        assert!(update_vsp_with(&d.0, &hash, &ask, &|_, _| panic!("indirilmemeli")).unwrap().is_empty());
    }

    /// İnternet gerektirir: `cargo test -- --ignored internet`
    #[test]
    #[ignore]
    fn internet_vsp_indirilir_ve_dogrulanir() {
        let d = Gecici::new("ag");
        let f = d.0.join("vsp.exe");
        fetch_file(&|_, to| download(VSP_URL, to, 300), "vsp.exe", &f, VSP_SHA256).unwrap();
        assert!(!download("https://github.com/oisee/vibing-steampunk/releases/download/v2.61.0/yok", &f, 30).unwrap());
        assert!(!f.exists());
        assert!(download("https://yok.invalid/x", &f, 30).is_err());
        assert!(download("http://github.com/", &f, 30).is_err());
        println!("yayın: {:?}", check("0.0.1").map(|u| u.map(|u| u.surum)));
    }
}
