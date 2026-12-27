//! Güncelleme ve ilk kurulum. Sürümler GitHub Releases'tan indirilir ve yalnızca yayıncının
//! imzası doğrulanırsa kurulur. İmzalama tarafı: `yayinla.ps1`.

use crate::{adt::SERVER_FILE, dosya};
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
const PUBLIC_KEY: &str = include_str!("../imza.pub");
const MANIFEST: &str = "surum.json";
pub const FILES: [&str; 2] = ["vsp-baslat.exe", "Kokpit.exe"];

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

/// ECDSA P-256 / SHA-256 imzası bu verinin mi?
fn signed(data: &[u8], signature: &str) -> bool {
    let (Some(key), Some(sig), Ok(hash)) = (unhex(PUBLIC_KEY), unhex(signature), sha256(data)) else { return false };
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
    if version(&r.surum).is_none() || FILES.iter().any(|f| !r.dosyalar.contains_key(*f)) {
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

/// Bu sürümde kurulacak dosyalar. sap-adt sunucusu 1.2.0 ve öncesinin paketinde yoktur.
fn files(r: &Release) -> Vec<&'static str> {
    FILES.into_iter().chain([SERVER_FILE]).filter(|f| r.dosyalar.contains_key(*f)).collect()
}

/// sap-adt sunucusu yoksa bu sürümün imzalı paketinden kurar: önceki sürümün güncelleyicisi bu dosyayı bilmez.
pub fn ensure_server(bin: &Path, current: &str) -> Result<(), String> {
    if bin.join(SERVER_FILE).is_file() {
        return Ok(());
    }
    let base = format!("{RELEASES}/download/v{current}");
    let r = fetch_release(&base)?.filter(|r| r.surum == current)
        .ok_or_else(|| format!("{SERVER_FILE} kurulu değil ve sürüm {current} GitHub'da bulunamadı."))?;
    install_server(bin, &r, &|name, to| download(&format!("{base}/{name}"), to, 600))
}

fn install_server(bin: &Path, r: &Release, get: &dyn Fn(&str, &Path) -> Result<bool, String>) -> Result<(), String> {
    let hash = r.dosyalar.get(SERVER_FILE).ok_or_else(|| format!("{SERVER_FILE} bu sürümün paketinde yok."))?;
    let new = bin.join(format!("{SERVER_FILE}.yeni"));
    fetch_file(get, SERVER_FILE, &new, hash)?;
    fs::rename(&new, bin.join(SERVER_FILE)).map_err(|e| format!("{SERVER_FILE} yerine konamadı: {e}"))
}

/// Değişen dosyaları önce `.yeni` olarak hazırlar, hepsi tamamsa yerlerine koyar.
fn install(bin: &Path, r: &Release, get: &dyn Fn(&str, &Path) -> Result<bool, String>) -> Result<(), String> {
    fs::create_dir_all(bin).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let mut ready = vec![];
    let result = files(r).into_iter().try_for_each(|name| {
        let hash = &r.dosyalar[name];
        if file_hash(&bin.join(name)).is_ok_and(|h| h == *hash) {
            return Ok(());
        }
        ready.push(name);
        fetch_file(get, name, &bin.join(format!("{name}.yeni")), hash)
    });
    let result = result.and_then(|_| swap(bin, &ready));
    for name in &ready {
        let _ = fs::remove_file(bin.join(format!("{name}.yeni")));
    }
    result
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

/// exe'nin dosya özelliklerindeki sürüm: 1.5.0
fn exe_version(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let len = GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut());
        let mut data = vec![0u8; len as usize];
        if len == 0 || GetFileVersionInfoW(path.as_ptr(), 0, len, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut info, mut size) = (ptr::null_mut(), 0);
        if VerQueryValueW(data.as_ptr().cast(), [u16::from(b'\\'), 0].as_ptr(), &mut info, &mut size) == 0 || info.is_null() {
            return None;
        }
        let v = ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>());
        Some(format!("{}.{}.{}", v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xffff, v.dwFileVersionLS >> 16))
    }
}

