//! Dış uygulamaları başlatma (VS Code, Claude terminali, Gezgin) ve erişim kontrolü.

use crate::musteri::{self, Customer};
use serde::Serialize;
use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone)]
pub struct Reach {
    pub ok: bool,
    pub ms: u128,
}

#[derive(Serialize)]
pub struct Status {
    pub systems: HashMap<String, Reach>,
    pub cloud: Option<Reach>,
}

pub fn tcp_check(host: &str, port: u16, timeout: Duration) -> Reach {
    let start = Instant::now();
    let ok = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .map(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok())
        .unwrap_or(false);
    Reach { ok, ms: start.elapsed().as_millis() }
}

pub fn host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 }),
    };
    Some((host, port))
}

/// Canlı olmayan sistemleri paralel kontrol eder (TCP bağlantısı; SAP girişi denenmez).
pub fn status(c: &Customer) -> Status {
    let handles: Vec<_> = c
        .systems
        .iter()
        .filter(|s| !s.live) // canlı sisteme kendiliğinden bağlanılmaz
        .map(|s| {
            let name = s.name.clone();
            let hp = host_port(&s.url);
            std::thread::spawn(move || {
                let r = hp.map(|(h, p)| tcp_check(&h, p, Duration::from_millis(2500))).unwrap_or(Reach { ok: false, ms: 0 });
                (name, r)
            })
        })
        .collect();
    let cloud = c.cloud.as_ref().filter(|x| x.port > 0).map(|x| tcp_check("127.0.0.1", x.port, Duration::from_millis(800)));
    Status { systems: handles.into_iter().filter_map(|h| h.join().ok()).collect(), cloud }
}

pub fn vscode_exe() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    [
        Path::new(&local).join("Programs").join("Microsoft VS Code").join("Code.exe"),
        Path::new(&pf).join("Microsoft VS Code").join("Code.exe"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

fn windows_terminal() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let p = Path::new(&local).join("Microsoft").join("WindowsApps").join("wt.exe");
    p.exists().then_some(p)
}

fn spawn(cmd: &mut Command) -> Result<(), String> {
    cmd.spawn().map(|_| ()).map_err(|e| format!("Başlatılamadı: {e}"))
}

/// "Yönetici olarak çalıştır" işaretli programı `spawn` başlatamaz (hata 740).
const ELEVATION_REQUIRED: i32 = 740;
/// Kullanıcı Windows'un yönetici onayını reddetti.
const CANCELLED: i32 = 1223;

/// Programı Gezgin'den çift tıklanmış gibi başlatır; yönetici yetkisi isteyen programda Windows onay sorar.
fn shell_open(exe: &Path, args: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, exe, args) = (wide("open".as_ref()), wide(exe.as_os_str()), wide(args.as_ref()));
    // SAFETY: metinler çağrı boyunca yaşar ve sıfırla biter.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), args.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as usize > 32 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    Err(if e.raw_os_error() == Some(CANCELLED) { "Yönetici onayı verilmedi; program açılmadı.".into() } else { format!("Başlatılamadı: {e}") })
}

fn open_vscode(exe: &Path, ws: &Path) -> Result<(), String> {
    match Command::new(exe).arg("--new-window").arg(ws).creation_flags(CREATE_NO_WINDOW).spawn() {
        Ok(_) => Ok(()),
        Err(e) if e.raw_os_error() == Some(ELEVATION_REQUIRED) => shell_open(exe, &format!("--new-window \"{}\"", ws.display())),
        Err(e) => Err(format!("Başlatılamadı: {e}")),
    }
}

/// Sohbet kimliği komut satırına yazılır: yalnızca harf, rakam ve tire.
fn check_session(id: &str) -> Result<(), String> {
    let ok = (8..=64).contains(&id.len()) && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if ok { Ok(()) } else { Err("Sohbet kimliği geçersiz.".into()) }
}

/// PowerShell'in Claude'u başlatan parametreleri. `session`: sürdürülecek sohbet.
fn claude_args(dir: &Path, start_script: bool, session: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = ["-NoExit", "-ExecutionPolicy", "Bypass"].map(String::from).to_vec();
    // On-prem müşteride start-claude.ps1 .env'i yalnızca bu sürece yükler.
    if start_script {
        v.extend(["-File".into(), dir.join("start-claude.ps1").to_string_lossy().to_string()]);
        v.extend(session.into_iter().flat_map(|s| ["--resume".into(), s.into()]));
    } else {
        v.extend(["-Command".into(), session.map_or("claude".into(), |s| format!("claude --resume {s}"))]);
    }
    v
}

/// VS Code ve Claude yalnızca müşteri klasöründe açılır; SAP bağlantısı ve kurallar oradadır. `app` yalnızca "klasor", `session` yalnızca "claude" içindir.
pub fn run(mcp_dir: &Path, c: &Customer, action: &str, app: Option<&str>, session: Option<&str>) -> Result<String, String> {
    let dir = mcp_dir.join(&c.id);
    match action {
        "vscode" => {
            let exe = vscode_exe().ok_or("VS Code bulunamadı.")?;
            let ws = musteri::workspace_file(&dir).ok_or("Workspace dosyası yok.")?;
            open_vscode(&exe, &ws)?;
            Ok("VS Code açılıyor".into())
        }
        "claude" => {
            let title = format!("Claude · {}", c.id);
            session.map_or(Ok(()), check_session)?;
            let ps = claude_args(&dir, c.has_start_script, session);
            if let Some(wt) = windows_terminal() {
                spawn(
                    Command::new(wt)
                        .args(["-w", "new", "--title", &title, "--suppressApplicationTitle", "-d"])
                        .arg(&dir)
                        .arg("powershell.exe")
                        .args(&ps),
                )?;
            } else {
                spawn(Command::new("powershell.exe").args(&ps).current_dir(&dir).creation_flags(CREATE_NEW_CONSOLE))?;
            }
            Ok("Claude terminali açılıyor".into())
        }
        "klasor" => {
            spawn(Command::new("explorer.exe").arg(app.map_or(dir.clone(), |a| dir.join(a))))?;
            Ok("Klasör açılıyor".into())
        }
        _ => Err("Bilinmeyen işlem.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn kabuk_bosluklu_yolla_baslatir() {
        let d = Gecici::new("kabuk ac");
        let out = d.0.join("bir dosya.txt");
        let cmd = PathBuf::from(std::env::var("ComSpec").unwrap());
        shell_open(&cmd, &format!("/d /c \"echo x> \"{}\"\"", out.display())).unwrap();
        assert!((0..100).any(|_| out.exists() || { std::thread::sleep(Duration::from_millis(100)); false }));
        assert!(shell_open(&d.0.join("yok.exe"), "").unwrap_err().starts_with("Başlatılamadı"));
    }

    #[test]
    fn claude_musteri_klasorunde_acilir() {
        let d = Path::new(r"C:\M\A");
        assert_eq!(claude_args(d, true, None)[3..], ["-File", r"C:\M\A\start-claude.ps1"]);
        assert_eq!(claude_args(d, true, Some("ab-1"))[3..], ["-File", r"C:\M\A\start-claude.ps1", "--resume", "ab-1"]);
        assert_eq!(claude_args(d, false, Some("ab-1"))[3..], ["-Command", "claude --resume ab-1"]);
        assert!(check_session("0a1b2c3d-0000-4000-8000-000000000000").is_ok());
        assert!(["", "--resume-x", "abcdefgh; calc", "abcdefgh`n"].iter().all(|s| check_session(s).is_err()));
        assert_eq!(claude_args(d, false, None)[3..], ["-Command", "claude"]);
    }
}
