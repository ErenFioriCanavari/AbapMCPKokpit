//! Proje klasörünü (kökü) değiştirme: seçilen yeri tarama, taşıma, var olana bağlanma, sıfırdan kurma.
//!
//! Seçilen klasör kullanıcı ayarında durur (`kasa::project_dir`); geçiş, o kaydı değiştirip Kokpit'i yeniden açmaktır.
//! Eski klasör burada silinmez: yeni Kokpit açılınca kullanıcı onaylarsa Geri Dönüşüm Kutusu'na gider.

use crate::{dosya, duzenle, guncelle, kurulum, musteri};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io;
use std::os::windows::fs::{FileTypeExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Klasörü Kokpit kökü yapan dosyalar (ikincisi önceki sürümlerden). Kopyalamada en son yazılır: yarım kalan klasör kök sayılmaz.
const MARKERS: [&str; 2] = ["AGENTS.md", "GENEL_KURALLAR.md"];
const KOKPIT: &str = "_kokpit";
const RECORD: &str = "tasima.json";

pub type Say<'a> = &'a dyn Fn(&str);

// ---------- Yollar ----------

/// Bağlantıları çözülmüş yol; henüz olmayan klasörde var olan en yakın üst klasörden hesaplanır.
fn real(p: &Path) -> PathBuf {
    for a in p.ancestors() {
        if let Ok(c) = a.canonicalize() {
            return c.join(p.strip_prefix(a).unwrap_or(Path::new("")));
        }
    }
    p.to_path_buf()
}

fn key(p: &Path) -> String {
    real(p).to_string_lossy().trim_end_matches('\\').to_lowercase()
}

pub fn same(a: &Path, b: &Path) -> bool {
    key(a) == key(b)
}

/// `p`, `dir`in kendisi veya içinde mi?
pub fn inside(p: &Path, dir: &Path) -> bool {
    let (p, d) = (key(p), key(dir));
    p == d || p.starts_with(&format!("{d}\\"))
}

fn is_empty(p: &Path) -> bool {
    !p.exists() || fs::read_dir(p).is_ok_and(|mut d| d.next().is_none())
}

/// Elle yazılan veya seçilen yol. `/` ve sondaki `\` düzeltilir.
pub fn clean(text: &str) -> Result<PathBuf, String> {
    let t = text.trim().trim_matches('"').replace('/', "\\");
    let p: PathBuf = Path::new(&t).components().collect();
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(r"Klasörün tam yolunu verin (ör. D:\MCP).".into());
    }
    Ok(p)
}

fn text(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

// ---------- Tarama ----------

/// Bulunan bir Kokpit klasörü.
#[derive(Serialize, Debug)]
pub struct Root {
    pub yol: String,
    pub musteriler: Vec<String>,
    /// Şu anki klasörde olup burada olmayan müşteriler.
    pub eksik: Vec<String>,
    /// Önceki taşımadan kalan eski kopya.
    pub kopya: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub yol: String,
    /// Seçilen klasör zaten kullanılan klasör.
    pub ayni: bool,
    /// Seçilen klasör hiç kullanılamıyorsa nedeni. Kullanılabiliyorsa kök her zaman onun kendisidir; içinde alt klasör açılmaz.
    pub engel: Option<String>,
    /// Yalnızca taşımaya engel olan neden (ör. aynı adlı müşteri).
    pub tasinamaz: Option<String>,
    /// Klasörde şimdiden bulunan, müşteri olarak görünecek klasörler.
    pub klasorler: Vec<String>,
    pub bos: bool,
    /// Seçilen yerde bulunan Kokpit klasörleri: kullanıcı eskisini elle taşımış olabilir.
    pub kokler: Vec<Root>,
    pub uyari: Option<String>,
}

pub fn customers(root: &Path) -> Vec<String> {
    dirs(root, musteri::is_customer_dir)
}

fn dirs(root: &Path, keep: fn(&Path) -> bool) -> Vec<String> {
    let mut l: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().filter(|e| keep(&e.path()))
        .map(|e| e.file_name().to_string_lossy().to_string()).collect();
    l.sort_by_key(|n| n.to_lowercase());
    l
}

pub fn is_root(p: &Path) -> bool {
    guncelle::is_marked(p) && (p.join(KOKPIT).is_dir() || customers(p).iter().any(|c| p.join(c).join(".mcp.json").is_file()))
}

/// Klasörün kendisinde, bir ve iki alt düzeyinde Kokpit klasörü arar.
fn find_roots(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if is_root(dir) {
        return out.push(dir.to_path_buf()); // kökün içinde ikinci bir kök aranmaz
    }
    if depth == 0 {
        return;
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // is_dir bağlantılarda false döner; onların içine girilmez.
        if e.file_type().is_ok_and(|t| t.is_dir()) && !name.starts_with(['.', '$']) && name != "node_modules" {
            find_roots(&e.path(), depth - 1, out);
        }
    }
}

/// İlk kurulum yarıda kaldıysa (ör. internet kesildi) aynı klasörde sürdürülebilir.
fn resumable(mcp: &Path, target: &Path) -> bool {
    mcp.as_os_str().is_empty() && target.join(KOKPIT).is_dir() && !guncelle::is_marked(target)
}

fn check_target(mcp: &Path, target: &Path) -> Result<(), String> {
    if target.parent().is_none() {
        return Err("Sürücünün kendisi seçilemez; içinde bir klasör seçin.".into());
    }
    if !mcp.as_os_str().is_empty() {
        if inside(target, mcp) {
            return Err("Yeni klasör, şu anki klasörün içinde olamaz.".into());
        }
    }
    if target.is_file() {
        return Err("Bu bir dosya; klasör seçin.".into());
    }
    if is_root(target) {
        return Err("Burada zaten bir Kokpit klasörü var.".into());
    }
    if target.join(KOKPIT).exists() && !resumable(mcp, target) {
        return Err(format!("Önceki bir taşımadan kalan {} klasörü var. Onu silip yeniden deneyin.", target.join(KOKPIT).display()));
    }
    Ok(())
}

fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name()).collect()
}

