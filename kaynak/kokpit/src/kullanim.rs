//! Claude Code ve Codex kullanımı: kalan hak ve hangi müşteride ne kadar kullanıldığı.
//!
//! Yalnızca bu programların bilgisayara yazdığı kayıtlar okunur. Kayıtlardan sayılar, model ve klasör
//! alınır; sohbet metni ve giriş anahtarları okunmaz, hiçbir şey dışarı gönderilmez.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HOUR_MS: i64 = 3_600_000;
const DAYS: u64 = 31;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    pub ad: String,
    /// Kullanılan yüzde.
    pub yuzde: f64,
    pub sifirlanma_ms: Option<i64>,
}

/// Bir klasörde, bir modelle, bir saat içindeki kullanım.
#[derive(Serialize, Debug, Clone)]
pub struct Row {
    pub yer: String,
    pub model: String,
    pub saat_ms: i64,
    pub istek: u32,
    pub token: u64,
    /// Limite etkisi yaklaşık: token türleri fiyat oranlarıyla çarpılır (önbellek ucuz, çıktı pahalı).
    pub agirlik: f64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub ad: &'static str,
    /// Bu bilgisayarda kullanım kaydı veya limit bilgisi var mı?
    pub var: bool,
    pub plan: String,
    pub limitler: Vec<Limit>,
    /// Haftalık hakkın hangi üründe harcandığı (ör. Claude Code, sohbet): ad ve hakkın yüzdesi.
    pub urunler: Vec<(String, f64)>,
    pub limit_zamani_ms: Option<i64>,
    pub satirlar: Vec<Row>,
}

struct Entry {
    yer: String,
    model: String,
    ms: i64,
    token: u64,
    agirlik: f64,
}

/// `2026-12-25T11:20:00.123Z` / `+00:00` -> Unix ms. Kayıtlar her zaman UTC'dir.
fn parse_time(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d, h, mi, sec) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Miladi takvimden gün sayısı (yıl Mart'ta başlatılır, artık gün sona düşer).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some((((days * 24 + h) * 60 + mi) * 60 + sec) * 1000)
}

/// Çalışma klasörünü müşteri adına çevirir.
fn place(mcp_dir: &Path, cwd: &str) -> String {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (root, full) = (norm(&mcp_dir.to_string_lossy()), norm(cwd));
    if root.is_empty() || !(full == root || full.starts_with(&format!("{root}\\"))) {
        return "Diğer klasörler".into();
    }
    match full[root.len()..].trim_start_matches('\\').split('\\').next().unwrap_or("") {
        "" => "MCP klasörü".into(),
        "_kokpit" => "SAP Kokpit".into(),
        // Klasörün gerçek yazımı (küçük/büyük harf) kullanılır; silinmişse kayıttaki ad kalır.
        name => fs::read_dir(mcp_dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string())
            .find(|n| n.to_lowercase() == name).unwrap_or_else(|| name.to_string()),
    }
}

/// Son 31 günde değişen .jsonl kayıtları.
fn logs(dir: &Path, out: &mut Vec<PathBuf>) {
    let oldest = SystemTime::now() - Duration::from_secs(DAYS * 86_400);
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, Ok(t)) = (e.path(), e.file_type()) else { continue };
        if t.is_dir() {
            logs(&p, out);
        } else if p.extension().is_some_and(|x| x == "jsonl") && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m > oldest) {
            out.push(p);
        }
    }
}

/// Aranan parçalardan birini içeren satırları JSON olarak verir; diğerleri çözülmeden atlanır.
fn each_line(file: &Path, any: &[&str], mut f: impl FnMut(Value)) {
    let Ok(file) = File::open(file) else { return };
    let mut reader = BufReader::with_capacity(1 << 16, file);
    let mut buf = Vec::new();
    while matches!({ buf.clear(); reader.read_until(b'\n', &mut buf) }, Ok(n) if n > 0) {
        let line = String::from_utf8_lossy(&buf);
        if any.iter().any(|a| line.contains(a)) {
            if let Ok(v) = serde_json::from_str(&line) {
                f(v);
            }
        }
    }
}

