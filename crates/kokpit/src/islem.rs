//! Dış uygulamaları başlatma (VS Code, Claude terminali, Gezgin) ve erişim kontrolü.

use crate::musteri::{self, Customer};
use serde::Serialize;
use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::windows::process::CommandExt;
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

fn tcp_check(host: &str, port: u16, timeout: Duration) -> Reach {
    let start = Instant::now();
    let ok = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .map(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok())
        .unwrap_or(false);
    Reach { ok, ms: start.elapsed().as_millis() }
}

fn host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 }),
    };
    Some((host, port))
}

/// Tüm sistemleri paralel kontrol eder (TCP bağlantısı; SAP girişi denenmez).
pub fn status(c: &Customer) -> Status {
    let handles: Vec<_> = c
        .systems
        .iter()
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

fn vscode_exe() -> Option<PathBuf> {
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

pub fn run(mcp_dir: &Path, c: &Customer, action: &str) -> Result<String, String> {
    let dir = mcp_dir.join(&c.id);
    match action {
        "vscode" => {
            let exe = vscode_exe().ok_or("VS Code bulunamadı.")?;
            let ws = musteri::workspace_file(&dir).ok_or("Workspace dosyası yok.")?;
            spawn(Command::new(exe).arg("--new-window").arg(ws).creation_flags(CREATE_NO_WINDOW))?;
            Ok("VS Code açılıyor".into())
        }
        "claude" => {
            let title = format!("Claude · {}", c.id);
            // On-prem müşteride start-claude.ps1 .env'i yalnızca bu sürece yükler.
            let ps: Vec<String> = if c.has_start_script {
                ["-NoExit", "-ExecutionPolicy", "Bypass", "-File"]
                    .iter()
                    .map(|s| s.to_string())
                    .chain([dir.join("start-claude.ps1").to_string_lossy().to_string()])
                    .collect()
            } else {
                ["-NoExit", "-Command", "claude"].iter().map(|s| s.to_string()).collect()
            };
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
            spawn(Command::new("explorer.exe").arg(&dir))?;
            Ok("Klasör açılıyor".into())
        }
        _ => Err("Bilinmeyen işlem.".into()),
    }
}
