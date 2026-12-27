//! Kokpit'in çalışması için bilgisayarda bulunması gereken programlar ve VS Code eklentileri.
//! Programlar Windows'un paket yöneticisiyle (winget), eklentiler VS Code'un kendi komutuyla kurulur.

use crate::{adt, islem, kullanim};
use serde::Serialize;
use serde_json::Value;
use std::env;
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LIMIT: Duration = Duration::from_secs(30 * 60);
/// Windows aynı anda tek kurulum yapar.
static RUNNING: Mutex<()> = Mutex::new(());

enum Source {
    Winget(&'static str),
    Extension(&'static str),
}

struct Item {
    kod: &'static str,
    ad: &'static str,
    source: Source,
    adres: &'static str,
}

/// Kurulum sırası: eklentiler VS Code'dan sonra gelir.
const ITEMS: [Item; 5] = [
    Item { kod: "vscode", ad: "VS Code", source: Source::Winget("Microsoft.VisualStudioCode"), adres: "https://code.visualstudio.com/" },
    Item { kod: "node", ad: "Node.js", source: Source::Winget("OpenJS.NodeJS.LTS"), adres: "https://nodejs.org/" },
    Item { kod: "claude", ad: "Claude Code", source: Source::Winget("Anthropic.ClaudeCode"), adres: "https://claude.com/claude-code" },
    Item { kod: "claude-eklenti", ad: "Claude Code (VS Code)", source: Source::Extension("anthropic.claude-code"), adres: "https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code" },
    Item { kod: CLOUD_ONLY, ad: "ABAP Development Tools (VS Code)", source: Source::Extension("SAPSE.adt-vscode"), adres: "https://marketplace.visualstudio.com/items?itemName=SAPSE.adt-vscode" },
];
/// Yalnızca Public Cloud müşterisi varsa gerekir.
const CLOUD_ONLY: &str = "adt-eklenti";

#[derive(Serialize)]
pub struct Tool {
    pub kod: &'static str,
    pub ad: &'static str,
    /// "var" | "yok" | "eski"
    pub durum: &'static str,
    /// Bilinmiyorsa boş.
    pub surum: String,
}

pub fn list(cloud: bool) -> Vec<Tool> {
    refresh_path();
    ITEMS.iter().filter(|i| cloud || i.kod != CLOUD_ONLY).map(tool).collect()
}

pub fn page(kod: &str) -> Option<&'static str> {
    ITEMS.iter().find(|i| i.kod == kod).map(|i| i.adres)
}

fn tool(i: &Item) -> Tool {
    let (durum, surum) = match (&i.source, i.kod) {
        (Source::Extension(id), _) => extension(id).map_or(("yok", String::new()), |v| ("var", v)),
        (_, "vscode") => (if islem::vscode_exe().is_some() { "var" } else { "yok" }, String::new()),
        (_, "node") => match adt::node_version() {
            Some(v) => (if adt::node_ok(&v) { "var" } else { "eski" }, v.trim_start_matches('v').to_string()),
            None => ("yok", String::new()),
        },
        _ => (if kullanim::claude_cli().is_some() { "var" } else { "yok" }, String::new()),
    };
    Tool { kod: i.kod, ad: i.ad, durum, surum }
}

/// Eksik olanı kurar, eski olanı yükseltir. Yeterli olana dokunmaz.
pub fn install(kod: &str) -> Result<(), String> {
    let i = ITEMS.iter().find(|i| i.kod == kod).ok_or("Bilinmeyen bileşen.")?;
    let _tek = RUNNING.try_lock().map_err(|_| "Başka bir kurulum sürüyor; bitince yeniden deneyin.")?;
    refresh_path();
    if tool(i).durum == "var" {
        return Ok(());
    }
    let code = match i.source {
        Source::Winget(id) => run(Command::new(winget()).args(winget_args(id)))
            .map_err(|e| if e.is_empty() { "Windows'un paket yöneticisi (winget) bulunamadı. Microsoft Store'dan \"Uygulama Yükleyicisi\" kurulabilir.".into() } else { e })?,
        Source::Extension(id) => {
            let cmd = islem::vscode_exe().and_then(|e| Some(e.parent()?.join("bin").join("code.cmd"))).filter(|p| p.is_file())
                .ok_or("Önce VS Code kurulmalı.")?;
            run(Command::new(cmd).args(["--install-extension", id]))?
        }
    };
    refresh_path();
    // Çıkış kodu tek başına yetmez: winget kurulu programda da hata döner.
    match tool(i).durum {
        "var" => Ok(()),
        _ if code != 0 => Err(match i.source {
            Source::Winget(_) => winget_error(code),
            Source::Extension(_) => format!("VS Code eklentiyi kuramadı (kod {code}). İnternet veya şirket politikası engelliyor olabilir."),
        }),
        "eski" => Err("Kurulum bitti ama bilgisayar hâlâ eski sürümü kullanıyor. Başka bir araçla kurulmuş olabilir; onu elle yükseltin.".into()),
        _ => Err("Kurulum bitti ama program bulunamadı. Bilgisayarı yeniden başlatıp yeniden deneyin.".into()),
    }
}

fn winget_args(id: &str) -> Vec<&str> {
    let mut v = vec!["install", "--id", id, "--exact", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"];
    // Kullanıcıya özel VS Code yönetici izni istemez ve kendini günceller.
    if id == "Microsoft.VisualStudioCode" {
        v.extend(["--scope", "user"]);
    }
    v
}

fn winget() -> PathBuf {
    let p = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Microsoft").join("WindowsApps").join("winget.exe");
    // Uygulama takma adıdır; `exists` onu izleyemez.
    if p.symlink_metadata().is_ok() { p } else { "winget".into() }
}

fn winget_error(code: i32) -> String {
    match code as u32 {
        0x8A15_010C => "Kurulum iptal edildi veya Windows izni verilmedi.".into(),
        0x8A15_0107 => "İnternet bağlantısı yok.".into(),
        0x8A15_010F | 0x8A15_003A => "Şirket politikası kurulumu engelliyor; BT ekibinize başvurun.".into(),
        0x8A15_0109 | 0x8A15_010A => "Kurulumun bitmesi için bilgisayarı yeniden başlatın.".into(),
        c => format!("Kurulamadı (winget kodu 0x{c:08X}). İnternet veya şirket politikası engelliyor olabilir."),
    }
}

/// Komutu çalıştırıp çıkış kodunu verir. Program yoksa hata metni boştur.
fn run(cmd: &mut Command) -> Result<i32, String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { String::new() } else { format!("Başlatılamadı: {e}") })?;
    let start = Instant::now();
    loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(s.code().unwrap_or(-1));
        }
        if start.elapsed() > LIMIT {
            let _ = child.kill();
            return Err("Kurulum 30 dakikada bitmedi ve durduruldu.".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Kurulu eklentinin sürümü. Silinen eklentinin klasörü kalabildiği için VS Code'un listesine bakılır.
fn extension(id: &str) -> Option<String> {
    let p = PathBuf::from(env::var_os("USERPROFILE")?).join(".vscode").join("extensions").join("extensions.json");
    extension_in(&crate::dosya::read_text(&p)?, id)
}

fn extension_in(text: &str, id: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    v.as_array()?.iter().find(|e| e["identifier"]["id"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(id)))
        .map(|e| e["version"].as_str().unwrap_or("").to_string())
}

/// Kokpit açıkken kurulan programlar bulunabilsin: kayıt defterindeki PATH'in yeni klasörleri eklenir.
/// Kokpit'ten açılan Claude ve VS Code da bu PATH'i alır.
fn refresh_path() {
    let old = env::var_os("PATH").unwrap_or_default();
    let mut found: Vec<PathBuf> = kasa::path_setting().iter().flat_map(env::split_paths).collect();
    // Claude Code'un kendi kurulumu bu klasörü PATH'e eklemez.
    let local = PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join(".local").join("bin");
    if local.join("claude.exe").is_file() {
        found.push(local);
    }
    if let Some(new) = merge_path(&old, found) {
        env::set_var("PATH", new);
    }
}

/// Eksik klasörleri sona ekler; eklenecek yoksa None.
fn merge_path(old: &OsString, found: Vec<PathBuf>) -> Option<OsString> {
    let key = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let mut all: Vec<PathBuf> = env::split_paths(old).collect();
    let n = all.len();
    for p in found {
        if !p.as_os_str().is_empty() && !all.iter().any(|x| key(x) == key(&p)) {
            all.push(p);
        }
    }
    if all.len() == n { None } else { env::join_paths(all).ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yeni_klasorler_sona_eklenir() {
        let old = OsString::from(r"C:\A;C:\B\");
        assert_eq!(merge_path(&old, vec![r"c:\b".into(), r"C:\Yeni".into(), "".into(), r"C:\yeni\".into()]).unwrap(), r"C:\A;C:\B\;C:\Yeni");
        assert!(merge_path(&old, vec![r"C:\a\".into()]).is_none());
    }

    #[test]
    fn eklenti_listeden_okunur() {
        let t = r#"[{"identifier":{"id":"sapse.adt-vscode"},"version":"1.2.3"}]"#;
        assert_eq!(extension_in(t, "SAPSE.adt-vscode").as_deref(), Some("1.2.3"));
        assert!(extension_in(t, "sapse.adt").is_none() && extension_in("bozuk", "x").is_none());
    }

    #[test]
    fn sap_eklentisi_yalniz_cloud_icin() {
        assert!(!list(false).iter().any(|t| t.kod == CLOUD_ONLY));
        assert!(list(true).iter().any(|t| t.kod == CLOUD_ONLY));
    }

    #[test]
    fn hata_kodlari_aciklanir() {
        assert!(winget_error(0x8A15_010Fu32 as i32).contains("politikası"));
        assert!(winget_error(0x8A15_0001u32 as i32).contains("0x8A150001"));
        assert!(install("yok").is_err());
    }

    #[test]
    fn olmayan_program_ayirt_edilir() {
        assert_eq!(run(&mut Command::new("kokpit-olmayan-program")), Err(String::new()));
        assert_eq!(run(Command::new("cmd").args(["/c", "exit 3"])), Ok(3));
    }
}