fn group(entries: impl Iterator<Item = Entry>) -> Vec<Row> {
    let mut map: HashMap<(String, String, i64), Row> = HashMap::new();
    for e in entries {
        let hour = e.ms.div_euclid(HOUR_MS) * HOUR_MS;
        let r = map.entry((e.yer.clone(), e.model.clone(), hour)).or_insert(Row { yer: e.yer, model: e.model, saat_ms: hour, istek: 0, token: 0, agirlik: 0.0 });
        r.istek += 1;
        r.token += e.token;
        r.agirlik += e.agirlik;
    }
    let mut rows: Vec<Row> = map.into_values().collect();
    rows.sort_by(|a, b| (a.saat_ms, &a.yer, &a.model).cmp(&(b.saat_ms, &b.yer, &b.model)));
    rows
}

fn num(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

/// `claude_pro` -> `Pro`
fn plan_name(s: &str) -> String {
    let s = s.strip_prefix("claude_").unwrap_or(s).replace('_', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn claude_limits(tool: &mut Tool, config: &Path) {
    let Some(v) = crate::dosya::read_text(config).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    let account = &v["oauthAccount"];
    tool.plan = plan_name(account["organizationType"].as_str().unwrap_or(""));
    let cache = &v["cachedUsageUtilization"];
    // Hesap değişmişse eski hesabın sayıları gösterilmez.
    let same = cache["accountUuid"].is_null() || cache["accountUuid"] == account["accountUuid"];
    let Some(at) = cache["fetchedAtMs"].as_i64().filter(|_| same) else { return };
    let u = &cache["utilization"];
    let time = |v: &Value| v["resets_at"].as_str().and_then(parse_time);
    for l in u["limits"].as_array().into_iter().flatten() {
        let Some(percent) = l["percent"].as_f64() else { continue };
        let ad = match (l["group"].as_str(), l["scope"]["model"]["display_name"].as_str()) {
            (Some("session"), _) => "Oturum (5 saat)".to_string(),
            (_, Some(m)) => format!("Haftalık · {m}"),
            _ if l["kind"] == "weekly_all" => "Haftalık".into(),
            _ => "Diğer sınır".into(),
        };
        tool.limitler.push(Limit { ad, yuzde: percent, sifirlanma_ms: time(l) });
    }
    if tool.limitler.is_empty() {
        for (key, ad) in [("five_hour", "Oturum (5 saat)"), ("seven_day", "Haftalık")] {
            if let Some(p) = u[key]["utilization"].as_f64() {
                tool.limitler.push(Limit { ad: ad.into(), yuzde: p, sifirlanma_ms: time(&u[key]) });
            }
        }
    }
    for r in u["seven_day_breakdown"]["rows"].as_array().into_iter().flatten() {
        let (Some(name), Some(p)) = (r["display_name"].as_str(), r["percent_of_limit"].as_f64()) else { continue };
        if p > 0.0 {
            let ad = match name { "Chats" => "Sohbet (claude.ai)", "Other" => "Diğer", n => n };
            tool.urunler.push((ad.into(), p));
        }
    }
    tool.limit_zamani_ms = Some(at);
}

fn claude(mcp_dir: &Path, dir: &Path, config: &Path) -> Tool {
    let mut tool = Tool { ad: "Claude", ..Default::default() };
    claude_limits(&mut tool, config);
    let mut files = vec![];
    logs(&dir.join("projects"), &mut files);
    // Bir yanıt, içindeki her blok için ayrı satır olarak yazılır; aynı kimlik bir kez sayılır.
    let mut seen: HashMap<String, Entry> = HashMap::new();
    let mut places: HashMap<String, String> = HashMap::new();
    for f in files {
        each_line(&f, &["\"usage\""], |v| {
            let (m, u) = (&v["message"], &v["message"]["usage"]);
            let (Some(id), Some(ms), true) = (m["id"].as_str(), v["timestamp"].as_str().and_then(parse_time), v["type"] == "assistant") else { return };
            let model = m["model"].as_str().unwrap_or("?");
            if !u.is_object() || model == "<synthetic>" {
                return;
            }
            let (inp, out, read, write) = (num(&u["input_tokens"]), num(&u["output_tokens"]), num(&u["cache_read_input_tokens"]), num(&u["cache_creation_input_tokens"]));
            let hour_write = num(&u["cache_creation"]["ephemeral_1h_input_tokens"]).min(write);
            let token = inp + out + read + write;
            if seen.get(id).is_some_and(|e| e.token >= token) {
                return;
            }
            let cwd = v["cwd"].as_str().unwrap_or("");
            let yer = places.entry(cwd.to_string()).or_insert_with(|| place(mcp_dir, cwd)).clone();
            let agirlik = inp as f64 + 5.0 * out as f64 + 0.1 * read as f64 + 2.0 * hour_write as f64 + 1.25 * (write - hour_write) as f64;
            seen.insert(id.to_string(), Entry { yer, model: model.into(), ms, token, agirlik });
        });
    }
    tool.satirlar = group(seen.into_values());
    tool.var = !tool.satirlar.is_empty() || !tool.limitler.is_empty();
    tool
}

fn codex(mcp_dir: &Path, dir: &Path) -> Tool {
    let mut tool = Tool { ad: "Codex", ..Default::default() };
    let mut files = vec![];
    logs(&dir.join("sessions"), &mut files);
    logs(&dir.join("archived_sessions"), &mut files);
    let mut entries = vec![];
    let mut last: Option<(i64, Value)> = None;
    for f in files {
        let (mut yer, mut model, mut total) = (place(mcp_dir, ""), "?".to_string(), 0);
        each_line(&f, &["\"token_count\"", "\"turn_context\"", "\"session_meta\""], |v| {
            let p = &v["payload"];
            if v["type"] == "session_meta" || v["type"] == "turn_context" {
                if let Some(c) = p["cwd"].as_str() {
                    yer = place(mcp_dir, c);
                }
                if let Some(m) = p["model"].as_str() {
                    model = m.into();
                }
                return;
            }
            let (true, Some(ms)) = (p["type"] == "token_count", v["timestamp"].as_str().and_then(parse_time)) else { return };
            if p["rate_limits"].is_object() && last.as_ref().is_none_or(|(t, _)| ms >= *t) {
                last = Some((ms, p["rate_limits"].clone()));
            }
            // Aynı toplam, yalnızca limit bilgisi yenilendiğinde yeniden yazılır.
            let (sum, u) = (num(&p["info"]["total_token_usage"]["total_tokens"]), &p["info"]["last_token_usage"]);
            if !u.is_object() || sum == total {
                return;
            }
            total = sum;
            let (inp, cached, out) = (num(&u["input_tokens"]), num(&u["cached_input_tokens"]), num(&u["output_tokens"]));
            let agirlik = inp.saturating_sub(cached) as f64 + 0.1 * cached as f64 + 8.0 * out as f64;
            entries.push(Entry { yer: yer.clone(), model: model.clone(), ms, token: inp + out, agirlik });
        });
    }
    if let Some((ms, r)) = last {
        tool.plan = plan_name(r["plan_type"].as_str().unwrap_or(""));
        for w in [&r["primary"], &r["secondary"]] {
            let Some(p) = w["used_percent"].as_f64() else { continue };
            let ad = match w["window_minutes"].as_i64() {
                Some(10_080) => "Haftalık".into(),
                Some(m) if m < 1440 => format!("Oturum ({} saat)", (m + 30) / 60),
                Some(m) => format!("{} günlük", (m + 720) / 1440),
                None => "Sınır".into(),
            };
            tool.limitler.push(Limit { ad, yuzde: p, sifirlanma_ms: w["resets_at"].as_i64().map(|s| s * 1000) });
        }
        tool.limit_zamani_ms = Some(ms);
    }
    tool.satirlar = group(entries.into_iter());
    tool.var = !tool.satirlar.is_empty() || !tool.limitler.is_empty();
    tool
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

pub fn read(mcp_dir: &Path) -> Vec<Tool> {
    // İki program da klasörünü ortam değişkeniyle değiştirmeye izin verir.
    let custom = std::env::var("CLAUDE_CONFIG_DIR").ok().map(PathBuf::from);
    let config = custom.clone().unwrap_or_else(home).join(".claude.json");
    let claude_dir = custom.unwrap_or_else(|| home().join(".claude"));
    let codex_dir = std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".codex"));
    vec![claude(mcp_dir, &claude_dir, &config), codex(mcp_dir, &codex_dir)]
}

fn claude_exe() -> Option<PathBuf> {
    let npm = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("npm").join("claude.cmd");
    if let Some(p) = [home().join(".local").join("bin").join("claude.exe"), npm].into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    // Yalnızca VS Code eklentisi kuruluysa onun içindeki program.
    fs::read_dir(home().join(".vscode").join("extensions")).ok()?.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("anthropic.claude-code-"))
        .map(|e| e.path().join("resources").join("native-binary").join("claude.exe"))
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max().map(|(_, p)| p)
}

/// Claude Code'un kendi `/usage` komutunu çalıştırır: hak harcamaz, kalan hakkı yeniden kaydeder.
pub fn refresh_claude() -> Result<(), String> {
    let exe = claude_exe().ok_or("Claude Code bulunamadı.")?;
    // Boş klasör: müşterinin MCP sunucuları ve kuralları yüklenmesin.
    let empty = std::env::temp_dir().join("sap-kokpit-bos");
    fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .args(["-p", "/usage", "--no-session-persistence", "--strict-mcp-config"])
        .current_dir(&empty)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Claude Code başlatılamadı: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(_)) => return Err("Claude Code kullanım bilgisini alamadı. Giriş yapılmış olmalı.".into()),
            Ok(None) if start.elapsed() < Duration::from_secs(30) => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                return Err("Claude Code yanıt vermedi. İnternet bağlantısını kontrol edin.".into());
            }
        }
    }
}