/// Dolu bir klasöre taşınırken hiçbir dosyanın üzerine yazılmaz: aynı adlı öğe varsa taşınmaz.
fn check_move(mcp: &Path, target: &Path) -> Result<(), String> {
    check_target(mcp, target)?;
    let clash: Vec<_> = names(mcp).iter().filter(|n| fs::symlink_metadata(target.join(n)).is_ok()).map(|n| n.to_string_lossy().to_string()).collect();
    if clash.is_empty() { Ok(()) } else { Err(format!("Aynı adlı dosya veya klasör burada da var: {}. Üzerine yazılmaması için taşınamaz.", clash.join(", "))) }
}

fn cloud_warning(p: &Path) -> Option<String> {
    let name = p.components().filter_map(|c| c.as_os_str().to_str())
        .find_map(|c| {
            let c = c.to_lowercase();
            // Google Drive kendi sürücüsünde bu klasörlerle görünür (ör. G:\Drive'ım).
            if ["drive'ım", "my drive", "ortak drive'lar", "shared drives"].contains(&c.as_str()) {
                return Some("Google Drive");
            }
            ["OneDrive", "Dropbox", "Google Drive", "iCloudDrive"].into_iter().find(|n| c.starts_with(&n.to_lowercase()))
        })?;
    Some(format!("Bu klasör {name} ile eşitleniyor: müşteri dosyaları buluta gider ve eşitleme açık dosyaları kilitleyebilir."))
}

pub fn scan(mcp: &Path, chosen: &str) -> Result<Scan, String> {
    let dir = clean(chosen)?;
    let installed = !mcp.as_os_str().is_empty();
    let now = customers(mcp);
    let mut found = vec![];
    find_roots(&dir, 2, &mut found);
    let old_copy = installed.then(|| record(mcp)).flatten().map(|r| PathBuf::from(r.eski));
    let kokler = found.into_iter().filter(|r| !installed || !same(r, mcp)).map(|r| {
        let musteriler = customers(&r);
        let eksik = now.iter().filter(|n| !musteriler.iter().any(|m| m.to_lowercase() == n.to_lowercase())).cloned().collect();
        Root { yol: text(&r), musteriler, eksik, kopya: old_copy.as_deref().is_some_and(|o| same(o, &r)) }
    }).collect();
    let ayni = installed && same(&dir, mcp);
    Ok(Scan {
        yol: text(&dir),
        ayni,
        engel: check_target(mcp, &dir).err(),
        tasinamaz: check_move(mcp, &dir).err(),
        klasorler: customers(&dir),
        bos: is_empty(&dir),
        kokler,
        uyari: cloud_warning(&real(&dir)),
    })
}

// ---------- Dosya ağacı ----------

pub enum Kind {
    Dir,
    File(u64),
    /// Klasör bağlantısı (junction) ve gösterdiği yer.
    Link(PathBuf),
}

/// Klasör ağacı; bağlantıların içine girilmez.
fn walk(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, Kind)>) -> io::Result<()> {
    for e in fs::read_dir(root.join(rel))? {
        let e = e?;
        let (r, t) = (rel.join(e.file_name()), e.file_type()?);
        if t.is_symlink_dir() {
            let to = fs::read_link(e.path())?;
            let to = if to.is_absolute() { to } else { real(&root.join(rel).join(to)) };
            out.push((r, Kind::Link(to)));
        } else if t.is_dir() {
            out.push((r.clone(), Kind::Dir));
            walk(root, &r, out)?;
        } else {
            out.push((r, Kind::File(e.metadata()?.len())));
        }
    }
    Ok(())
}

pub fn tree(root: &Path) -> Result<Vec<(PathBuf, Kind)>, String> {
    let mut l = vec![];
    walk(root, Path::new(""), &mut l).map_err(|e| format!("{} okunamadı: {e}", root.display()))?;
    Ok(l)
}

/// `path`, `old` içindeyse aynı yerin `new` altındaki karşılığı.
pub fn moved(path: &Path, old: &str, new: &Path) -> Option<PathBuf> {
    let p = text(path);
    let p = p.strip_prefix(r"\\?\").unwrap_or(&p);
    let n = match_root(p, old)?;
    let rest = &p[n..];
    (rest.is_empty() || rest.starts_with('\\')).then(|| PathBuf::from(format!("{}{rest}", new.display())))
}

/// Klasör bağlantısını (junction) kurar; varsa yenisiyle değiştirir.
pub fn junction(link: &Path, to: &Path) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    const MOUNT_POINT: u32 = 0xA000_0003;
    if fs::symlink_metadata(link).is_ok() {
        fs::remove_dir(link)?; // yalnızca bağlantı silinir; dolu gerçek bir klasörse hata verir
    }
    fs::create_dir(link)?;
    let result = (|| {
        let wide = |s: String| s.encode_utf16().collect::<Vec<u16>>();
        let print = text(to);
        let (sub, print) = (wide(format!(r"\??\{print}")), wide(print));
        let len = |v: &[u16]| (v.len() * 2) as u16;
        let mut b: Vec<u8> = vec![];
        b.extend(MOUNT_POINT.to_le_bytes());
        b.extend((8 + len(&sub) + 2 + len(&print) + 2).to_le_bytes());
        for n in [0, 0, len(&sub), len(&sub) + 2, len(&print)] {
            b.extend(n.to_le_bytes());
        }
        for w in sub.iter().chain(&[0]).chain(&print).chain(&[0]) {
            b.extend(w.to_le_bytes());
        }
        let f = fs::OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(link)?;
        let mut done = 0u32;
        let ok = unsafe {
            DeviceIoControl(f.as_raw_handle() as _, FSCTL_SET_REPARSE_POINT, b.as_ptr().cast(), b.len() as u32, std::ptr::null_mut(), 0, &mut done, std::ptr::null_mut())
        };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    })();
    if result.is_err() {
        let _ = fs::remove_dir(link);
    }
    result
}