/// Program dosyalarını başka bir kurulumdan alır. Hedefte daha yeni bir Kokpit varsa dokunmaz.
pub fn copy_program(from: &Path, to: &Path, current: &str) -> Result<(), String> {
    if exe_version(&to.join("Kokpit.exe")).is_some_and(|v| newer(&v, current)) {
        return Ok(());
    }
    fs::create_dir_all(to).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let mut ready = vec![];
    for name in FILES.into_iter().chain([SERVER_FILE]) {
        let source = from.join(name);
        if source.is_file() && file_hash(&source)? != file_hash(&to.join(name)).unwrap_or_default() {
            fs::copy(&source, to.join(format!("{name}.yeni"))).map_err(|e| format!("{name} kopyalanamadı: {e}"))?;
            ready.push(name);
        }
    }
    swap(to, &ready)
}

/// Son sürümü kurar; kurulan sürümü döndürür.
pub fn apply(bin: &Path, current: &str) -> Result<String, String> {
    let r = newest(current)?.ok_or("Kokpit zaten güncel.")?;
    // "latest" bu sırada değişebilir; dosyalar imzası doğrulanan sürümün kendi adresinden alınır.
    let base = format!("{RELEASES}/download/v{}", r.surum);
    install(bin, &r, &|name, to| download(&format!("{base}/{name}"), to, 600))?;
    Ok(r.surum)
}

/// Boş bilgisayarda önerilen klasör. Masaüstü ve Belgeler OneDrive'a eşitlenebildiği için kullanılmaz.
pub fn default_dir() -> String {
    std::env::var("USERPROFILE").map(|p| format!("{p}\\MCP")).unwrap_or_else(|_| r"C:\MCP".into())
}

fn check_dir(mcp: &Path) -> Result<(), String> {
    if !mcp.is_absolute() {
        return Err(r"Klasörün tam yolunu yazın (ör. C:\MCP).".into());
    }
    Ok(())
}