/// Sağlayıcının kullanım sayfası (yalnızca bilinen adresler açılır).
pub fn page(tool: &str) -> Option<&'static str> {
    match tool {
        "Claude" => Some("https://claude.ai/settings/usage"),
        "Codex" => Some("https://chatgpt.com/codex/settings/usage"),
        "Copilot" => Some("https://github.com/settings/copilot"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    fn yaz(d: &Path, ad: &str, satirlar: &[String]) {
        let p = d.join(ad);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, satirlar.join("\n")).unwrap();
    }

    #[test]
    fn zaman_cozulur() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-25T07:11:48.286Z"), Some(1_798_182_708_000));
        assert_eq!(parse_time("2024-02-29T23:59:59+00:00"), Some(1_709_251_199_000));
        for bozuk in ["", "2026", "2026-13-01T00:00:00Z", "şşşşşşşşşşşşşşşşşşşş"] {
            assert_eq!(parse_time(bozuk), None);
        }
    }

    #[test]
    fn claude_kullanimi_ve_limitleri() {
        let d = Gecici::new("kul");
        let mcp = d.0.join("Mcp");
        fs::create_dir_all(mcp.join("Ornek")).unwrap();
        let m = mcp.to_string_lossy().replace('\\', "\\\\");
        let satir = |id: &str, cwd: &str, out: u32| format!(
            r#"{{"type":"assistant","timestamp":"2026-12-25T07:11:48.286Z","cwd":"{cwd}","message":{{"id":"{id}","model":"m1","content":"GIZLI","usage":{{"input_tokens":10,"output_tokens":{out},"cache_read_input_tokens":100,"cache_creation_input_tokens":20,"cache_creation":{{"ephemeral_1h_input_tokens":20}}}}}}}}"#);
        yaz(&d.0, "c/projects/p/a.jsonl", &[
            satir("1", &format!("{m}\\\\ornek\\\\apps"), 2), satir("1", &format!("{m}\\\\ornek\\\\apps"), 4), "bozuk \"usage\"".into(),
            satir("2", &m.to_uppercase(), 4), satir("3", &format!("{m}2"), 4),
            satir("4", "x", 4).replace("m1", "<synthetic>"), satir("5", "x", 4).replace("assistant", "user"),
        ]);
        yaz(&d.0, "c/projects/p/alt/b.jsonl", &[satir("1", "baska", 4), satir("6", &format!("{m}\\\\_kokpit\\\\kaynak"), 4)]);
        yaz(&d.0, ".claude.json", &[r#"{"oauthAccount":{"accountUuid":"a","organizationType":"claude_pro"},"cachedUsageUtilization":{"accountUuid":"a","fetchedAtMs":5,"utilization":{
            "limits":[{"kind":"session","group":"session","percent":8,"resets_at":"1970-01-01T00:00:01+00:00"},{"kind":"weekly_all","group":"weekly","percent":67,"resets_at":null},
            {"kind":"weekly_scoped","group":"weekly","percent":3,"scope":{"model":{"display_name":"Opus"}}}],
            "seven_day_breakdown":{"rows":[{"display_name":"Chats","percent_of_limit":48},{"display_name":"Cowork","percent_of_limit":0}]}}}}"#.into()]);
        let t = claude(&mcp, &d.0.join("c"), &d.0.join(".claude.json"));
        let yerler: Vec<_> = t.satirlar.iter().map(|r| (r.yer.as_str(), r.istek, r.token)).collect();
        assert_eq!(yerler, [("Diğer klasörler", 1, 134), ("MCP klasörü", 1, 134), ("Ornek", 1, 134), ("SAP Kokpit", 1, 134)]);
        assert_eq!(t.satirlar[0].agirlik, 10.0 + 20.0 + 10.0 + 40.0);
        assert_eq!(t.satirlar[0].saat_ms, 1_798_182_000_000);
        assert_eq!((t.plan.as_str(), t.limit_zamani_ms, t.var), ("Pro", Some(5), true));
        assert_eq!(t.limitler.iter().map(|l| (l.ad.as_str(), l.yuzde, l.sifirlanma_ms)).collect::<Vec<_>>(),
            [("Oturum (5 saat)", 8.0, Some(1000)), ("Haftalık", 67.0, None), ("Haftalık · Opus", 3.0, None)]);
        assert_eq!(t.urunler, [("Sohbet (claude.ai)".to_string(), 48.0)]);
        assert!(!serde_json::to_string(&t).unwrap().contains("GIZLI"));

        // Başka hesaba geçilmişse eski limitler gösterilmez.
        let s = fs::read_to_string(d.0.join(".claude.json")).unwrap().replacen("\"accountUuid\":\"a\"", "\"accountUuid\":\"b\"", 1);
        fs::write(d.0.join(".claude.json"), s).unwrap();
        assert!(claude(&mcp, &d.0.join("yok"), &d.0.join(".claude.json")).limitler.is_empty());
        assert!(!claude(&mcp, &d.0.join("yok"), &d.0.join("yok")).var);
    }

    #[test]
    fn codex_kullanimi_ve_limitleri() {
        let d = Gecici::new("codex");
        fs::create_dir_all(d.0.join("Ornek")).unwrap();
        let cwd = d.0.join("Ornek").to_string_lossy().replace('\\', "\\\\");
        let sayim = |saniye: u32, toplam: u32, yuzde: f32| format!(
            r#"{{"timestamp":"2026-12-25T07:11:{saniye}.000Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"total_tokens":{toplam}}},"last_token_usage":{{"input_tokens":100,"cached_input_tokens":60,"output_tokens":10,"total_tokens":110}}}},"rate_limits":{{"primary":{{"used_percent":{yuzde},"window_minutes":300,"resets_at":1000}},"secondary":{{"used_percent":40.0,"window_minutes":10080,"resets_at":2000}},"plan_type":"plus"}}}}}}"#);
        yaz(&d.0, "x/sessions/2026/12/25/rollout-1.jsonl", &[
            format!(r#"{{"type":"session_meta","payload":{{"cwd":"{cwd}"}}}}"#),
            format!(r#"{{"type":"turn_context","payload":{{"cwd":"{cwd}","model":"g1"}}}}"#),
            sayim(10, 110, 5.0), sayim(11, 110, 6.0), sayim(12, 220, 7.5),
            r#"{"timestamp":"2026-12-25T07:11:13Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":null}}"#.into(),
        ]);
        let t = codex(&d.0, &d.0.join("x"));
        assert_eq!((t.satirlar.len(), t.satirlar[0].istek, t.satirlar[0].token), (1, 2, 220));
        assert_eq!((t.satirlar[0].yer.as_str(), t.satirlar[0].model.as_str(), t.satirlar[0].agirlik), ("Ornek", "g1", 2.0 * 126.0));
        assert_eq!(t.limitler, [
            Limit { ad: "Oturum (5 saat)".into(), yuzde: 7.5, sifirlanma_ms: Some(1_000_000) },
            Limit { ad: "Haftalık".into(), yuzde: 40.0, sifirlanma_ms: Some(2_000_000) }]);
        assert_eq!(t.plan, "Plus");
        assert!(!codex(&d.0, &d.0.join("yok")).var);
    }

    /// Bu bilgisayardaki gerçek kayıtlar: `cargo test -- --ignored gercek --nocapture`
    #[test]
    #[ignore]
    fn gercek_kayitlar_okunur() {
        let yenile = Instant::now();
        println!("tazele: {:?} {:?}", refresh_claude(), yenile.elapsed());
        let t = Instant::now();
        for a in read(&PathBuf::from(std::env::var("SAP_KOKPIT_MCP").unwrap())) {
            let mut yer: HashMap<&str, (u32, u64)> = HashMap::new();
            for r in &a.satirlar {
                let y = yer.entry(&r.yer).or_default();
                y.0 += r.istek;
                y.1 += r.token;
            }
            println!("{} {} {:?} {:?} {:?} {yer:?}", a.ad, a.plan, a.limitler, a.urunler, a.limit_zamani_ms);
        }
        println!("okuma: {:?}", t.elapsed());
    }
}