/// Eski kökün içini gösteren bağlantıları yeni köke çevirir; `all` ise dışarıyı gösterenler de kurulur (kopyalamada).
fn fix_links(list: &[(PathBuf, Kind)], old: &[String], new: &Path, all: bool, warn: &mut Vec<String>) {
    for (rel, kind) in list {
        let Kind::Link(to) = kind else { continue };
        let next = old.iter().find_map(|o| moved(to, o, new));
        if next.is_none() && !all {
            continue;
        }
        if let Err(e) = junction(&new.join(rel), &next.unwrap_or_else(|| to.clone())) {
            warn.push(format!("{} klasör bağlantısı kurulamadı ({e}).", rel.display()));
        }
    }
}

// ---------- Dosyalardaki yollar ----------

/// `s`, `root` ile (harf büyüklüğüne bakmadan) başlıyorsa eşleşen bölümün uzunluğu.
fn match_root(s: &str, root: &str) -> Option<usize> {
    let mut it = s.char_indices();
    for r in root.chars() {
        let (_, c) = it.next()?;
        if c != r && !c.to_lowercase().eq(r.to_lowercase()) {
            return None;
        }
    }
    Some(it.next().map_or(s.len(), |(i, _)| i))
}

/// Metindeki `old` yolunu `new` yapar. `C:\MCP2` gibi yalnızca başı benzeyen yollara dokunmaz.
fn replace_path(s: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(c) = s[i..].chars().next() {
        let hit = match_root(&s[i..], old)
            .filter(|n| s[i + n..].chars().next().is_none_or(|c| "\\/\"'`),;<>|\r\n".contains(c)))
            .filter(|_| !s[..i].chars().next_back().is_some_and(char::is_alphanumeric));
        match hit {
            Some(n) => {
                out.push_str(new);
                i += n;
            }
            None => {
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

/// Yolun dosyalarda geçen üç yazımı: JSON (`\\`), düz (`\`) ve `/`.
pub fn replace_root(s: &str, old: &str, new: &str) -> String {
    ["\\\\", "\\", "/"].iter().fold(s.to_string(), |s, sep| replace_path(&s, &old.replace('\\', sep), &new.replace('\\', sep)))
}

/// Yol yazabilen ayar dosyası mı? `name` küçük harfle.
pub fn is_text(name: &str) -> bool {
    ["json", "jsonc", "code-workspace", "md", "env", "toml", "ps1", "cmd", "bat", "yaml"].iter().any(|x| name.ends_with(&format!(".{x}")))
}

pub fn text_files(dir: &Path, deep: bool, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, Ok(t)) = (e.path(), e.file_type()) else { continue };
        let name = e.file_name().to_string_lossy().to_lowercase();
        if t.is_dir() && deep && name != "worktrees" {
            text_files(&p, true, out);
        } else if t.is_file() && is_text(&name) && e.metadata().is_ok_and(|m| m.len() < 2_000_000) {
            out.push(p);
        }
    }
}

/// Bir klasörün kendi yolunu yazabilen ayar dosyaları.
pub fn customer_files(dir: &Path) -> Vec<PathBuf> {
    let mut l = vec![];
    text_files(dir, false, &mut l);
    for sub in [".sap-adt", ".claude", ".vscode", ".codex", ".cursor"] {
        // Bağlantıyla ortak kullanılan klasör kendi yerinde ele alınır.
        if fs::symlink_metadata(dir.join(sub)).is_ok_and(|m| m.is_dir()) {
            text_files(&dir.join(sub), true, &mut l);
        }
    }
    l
}

/// Kökün yolunu yazan ayar dosyaları: kök, müşteriler ve Kokpit yedekleri (geri yüklenince de çalışsın).
fn config_files(root: &Path) -> Vec<PathBuf> {
    let mut l = vec![];
    for dir in std::iter::once(root.to_path_buf()).chain(dirs(root, musteri::is_project_dir).into_iter().map(|c| root.join(c))) {
        l.extend(customer_files(&dir));
    }
    text_files(&root.join(KOKPIT).join("yedek"), true, &mut l);
    l
}

/// Ayar dosyalarındaki eski kök yollarını yeniler; değişen dosya sayısını döner.
fn fix_files(root: &Path, old: &[String], warn: &mut Vec<String>) -> usize {
    let mut count = 0;
    for f in config_files(root) {
        let Ok(before) = fs::read_to_string(&f) else { continue }; // UTF-8 değilse ayar dosyası değildir
        let after = old.iter().fold(before.clone(), |s, o| replace_root(&s, o, &text(root)));
        if after == before {
            continue;
        }
        match dosya::write_safe(&f, &after) {
            Ok(()) => count += 1,
            Err(e) => warn.push(format!("{} içindeki yol yenilenemedi ({e}).", f.strip_prefix(root).unwrap_or(&f).display())),
        }
    }
    count
}

/// Ayarlardaki eski program yolunu (`<kök>\_kokpit\bin`) programın şimdiki yerine çevirir.
pub fn fix_program(root: &Path, program: &Path) {
    let old = text(&root.join(KOKPIT).join("bin"));
    // Ajan kiti Kokpit'i göreli yolla çağırıyordu; yeni yolda boşluk olduğu için tırnak gerekir.
    let call = format!("Bash(\\\"{}/Kokpit.exe\\\" ", text(program).replace('\\', "/"));
    for f in config_files(root) {
        let Some(before) = dosya::read_text(&f).filter(|t| t.contains(KOKPIT)) else { continue };
        let after = replace_root(&before, &old, &text(program)).replace("Bash(../_kokpit/bin/Kokpit.exe ", &call);
        if after != before {
            let _ = dosya::write_safe(&f, &after); // yazılamayan dosya sonraki açılışta yeniden denenir
        }
    }
}

/// Eski program dosyalarını hâlâ gösteren müşteriler.
pub fn program_users(root: &Path) -> Vec<String> {
    customers(root).into_iter().filter(|c| {
        fs::read_to_string(root.join(c).join(".mcp.json")).is_ok_and(|t| t.replace("\\\\", "\\").replace('/', "\\").contains(r"_kokpit\bin\"))
    }).collect()
}

/// Müşteri bağlantılarının gösterdiği, artık var olmayan kökler: klasör Kokpit dışında taşınmış.
pub fn stale(root: &Path) -> Vec<String> {
    fn strings(v: &Value, f: &mut impl FnMut(&str)) {
        match v {
            Value::String(s) => f(s),
            Value::Array(l) => l.iter().for_each(|x| strings(x, f)),
            Value::Object(m) => m.values().for_each(|x| strings(x, f)),
            _ => {}
        }
    }
    let mut out: Vec<String> = vec![];
    for c in customers(root) {
        let Some(v) = dosya::read_text(&root.join(&c).join(".mcp.json")).and_then(|t| dosya::parse_jsonc(&t)) else { continue };
        strings(&v["mcpServers"], &mut |s| {
            let s = s.replace('/', "\\");
            // Kökü gösteren yollar: müşterinin kendi dosyaları ve (1.7 ve öncesinde) kökteki program.
            let own = [r"\.sap-adt\", r"\tools\vsp\"].iter().find_map(|t| s.find(&format!(r"\{c}{t}"))).map(|i| (&s[..i], c.as_str()));
            let Some((p, inner)) = own.or_else(|| s.find(r"\_kokpit\bin\").map(|i| (&s[..i], KOKPIT))) else { return };
            if Path::new(p).is_absolute() && !Path::new(p).join(inner).is_dir() && !out.iter().any(|o| o.eq_ignore_ascii_case(p)) {
                out.push(p.to_string());
            }
        });
    }
    out
}

/// Eski yolları gösteren dosya ve bağlantıları bu köke göre yeniler; yenilenen dosya sayısı ve uyarılar.
fn repair_from(root: &Path, old: &[String]) -> Result<(usize, Vec<String>), String> {
    let mut warn = vec![];
    let n = fix_files(root, old, &mut warn);
    if n > 0 {
        fix_links(&tree(root)?, old, root, false, &mut warn);
    }
    Ok((n, warn))
}

pub fn repair(root: &Path) -> Result<(usize, Vec<String>), String> {
    repair_from(root, &stale(root))
}

// ---------- Taşıma ----------

/// Yeni kökteki `_kokpit\tasima.json`: geride kalan eski klasör ve yenilenemeyenler.
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Record {
    pub eski: String,
    #[serde(default)]
    pub uyarilar: Vec<String>,
}

pub fn record(mcp: &Path) -> Option<Record> {
    serde_json::from_str(&dosya::read_text(&mcp.join(KOKPIT).join(RECORD))?).ok()
}

pub fn forget(mcp: &Path) -> Result<(), String> {
    fs::remove_file(mcp.join(KOKPIT).join(RECORD)).map_err(|e| format!("Kayıt silinemedi: {e}"))
}

/// Taşımadan kalan eski klasörü Geri Dönüşüm Kutusu'na gönderir.
pub fn remove_old(mcp: &Path, trash: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let old = PathBuf::from(record(mcp).ok_or("Silinecek eski klasör yok.")?.eski);
    // Eski klasör yeninin içinde olabilir (kök bir üst klasöre alınmıştır); tersi silinemez.
    if !old.is_absolute() || old.parent().is_none() || inside(mcp, &old) {
        return Err("Şu anki klasör eski klasörün içinde; silinmedi.".into());
    }
    if old.is_dir() {
        if !old.join(KOKPIT).is_dir() {
            return Err(format!("{} artık bir Kokpit klasörü değil; silinmedi.", old.display()));
        }
        // Bağlantılar önce kaldırılır: gösterdikleri klasörün içeriği silinmesin.
        for (rel, kind) in tree(&old)? {
            if matches!(kind, Kind::Link(_)) {
                fs::remove_dir(old.join(&rel)).map_err(|e| format!("{} bağlantısı kaldırılamadı: {e}", rel.display()))?;
            }
        }
        trash(&old)?;
        if old.exists() {
            return Err("Klasör silinemedi.".into());
        }
    }
    forget(mcp)
}

fn in_use(name: &str) -> String {
    format!("{name} şu anda kullanımda. Bütün müşterilerin VS Code pencerelerini, Claude oturumlarını ve bu klasörü gösteren pencereleri kapatıp yeniden deneyin. Hiçbir şey taşınmadı.")
}

fn free_space(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

pub fn size_text(n: u64) -> String {
    if n >= 1 << 30 { format!("{:.1} GB", n as f64 / f64::from(1 << 30)).replace('.', ",") } else { format!("{} MB", (n >> 20).max(1)) }
}

/// Klasörü kopyalar; bağlantıların içine girmez, işaret dosyasını atlar.
fn robocopy(from: &Path, to: &Path) -> Result<(), String> {
    let out = Command::new("robocopy.exe").arg(from).arg(to)
        .args(["/E", "/COPY:DAT", "/DCOPY:DAT", "/XJD", "/R:1", "/W:1", "/MT:16", "/NFL", "/NDL", "/NJH", "/NJS", "/NP", "/XF"])
        .args(MARKERS.map(|m| from.join(m))).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| format!("Kopyalama başlatılamadı: {e}"))?;
    // 8 ve üstü: en az bir dosya kopyalanamadı.
    if out.status.code().is_some_and(|c| (0..8).contains(&c)) { Ok(()) } else { Err("Bazı dosyalar kopyalanamadı; açık dosya kalmış olabilir. Eski klasör olduğu gibi duruyor.".into()) }
}

/// Kaynaktaki her dosya hedefte aynı boyutta mı? Kokpit'in kendi dosyaları bu sırada değişebilir; onlarda varlık yeter.
fn verify(list: &[(PathBuf, Kind)], prefix: &Path, to: &Path) -> Result<(), String> {
    for (rel, kind) in list {
        let ok = match kind {
            Kind::Link(_) => true,
            _ if MARKERS.iter().any(|m| rel == Path::new(m)) => true,
            Kind::Dir => to.join(rel).is_dir(),
            Kind::File(n) => fs::metadata(to.join(rel)).is_ok_and(|m| m.is_file() && (m.len() == *n || prefix.join(rel).starts_with(KOKPIT))),
        };
        if !ok {
            return Err(format!("{} kopyası doğrulanamadı. Eski klasör olduğu gibi duruyor.", prefix.join(rel).display()));
        }
    }
    Ok(())
}

/// Aynı sürücüde ad değiştirmek yeter. Bir öğe bile taşınamazsa hepsi geri konur.
fn move_by_rename(mcp: &Path, target: &Path) -> Result<(), String> {
    let from = mcp.join(KOKPIT);
    robocopy(&from, &target.join(KOKPIT))?; // taşıma yarıda kalırsa ayarlar eski yerinde bulunsun
    verify(&tree(&from)?, Path::new(KOKPIT), &target.join(KOKPIT))?;
    let mut names: Vec<_> = fs::read_dir(mcp).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name()).filter(|n| n != KOKPIT).collect();
    names.sort_by_key(|n| MARKERS.iter().any(|m| n == m)); // işaret dosyaları en son
    for (i, n) in names.iter().enumerate() {
        if fs::rename(mcp.join(n), target.join(n)).is_err() {
            let stuck: Vec<_> = names[..i].iter().rev().filter(|d| fs::rename(target.join(d), mcp.join(d)).is_err())
                .map(|d| d.to_string_lossy().to_string()).collect();
            return Err(if stuck.is_empty() { in_use(&n.to_string_lossy()) } else {
                format!("{} kullanımda olduğu için taşıma durdu; {} ise geri konamadı ve {} içinde kaldı.", n.to_string_lossy(), stuck.join(", "), target.display())
            });
        }
    }
    Ok(())
}

/// Kopyaya yer var mı? Toplam boyutu döner.
pub fn check_space(target: &Path, list: &[(PathBuf, Kind)]) -> Result<u64, String> {
    let total: u64 = list.iter().map(|(_, k)| if let Kind::File(n) = k { *n } else { 0 }).sum();
    match free_space(target).filter(|f| *f < total + (200 << 20)) {
        Some(free) => Err(format!("Yeni sürücüde yer yetmiyor: {} gerekli, {} boş.", size_text(total), size_text(free))),
        None => Ok(total),
    }
}

/// Klasörü işaret dosyalarıyla birlikte kopyalar ve doğrular; klasör bağlantılarını çağıran kurar.
pub fn copy_all(from: &Path, to: &Path, list: &[(PathBuf, Kind)]) -> Result<(), String> {
    robocopy(from, to)?;
    for m in MARKERS.iter().filter(|m| from.join(m).is_file()) {
        fs::copy(from.join(m), to.join(m)).map_err(|e| format!("{m} kopyalanamadı: {e}"))?;
    }
    verify(list, Path::new(""), to)
}

/// Başka sürücüye kopyalar ve doğrular; eski klasör olduğu gibi kalır.
fn move_by_copy(mcp: &Path, target: &Path, list: &[(PathBuf, Kind)], say: Say) -> Result<(), String> {
    // Açık klasörün adı değişmez: kopyalanırken müşteride çalışılmasın.
    for n in dirs(mcp, musteri::is_project_dir) {
        let (dir, probe) = (mcp.join(&n), mcp.join(format!(".{n}.kokpit-deneme")));
        fs::rename(&dir, &probe).map_err(|_| in_use(&n))?;
        fs::rename(&probe, &dir).map_err(|e| format!("Klasörün adı {} olarak kaldı: {e}", probe.display()))?;
    }
    let total = check_space(target, list)?;
    say(&format!("Kopyalanıyor ({})…", size_text(total)));
    robocopy(mcp, target)?;
    say("Kopya doğrulanıyor…");
    verify(list, Path::new(""), target)
}

fn same_volume(mcp: &Path, target: &Path) -> bool {
    let (a, b) = (mcp.join(KOKPIT).join(".tasima-deneme"), target.join(".tasima-deneme"));
    let ok = fs::write(&a, "").and_then(|_| fs::rename(&a, &b)).is_ok();
    let _ = fs::remove_file(if ok { b } else { a });
    ok
}

fn move_with(mcp: &Path, target: &Path, rename: impl Fn(&Path, &Path) -> bool, say: Say) -> Result<(), String> {
    check_move(mcp, target)?;
    if !is_root(mcp) || !mcp.join(KOKPIT).is_dir() {
        return Err("Şu anki klasör bulunamadı; elle taşıdıysanız yeni yerini seçip bağlanın.".into());
    }
    say("Klasör okunuyor…");
    let (list, mut warn) = (tree(mcp)?, vec![]);
    let existed = target.exists();
    fs::create_dir_all(target).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    let by_rename = rename(mcp, target);
    if !by_rename && inside(mcp, target) {
        return Err("Şu anki klasör seçilen klasörün içinde ama farklı bir sürücüde; taşınamaz.".into());
    }
    let ours = names(mcp);
    say("Taşınıyor…");
    let result = if by_rename { move_by_rename(mcp, target) } else { move_by_copy(mcp, target, &list, say) };
    if let Err(e) = result {
        // Yalnızca bizim koyduklarımız kaldırılır (aynı adlı öğe olmadığı başta denetlendi).
        // Ad değiştirerek taşımada kopya olan tek şey _kokpit'tir; geri konamayan bir öğe asla silinmez.
        for n in ours.iter().filter(|n| !by_rename || *n == KOKPIT) {
            let p = target.join(n);
            let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        }
        if !existed {
            let _ = fs::remove_dir(target); // yalnızca boşsa silinir
        }
        return Err(e);
    }
    say("Yollar yenileniyor…");
    let old = [text(mcp)];
    fix_links(&list, &old, target, !by_rename, &mut warn);
    fix_files(target, &old, &mut warn);
    let rec = serde_json::to_string_pretty(&Record { eski: text(mcp), uyarilar: warn }).map_err(|e| e.to_string())?;
    // Kayıt yazılamazsa yalnızca "eski klasörü sil" önerisi çıkmaz; taşıma geçerlidir.
    let _ = dosya::write_safe(&target.join(KOKPIT).join(RECORD), &rec);
    if !by_rename {
        for m in MARKERS.iter().filter(|m| mcp.join(m).is_file()) {
            fs::copy(mcp.join(m), target.join(m)).map_err(|e| format!("{m} kopyalanamadı: {e}"))?;
        }
    }
    Ok(())
}

/// Kökü yeni yere taşır ve yeni kökü döner.
pub fn relocate(mcp: &Path, target: &str, say: Say) -> Result<PathBuf, String> {
    let target = clean(target)?;
    move_with(mcp, &target, same_volume, say)?;
    Ok(target)
}

/// 1.7 ve öncesinde programın yeri.
pub fn exe_of(root: &Path) -> PathBuf {
    root.join(KOKPIT).join("bin").join("Kokpit.exe")
}

// ---------- Bağlanma ve sıfırdan kurulum ----------

/// Var olan bir Kokpit klasörüne geçiş. Klasör elle taşındıysa içindeki eski yollar da yenilenir.
pub fn connect(mcp: &Path, target: &str) -> Result<PathBuf, String> {
    let target = clean(target)?;
    if !is_root(&target) {
        return Err("Bu klasörde Kokpit kurulumu bulunamadı.".into());
    }
    guncelle::setup(&target)?;
    let mut old = stale(&target);
    if !mcp.as_os_str().is_empty() && !same(mcp, &target) {
        old.push(text(mcp));
    }
    repair_from(&target, &old)?;
    Ok(target)
}

/// Klasörü proje klasörü yapar; içinde duranlara dokunulmaz.
pub fn fresh(mcp: &Path, target: &str) -> Result<PathBuf, String> {
    let target = clean(target)?;
    check_target(mcp, &target)?;
    guncelle::setup(&target)?;
    Ok(target)
}

/// Geride kalan eski klasör, uyarılar ve bozuk yollar; Ayarlar'da gösterilir.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub eski: Option<String>,
    pub uyarilar: Vec<String>,
    /// Klasör Kokpit dışında taşınmış: bağlantıların gösterdiği eski yerler.
    pub bozuk: Vec<String>,
    /// Önceki sürümün `_kokpit` içinde kalan program dosyaları silinebilir.
    pub eski_program: bool,
}

pub fn state(mcp: &Path) -> State {
    let r = record(mcp).unwrap_or_default();
    State { eski: Some(r.eski).filter(|e| !e.is_empty() && Path::new(e).is_dir()), uyarilar: r.uyarilar, bozuk: stale(mcp), eski_program: kurulum::has_leftovers(mcp) }
}

/// Eski klasörü siler (Geri Dönüşüm Kutusu).
pub fn recycle_old(mcp: &Path) -> Result<(), String> {
    let _ = musteri::scan(mcp); // yeni kök okunamıyorsa eskisine dokunmadan önce fark edilsin
    if !is_root(mcp) {
        return Err("Yeni klasör okunamadı; eski klasör silinmedi.".into());
    }
    remove_old(mcp, duzenle::recycle)
}

/// Windows'un klasör seçme penceresi. Vazgeçilirse None.
pub fn pick(owner: isize, start: &str, title: &str) -> Result<Option<String>, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    let show = || -> windows::core::Result<Option<String>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            d.SetTitle(&HSTRING::from(title))?;
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None) {
                let _ = d.SetFolder(&item);
            }
            match d.Show(Some(HWND(owner as _))) {
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                r => r?,
            }
            let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as _));
            Ok(Some(path).filter(|p| !p.is_empty()))
        }
    };
    // Pencere kendi iş parçacığında açılır; COM orada kurulur.
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let r = show();
            CoUninitialize();
            r
        })
        .join()
        .map_err(|_| "Klasör penceresi açılamadı.".to_string())?
        .map_err(|e| format!("Klasör penceresi açılamadı: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn yaz(p: PathBuf, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn oku(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap()
    }

    /// İki müşterili kök: A'nın içinde ortak klasöre bağlantı var.
    fn kok(d: &Path) -> PathBuf {
        let k = d.join("Eski Yer");
        let j = text(&k).replace('\\', "\\\\");
        for f in ["Kokpit.exe", "vsp-baslat.exe"] {
            yaz(k.join("_kokpit").join("bin").join(f), f);
        }
        yaz(k.join("_kokpit/tools/vsp/vsp.exe"), "vsp");
        yaz(k.join("_kokpit/yedek/A/20260101-100000-.mcp.json"), &format!(r#"{{"x":"{j}\\A"}}"#));
        guncelle::write_rules(&k).unwrap();
        for m in ["A", "Müşteri İ"] {
            yaz(k.join(m).join(".mcp.json"), &format!(r#"{{"mcpServers":{{"S":{{"command":"{j}\\_kokpit\\bin\\vsp-baslat.exe","args":["--sap-adt","{m}","{j}\\{m}\\.sap-adt\\config.json","{j}2\\x"]}}}}}}"#));
            yaz(k.join(m).join(".sap-adt/config.json"), &format!(r#"{{"caFile":"{}/{m}/ca.pem"}}"#, text(&k).replace('\\', "/")));
            yaz(k.join(m).join("webapp/a.js"), &format!("// {}", k.display()));
        }
        yaz(k.join("_ortak/kural.md"), "ortak");
        junction(&k.join("A").join("ortak"), &k.join("_ortak")).unwrap();
        k
    }

    fn denetle(eski: &Path, yeni: &Path) {
        let j = text(yeni).replace('\\', "\\\\");
        for m in ["A", "Müşteri İ"] {
            let t = oku(yeni.join(m).join(".mcp.json"));
            let v: Value = serde_json::from_str(&t).unwrap();
            assert_eq!(v["mcpServers"]["S"]["command"], text(&exe_of(yeni).with_file_name("vsp-baslat.exe")));
            assert!(t.contains(&format!(r#""{j}\\{m}\\.sap-adt\\config.json""#)), "{t}");
            assert!(t.contains(&format!("{}2", text(eski).replace('\\', "\\\\"))), "benzer adlı klasöre dokunulmaz: {t}");
            assert!(oku(yeni.join(m).join(".sap-adt/config.json")).contains(&format!("{}/{m}/ca.pem", text(yeni).replace('\\', "/"))));
            assert!(oku(yeni.join(m).join("webapp/a.js")).contains(&text(eski)), "proje koduna dokunulmaz");
        }
        assert!(oku(yeni.join("_kokpit/yedek/A/20260101-100000-.mcp.json")).contains(&j));
        assert_eq!(fs::read_link(yeni.join("A/ortak")).unwrap(), yeni.join("_ortak"));
        assert_eq!(oku(yeni.join("A/ortak/kural.md")), "ortak");
        assert!(is_root(yeni) && stale(yeni).is_empty());
        assert_eq!(record(yeni).unwrap().eski, text(eski));
        assert!(record(yeni).unwrap().uyarilar.is_empty());
    }

    #[test]
    fn ayni_surucude_tasir_ve_eskiyi_cope_birakir() {
        let d = Gecici::new("tasi");
        let (eski, yeni) = (kok(&d.0), d.0.join("Yeni").join("MCP"));
        assert!(same_volume(&eski, &d.0));
        move_with(&eski, &yeni, same_volume, &|_| {}).unwrap();
        denetle(&eski, &yeni);
        assert_eq!(fs::read_dir(&eski).unwrap().count(), 1, "yalnızca _kokpit kalır");
        assert_eq!(state(&yeni).eski, Some(text(&eski)));
        remove_old(&yeni, |p| fs::remove_dir_all(p).map_err(|e| e.to_string())).unwrap();
        assert!(!eski.exists() && record(&yeni).is_none() && yeni.join("_ortak/kural.md").exists());
        assert!(remove_old(&yeni, |_| panic!()).is_err());
    }

    #[test]
    fn baska_surucuye_kopyalar_eski_oldugu_gibi_kalir() {
        let d = Gecici::new("tasi-kopya");
        let (eski, yeni, dis) = (kok(&d.0), d.0.join("Yeni"), d.0.join("Dış"));
        yaz(dis.join("x.txt"), "dış");
        junction(&eski.join("A").join("dis"), &dis).unwrap();
        let once = oku(eski.join("A/.mcp.json"));
        fs::create_dir(&yeni).unwrap();
        move_with(&eski, &yeni, |_, _| false, &|_| {}).unwrap();
        denetle(&eski, &yeni);
        assert_eq!(fs::read_link(yeni.join("A/dis")).unwrap(), dis);
        assert!(is_root(&eski) && oku(eski.join("A/.mcp.json")) == once);
        // Eski kopya silinirken bağlantının gösterdiği klasöre dokunulmaz.
        remove_old(&yeni, |p| fs::remove_dir_all(p).map_err(|e| e.to_string())).unwrap();
        assert!(!eski.exists() && dis.join("x.txt").exists());
    }

    #[test]
    fn acik_dosya_varsa_her_sey_geri_konur() {
        for ayni in [true, false] {
            let d = Gecici::new("tasi-acik");
            let (eski, yeni) = (kok(&d.0), d.0.join("Yeni"));
            let kilit = fs::OpenOptions::new().read(true).share_mode(0).open(eski.join("Müşteri İ/webapp/a.js")).unwrap();
            let e = move_with(&eski, &yeni, |_, _| ayni, &|_| {}).unwrap_err();
            assert!(e.contains("Müşteri İ şu anda kullanımda"), "{e}");
            drop(kilit);
            assert!(is_root(&eski) && !yeni.exists());
            assert_eq!(customers(&eski), ["A", "Müşteri İ"]);
            assert_eq!(oku(eski.join("A/ortak/kural.md")), "ortak");
            assert!(stale(&eski).is_empty());
        }
    }

    #[test]
    fn uygun_olmayan_hedefler() {
        let d = Gecici::new("tasi-hedef");
        let k = kok(&d.0);
        let e = |p: &Path| check_target(&k, p).unwrap_err();
        assert!(e(&k.join("alt")).contains("içinde olamaz"));
        assert!(e(&k).contains("içinde olamaz"));
        assert!(e(Path::new("C:\\")).contains("Sürücünün kendisi"));
        yaz(d.0.join("dolu/a/.mcp.json"), "{}");
        yaz(d.0.join("dolu/node_modules/x"), "");
        yaz(d.0.join("dolu/.gitignore"), "");
        assert!(check_target(&k, &d.0.join("dolu")).is_ok());
        let s = scan(&k, &text(&d.0.join("dolu"))).unwrap();
        assert!(s.engel.is_none() && !s.bos && s.tasinamaz.unwrap().contains(": A."));
        assert_eq!(s.klasorler, ["a"]);
        assert!(e(&d.0.join("dolu/.gitignore")).contains("dosya"));
        yaz(d.0.join("yarim/_kokpit/x"), "");
        assert!(e(&d.0.join("yarim")).contains("nceki bir taşımadan"));
        let s = scan(Path::new(""), &text(&d.0.join("yarim"))).unwrap();
        assert!(s.engel.is_none(), "yarım kalan ilk kurulum sürer");
        for kotu in ["", "MCP", r"C:MCP", r"C:\a\..\b"] {
            assert!(clean(kotu).is_err(), "{kotu}");
        }
        assert_eq!(clean("\"C:/a/b/\"").unwrap(), Path::new(r"C:\a\b"));
    }

    #[test]
    fn tarama_elle_tasinan_klasoru_bulur() {
        let d = Gecici::new("tasi-tara");
        let k = kok(&d.0);
        let s = scan(&k, &text(&d.0.join("yok"))).unwrap();
        assert!(s.engel.is_none() && s.tasinamaz.is_none() && s.bos && s.kokler.is_empty() && !s.ayni);
        assert!(scan(&k, &text(&k)).unwrap().ayni);

        // Bir müşterisi eksik kopya, seçilen klasörün iki altında.
        let p = d.0.join("Projeler");
        let b = p.join("SAP").join("MCP");
        yaz(b.join("GENEL_KURALLAR.md"), ""); // önceki sürümün işareti
        yaz(b.join("a").join(".mcp.json"), "{}");
        let s = scan(&k, &text(&p)).unwrap();
        assert_eq!((s.kokler.len(), s.kokler[0].yol.clone()), (1, text(&b)));
        assert_eq!(s.kokler[0].eksik, ["Müşteri İ"]);
        assert!(s.engel.is_none() && s.klasorler.is_empty());
        let s = scan(&k, &text(&b)).unwrap();
        assert!(s.engel.is_some() && s.kokler.len() == 1);
        assert!(cloud_warning(Path::new(r"C:\Users\x\OneDrive - Firma\MCP")).unwrap().contains("OneDrive"));
        assert!(cloud_warning(Path::new(r"G:\Drive'ım\MCP")).unwrap().contains("Google Drive"));
        assert!(cloud_warning(Path::new(r"C:\MCP")).is_none());
    }

    #[test]
    fn elle_tasinan_klasorun_yollari_duzelir() {
        let d = Gecici::new("tasi-elle");
        let (eski, yeni) = (kok(&d.0), d.0.join("Elle"));
        assert!(stale(&eski).is_empty());
        fs::rename(&eski, &yeni).unwrap();
        assert_eq!(state(&yeni).bozuk, [text(&eski)]);
        assert_eq!(connect(Path::new(""), &text(&yeni)).unwrap(), yeni);
        assert!(stale(&yeni).is_empty() && oku(yeni.join("A/ortak/kural.md")) == "ortak");
        assert_eq!(repair(&yeni).unwrap().0, 0);
        assert!(connect(&yeni, &text(&d.0.join("yok"))).is_err());
        // Program kökün dışındayken de taşınmış klasör, müşterinin kendi yollarından anlaşılır.
        fix_program(&yeni, Path::new(r"C:\Program Files\SAP Kokpit"));
        assert!(stale(&yeni).is_empty() && program_users(&yeni).is_empty());
        let son = d.0.join("Son");
        fs::rename(&yeni, &son).unwrap();
        assert_eq!(stale(&son), [text(&yeni)]);
        repair(&son).unwrap();
        assert!(stale(&son).is_empty());
    }

    #[test]
    fn sifirdan_kurulum_eskisine_dokunmaz() {
        let d = Gecici::new("tasi-sifir");
        let (eski, yeni) = (kok(&d.0), d.0.join("Temiz"));
        assert_eq!(fresh(&eski, &text(&yeni)).unwrap(), yeni);
        assert!(is_root(&yeni) && customers(&yeni).is_empty() && yeni.join("CLAUDE.md").is_file());
        assert!(yeni.join("_kokpit").is_dir() && !yeni.join("_kokpit/bin").exists(), "program proje klasörüne konmaz");
        assert_eq!(customers(&eski).len(), 2);
        assert!(fresh(&eski, &text(&yeni)).unwrap_err().contains("zaten bir Kokpit"));
    }

    #[test]
    fn dolu_klasor_oldugu_gibi_kok_olur() {
        let d = Gecici::new("tasi-dolu");
        // Şu anki kök, seçilen klasörün içinde bile olabilir.
        let p = d.0.join("Projeler");
        fs::create_dir(&p).unwrap();
        let ic = kok(&p);
        yaz(p.join("x").join(".mcp.json"), "{}");
        yaz(p.join("CLAUDE.md"), "benim kuralım");
        let once = customers(&p);
        assert_eq!(once, ["x"], "iç içe Kokpit klasörü müşteri sayılmaz");
        assert_eq!(fresh(&ic, &text(&p)).unwrap(), p);
        assert_eq!((oku(p.join("CLAUDE.md")), customers(&p)), ("benim kuralım".into(), once));
        assert!(is_root(&ic) && customers(&ic).len() == 2);
    }

    #[test]
    fn dolu_ust_klasore_tasir() {
        let d = Gecici::new("tasi-ust");
        let p = d.0.join("Projeler");
        fs::create_dir(&p).unwrap();
        let ic = kok(&p);
        yaz(p.join("x").join("y"), "1");
        // Açık dosya: seçilen klasörde duranlara dokunulmadan geri alınır.
        let kilit = fs::OpenOptions::new().read(true).share_mode(0).open(ic.join("Müşteri İ/webapp/a.js")).unwrap();
        assert!(move_with(&ic, &p, same_volume, &|_| {}).is_err());
        drop(kilit);
        assert_eq!((names(&p).len(), oku(p.join("x/y"))), (2, "1".into()));
        move_with(&ic, &p, same_volume, &|_| {}).unwrap();
        denetle(&ic, &p);
        assert_eq!(customers(&p), ["A", "Müşteri İ"]);
        remove_old(&p, |p| fs::remove_dir_all(p).map_err(|e| e.to_string())).unwrap();
        assert!(!ic.exists() && customers(&p).len() == 2 && p.join("x/y").is_file());
    }

    #[test]
    fn dolu_klasore_kopyalama_yarim_kalirsa_oradakiler_kalir() {
        let d = Gecici::new("tasi-dolu-kopya");
        let (k, p) = (kok(&d.0), d.0.join("Dolu"));
        yaz(p.join("x").join("y"), "1");
        let kilit = fs::OpenOptions::new().read(true).share_mode(0).open(k.join("_ortak/kural.md")).unwrap();
        assert!(move_with(&k, &p, |_, _| false, &|_| {}).is_err());
        drop(kilit);
        assert_eq!((names(&p).len(), oku(p.join("x/y"))), (1, "1".into()));
        move_with(&k, &p, |_, _| false, &|_| {}).unwrap();
        denetle(&k, &p);
        assert_eq!(oku(p.join("x/y")), "1");
    }

    #[test]
    fn yol_degisimi_sinirlari_bilir() {
        let r = |s: &str| replace_root(s, r"C:\MCP", r"D:\Yeni Yer");
        assert_eq!(r(r#""c:\\mcp\\A" C:/MCP/B `C:\MCP` C:\MCP2\x C:\MCP yeni"#), r#""D:\\Yeni Yer\\A" D:/Yeni Yer/B `D:\Yeni Yer` C:\MCP2\x C:\MCP yeni"#);
        assert_eq!(replace_root(r"C:\Müşteri İ\x", r"c:\müşteri İ", r"D:\y"), r"D:\y\x");
    }
}
