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

/// PowerShell'in Claude'u başlatan parametreleri. `app` verilirse Claude'a hangi uygulamayla çalışılacağı söylenir.
fn claude_args(dir: &Path, start_script: bool, app: Option<&str>) -> Vec<String> {
    // Ad komut satırına girer; beklenmeyen karakter varsa Claude uygulama belirtilmeden açılır.
    let plain = |a: &&str| a.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c));
    let hint = app.filter(plain).map(|a| format!("Kullanici bu oturumda {a} klasorundeki Fiori uygulamasi uzerinde calisiyor."));
    let mut v: Vec<String> = ["-NoExit", "-ExecutionPolicy", "Bypass"].map(String::from).to_vec();
    // On-prem müşteride start-claude.ps1 .env'i yalnızca bu sürece yükler ve parametreleri claude'a aktarır.
    if start_script {
        v.extend(["-File".into(), dir.join("start-claude.ps1").to_string_lossy().to_string()]);
        v.extend(hint.into_iter().flat_map(|h| ["--append-system-prompt".into(), h]));
    } else {
        v.extend(["-Command".into(), hint.map_or("claude".into(), |h| format!("claude --append-system-prompt '{h}'"))]);
    }
    v
}

/// `app`: müşteri klasöründeki uygulama. VS Code ve Claude yine müşteri klasöründe açılır; SAP bağlantısı ve kurallar oradadır.
pub fn run(mcp_dir: &Path, c: &Customer, action: &str, app: Option<&str>) -> Result<String, String> {
    let dir = mcp_dir.join(&c.id);
    match action {
        "vscode" => {
            let exe = vscode_exe().ok_or("VS Code bulunamadı.")?;
            let ws = musteri::workspace_file(&dir).ok_or("Workspace dosyası yok.")?;
            let mut cmd = Command::new(exe);
            cmd.arg("--new-window").arg(ws);
            if let Some(a) = app {
                cmd.arg(dir.join(a).join("webapp").join("manifest.json"));
            }
            spawn(cmd.creation_flags(CREATE_NO_WINDOW))?;
            Ok("VS Code açılıyor".into())
        }
        "claude" => {
            let title = format!("Claude · {}", c.id);
            let ps = claude_args(&dir, c.has_start_script, app);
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

    #[test]
    fn claude_uygulama_adini_guvenli_aktarir() {
        let d = Path::new(r"C:\M\A");
        let v = claude_args(d, true, Some("zpp_palet"));
        assert_eq!(v[4], r"C:\M\A\start-claude.ps1");
        assert_eq!(v[5], "--append-system-prompt");
        assert!(v[6].contains(" zpp_palet "));
        assert_eq!(claude_args(d, true, None).len(), 5);
        assert!(claude_args(d, false, Some("a b"))[4].starts_with("claude --append-system-prompt '"));
        for kotu in ["a;b", "a'b", "a\"b", "$(x)", "a&b"] {
            assert_eq!(claude_args(d, false, Some(kotu))[4], "claude", "{kotu}");
        }
    }
}