/// İlk kurulum: `self_exe` bu sürümün kendisidir. Var olan dosyalara (kurallar, müşteriler) dokunulmaz.
fn setup_with(mcp: &Path, self_exe: &Path, r: &Release, get: &dyn Fn(&str, &Path) -> Result<bool, String>, vsp_hash: &str) -> Result<PathBuf, String> {
    check_dir(mcp)?;
    let kokpit = mcp.join("_kokpit");
    let bin = kokpit.join("bin");
    let vsp = kokpit.join("tools").join("vsp").join("vsp.exe");
    fs::create_dir_all(vsp.parent().unwrap_or(&kokpit)).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    install(&bin, r, &|name, to| {
        if name == "Kokpit.exe" { fs::copy(self_exe, to).map(|_| true).map_err(|e| e.to_string()) } else { get(name, to) }
    })?;
    if !file_hash(&vsp).is_ok_and(|h| h == vsp_hash) {
        let new = vsp.with_extension("yeni");
        fetch_file(get, "vsp.exe", &new, vsp_hash)?;
        fs::rename(&new, &vsp).map_err(|e| format!("vsp.exe yerine konamadı: {e}"))?;
    }
    write_rules(mcp)?;
    Ok(bin.join("Kokpit.exe"))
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

/// Kokpit'i verilen klasöre kurar ve kurulan exe'nin yolunu döndürür.
pub fn setup(mcp: &Path, current: &str) -> Result<PathBuf, String> {
    check_dir(mcp)?;
    let base = format!("{RELEASES}/download/v{current}");
    let r = fetch_release(&base)?.filter(|r| r.surum == current)
        .ok_or_else(|| format!("Sürüm {current} GitHub'da bulunamadı. Son sürümü indirip yeniden deneyin."))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    setup_with(mcp, &exe, &r, &|name, to| {
        let url = if name == "vsp.exe" { VSP_URL.to_string() } else { format!("{base}/{name}") };
        download(&url, to, 600)
    }, VSP_SHA256)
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
    update_vsp_with(mcp, VSP_SHA256, &ask_vsp, &|_, to| download(VSP_URL, to, 600))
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

    fn surum(kokpit: &str, baslat: &str) -> Release {
        let h = |s: &str| hex(&sha256(s.as_bytes()).unwrap());
        Release {
            surum: "9.0.0".into(), notlar: String::new(),
            dosyalar: [("Kokpit.exe".into(), h(kokpit)), ("vsp-baslat.exe".into(), h(baslat))].into(),
        }
    }

    fn eskiler(bin: &Path) -> usize {
        fs::read_dir(bin).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".eski")).count()
    }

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

    #[test]
    fn exe_surumu_okunur() {
        assert!(newer(&exe_version(Path::new(r"C:\Windows\explorer.exe")).unwrap(), "6.0.0"));
        let d = Gecici::new("exe-surum");
        fs::write(d.0.join("x.exe"), "x").unwrap();
        assert!(exe_version(&d.0.join("x.exe")).is_none() && exe_version(&d.0.join("yok.exe")).is_none());
        // Daha yeni kurulum eskisiyle ezilmez.
        let (eski, yeni) = (d.0.join("eski"), d.0.join("yeni"));
        fs::create_dir_all(&eski).unwrap();
        fs::create_dir_all(&yeni).unwrap();
        fs::write(eski.join("Kokpit.exe"), "eski").unwrap();
        fs::copy(r"C:\Windows\explorer.exe", yeni.join("Kokpit.exe")).unwrap();
        copy_program(&eski, &yeni, "1.5.0").unwrap();
        assert!(exe_version(&yeni.join("Kokpit.exe")).is_some());
        copy_program(&eski, &yeni, "9999.0.0").unwrap();
        assert_eq!(fs::read_to_string(yeni.join("Kokpit.exe")).unwrap(), "eski");
    }

    #[test]
    fn surum_karsilastirma() {
        assert!(newer("1.10.0", "1.9.9") && newer("2.0.0", "1.99.99"));
        for (a, b) in [("1.0.0", "1.0.0"), ("1.0.0", "1.0.1"), ("x", "1.0.0"), ("1.2", "1.0.0"), ("1.2.3.4", "1.0.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn guncelleme_yalniz_degiseni_indirir_eskisini_saklar() {
        let d = Gecici::new("gun");
        for (ad, m) in [("Kokpit.exe", "k1"), ("vsp-baslat.exe", "b1"), ("Kokpit.exe.20200101-000000.eski", "k0")] {
            fs::write(d.0.join(ad), m).unwrap();
        }
        install(&d.0, &surum("k2", "b1"), &|ad, to| {
            assert_eq!(ad, "Kokpit.exe");
            fs::write(to, "k2").unwrap();
            Ok(true)
        }).unwrap();
        assert_eq!(fs::read_to_string(d.0.join("Kokpit.exe")).unwrap(), "k2");
        assert_eq!((eskiler(&d.0), fs::read_dir(&d.0).unwrap().count()), (1, 3));
    }

    #[test]
    fn sunucu_paketi_imzali_ozetle_kurulur() {
        let d = Gecici::new("sunucu");
        let mut s = surum("k1", "b1");
        assert!(install_server(&d.0, &s, &|_, _| Ok(true)).is_err());
        s.dosyalar.insert(SERVER_FILE.into(), hex(&sha256(b"s1").unwrap()));
        assert_eq!(files(&s).len(), 3);
        let get = |m: &'static str| move |_: &str, to: &Path| fs::write(to, m).map(|_| true).map_err(|e| e.to_string());
        assert!(install_server(&d.0, &s, &get("virus")).is_err());
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 0);
        install_server(&d.0, &s, &get("s1")).unwrap();
        assert_eq!(fs::read_to_string(d.0.join(SERVER_FILE)).unwrap(), "s1");
        ensure_server(&d.0, "0.0.0").unwrap(); // kuruluysa indirme denenmez
    }

    #[test]
    fn bozuk_veya_eksik_dosya_kurulmaz() {
        let d = Gecici::new("bozuk");
        fs::write(d.0.join("Kokpit.exe"), "k1").unwrap();
        fs::write(d.0.join("vsp-baslat.exe"), "b1").unwrap();
        let s = surum("k2", "b2");
        let e = install(&d.0, &s, &|ad, to| {
            fs::write(to, if ad == "Kokpit.exe" { "virus" } else { "b2" }).unwrap();
            Ok(true)
        }).unwrap_err();
        assert!(e.contains("beklenen dosya değil"), "{e}");
        assert!(install(&d.0, &s, &|_, _| Ok(false)).is_err());
        assert!(install(&d.0, &s, &|_, _| Err("ağ yok".into())).is_err());
        assert_eq!(fs::read_to_string(d.0.join("Kokpit.exe")).unwrap(), "k1");
        assert_eq!(fs::read_to_string(d.0.join("vsp-baslat.exe")).unwrap(), "b1");
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 2);
    }

    #[test]
    fn ikinci_dosya_degismezse_ilki_geri_alinir() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Gecici::new("geri");
        fs::write(d.0.join("Kokpit.exe"), "k1").unwrap();
        fs::write(d.0.join("vsp-baslat.exe"), "b1").unwrap();
        let kilit = fs::OpenOptions::new().read(true).share_mode(1).open(d.0.join("Kokpit.exe")).unwrap();
        let e = install(&d.0, &surum("k2", "b2"), &|ad, to| {
            fs::write(to, if ad == "Kokpit.exe" { "k2" } else { "b2" }).unwrap();
            Ok(true)
        }).unwrap_err();
        drop(kilit);
        assert!(e.contains("geri kondu"), "{e}");
        assert_eq!(fs::read_to_string(d.0.join("vsp-baslat.exe")).unwrap(), "b1");
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 2);
    }

    #[test]
    fn ilk_kurulum_ve_tekrari() {
        let d = Gecici::new("kurulum");
        let inen = d.0.join("indirilen.exe");
        fs::write(&inen, "k1").unwrap();
        let (mcp, s) = (d.0.join("MCP"), surum("k1", "b1"));
        let vsp = hex(&sha256(b"vsp").unwrap());
        // Yarıda kalan kurulum klasörü "kurulu" saymaz, yeniden denenebilir.
        assert!(setup_with(&mcp, &inen, &s, &|_, _| Err("ağ yok".into()), &vsp).is_err());
        assert!(!is_marked(&mcp));
        let get = |ad: &str, to: &Path| {
            fs::write(to, if ad == "vsp.exe" { "vsp" } else { "b1" }).unwrap();
            Ok(true)
        };
        let exe = setup_with(&mcp, &inen, &s, &get, &vsp).unwrap();
        assert_eq!(exe, mcp.join("_kokpit").join("bin").join("Kokpit.exe"));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "k1");
        assert!(is_marked(&mcp) && !mcp.join(OLD_FILE).exists() && fs::read_to_string(mcp.join("CLAUDE.md")).unwrap().contains("@AGENTS.md"));
        assert!(crate::musteri::scan(&mcp).is_empty());

        // Önceki sürümün kullanıcıca düzenlenen dosyası kalır.
        fs::write(mcp.join(OLD_FILE), "# benim\n").unwrap();
        upgrade_rules(&mcp);
        assert_eq!(fs::read_to_string(mcp.join(OLD_FILE)).unwrap(), "# benim\n");
        fs::remove_file(mcp.join(OLD_FILE)).unwrap();

        // Yeni kurulumda hiç müşteri yokken sistem eklenebilir (vsp.exe _kokpit\tools'tan gelir).
        let yeni = crate::sistem::NewSystem {
            musteri: "Ilk".into(), ad: String::new(), rol: "Dev".into(), url: "https://10.0.0.1:44300".into(), sid: "ABC".into(),
            client: "100".into(), kullanici: "KUL".into(), sifre: String::new(), paketler: vec!["ZPP".into()],
        };
        crate::sistem::add(&mcp, &mcp.join("_kokpit"), &yeni, |_, _, _| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(mcp.join("Ilk/tools/vsp/vsp.exe")).unwrap(), "vsp");
        assert!(crate::musteri::find(&mcp, "Ilk").unwrap().problems.is_empty());

        // Yeniden kurulumda kullanıcının dosyaları kalır, hiçbir şey indirilmez.
        let benim = format!("benim\n\n{ROOT_MARK} -->\n");
        fs::write(mcp.join("AGENTS.md"), &benim).unwrap();
        setup_with(&mcp, &inen, &s, &|ad, _| panic!("indirilmemeli: {ad}"), &vsp).unwrap();
        assert_eq!(fs::read_to_string(mcp.join("AGENTS.md")).unwrap(), benim);

        // Dolu klasör de kök olabilir; içindekilere dokunulmaz.
        fs::create_dir_all(d.0.join("Musteri")).unwrap();
        fs::write(d.0.join("Musteri").join("x"), "1").unwrap();
        setup_with(&d.0, &inen, &s, &get, &vsp).unwrap();
        assert_eq!(fs::read_to_string(d.0.join("Musteri").join("x")).unwrap(), "1");
        assert!(setup_with(Path::new("MCP"), &inen, &s, &get, &vsp).is_err());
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
        let d = Gecici::new("paket");
        install(&d.0, &r, &|ad, to| fs::copy(paket.join(ad), to).map(|_| true).map_err(|e| e.to_string())).unwrap();
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), FILES.len() + 1, "Kokpit.exe, vsp-baslat.exe ve {SERVER_FILE}");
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
