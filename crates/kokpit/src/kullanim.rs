//! Claude Code ve Codex kullanımı: kalan hak ve hangi müşteride ne kadar kullanıldığı.
//!
//! Yalnızca bu programların bilgisayara yazdığı kayıtlar okunur. Kayıtlardan sayılar, model ve klasör
//! alınır; SAP bağlantılarına yapılan çağrılardan işlem ve nesne adı da okunur. Sohbet metni, kaynak kod ve
//! giriş anahtarları alınmaz, hiçbir şey dışarı gönderilmez. Bir değişikliğin kodu yalnızca kullanıcı o satırı
//! açınca okunur ve saklanmaz (`sap_changes`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// Sınırın kapsadığı süre (5 saat, 7 gün); bilinmiyorsa yok.
    pub sure_ms: Option<i64>,
}

/// Bir klasörde, bir modelle, bir saat içindeki kullanım.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub yer: String,
    pub model: String,
    pub saat_ms: i64,
    pub istek: u32,
    pub token: u64,
    /// `token` içinde önbellekten yeniden okunan kısım: her yanıtta bütün sohbet yeniden sayıldığı için toplamı şişirir.
    pub onbellek: u64,
    /// Limite etkisi yaklaşık: token türleri fiyat oranlarıyla çarpılır (önbellek ucuz, çıktı pahalı).
    pub agirlik: f64,
}

/// Bir sohbetin toplamı.
#[derive(Serialize, Debug, Clone)]
pub struct Session {
    pub id: String,
    pub yer: String,
    pub model: String,
    pub bas: i64,
    pub son: i64,
    pub istek: u32,
    pub token: u64,
    pub onbellek: u64,
    pub agirlik: f64,
    /// Müşterinin klasöründe başladı mı? Claude bir sohbeti yalnızca başladığı klasörde sürdürür.
    pub devam: bool,
}

/// Bir SAP bağlantısına bir saat içinde yapılan çağrı sayısı.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Calls {
    pub yer: String,
    pub sunucu: String,
    pub saat_ms: i64,
    pub adet: u32,
}

/// Claude'un bir SAP bağlantısında yaptığı değişiklik çağrısı.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Change {
    /// Çağrının Claude kaydındaki kimliği; aynı kayıt yeniden okununca iki kez eklenmez.
    pub id: String,
    pub oturum: String,
    pub yer: String,
    pub sunucu: String,
    pub ms: i64,
    pub islem: String,
    pub nesne: String,
    pub tasima: String,
    pub hata: bool,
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
    pub oturumlar: Vec<Session>,
    pub cagrilar: Vec<Calls>,
    pub degisiklikler: Vec<Change>,
}

struct Entry {
    oturum: String,
    yer: String,
    model: String,
    ms: i64,
    token: u64,
    onbellek: u64,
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

/// Yeniden adlandırılan müşteriler: eski ad (küçük harf) -> yeni ad.
pub type Names = BTreeMap<String, String>;

/// Çalışma klasörünü müşteri adına çevirir. `roots`: proje klasörü ve varsa önceki yerleri.
fn place(roots: &[PathBuf], names: &Names, cwd: &str) -> String {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let full = norm(cwd);
    let hit = roots.iter().map(|r| norm(&r.to_string_lossy())).find(|r| !r.is_empty() && (full == *r || full.starts_with(&format!("{r}\\"))));
    let (Some(root), Some(mcp_dir)) = (hit, roots.first()) else { return "Diğer klasörler".into() };
    match full[root.len()..].trim_start_matches('\\').split('\\').next().unwrap_or("") {
        "" => "MCP klasörü".into(),
        "_kokpit" => "SAP Kokpit".into(),
        // Klasörün gerçek yazımı (küçük/büyük harf) kullanılır; silinmişse kayıttaki ad kalır.
        name => fs::read_dir(mcp_dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string())
            .find(|n| n.to_lowercase() == name).or_else(|| names.get(name).cloned()).unwrap_or_else(|| name.to_string()),
    }
}

/// Claude'un bir klasörün sohbetlerini sakladığı klasörün adı.
fn project_dir(dir: &Path) -> String {
    dir.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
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

/// Bir sohbetin (alt ajanları dahil) SAP'de değişiklik yapan çağrılarını verir: kimlik, zaman, nesne, girdiler.
pub fn sap_changes(claude: &Path, session: &str, mut f: impl FnMut(String, i64, String, &Value)) {
    fn find(dir: &Path, session: &str, inside: bool, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (p, Ok(t)) = (e.path(), e.file_type()) else { continue };
            let hit = inside || p.file_stem().is_some_and(|n| n == session);
            if t.is_dir() {
                find(&p, session, hit, out);
            } else if hit && p.extension().is_some_and(|x| x == "jsonl") {
                out.push(p);
            }
        }
    }
    let mut files = vec![];
    find(&claude.join("projects"), session, false, &mut files);
    for file in files {
        each_line(&file, &["\"mcp__SAP-"], |v| {
            let Some(ms) = v["timestamp"].as_str().and_then(parse_time).filter(|_| v["type"] == "assistant") else { return };
            for c in v["message"]["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "tool_use") {
                let tool = c["name"].as_str().and_then(|n| n.strip_prefix("mcp__SAP-")).and_then(|n| n.split_once("__"));
                if let (Some((_, tool)), Some(id)) = (tool, c["id"].as_str()) {
                    if let Some((_, nesne, _)) = change(tool, &c["input"]) {
                        f(id.into(), ms, nesne, &c["input"]);
                    }
                }
            }
        });
    }
}

/// Claude'un ayar ve kayıt klasörü.
pub fn claude_dir() -> PathBuf {
    std::env::var("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| home().join(".claude"))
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

/// Sohbet başına toplam; model, en çok kullanılandır.
fn sessions(entries: &[Entry]) -> Vec<Session> {
    let mut map: HashMap<&str, (Session, HashMap<&str, f64>)> = HashMap::new();
    for e in entries.iter().filter(|e| !e.oturum.is_empty()) {
        let (s, models) = map.entry(&e.oturum).or_insert_with(|| (Session {
            id: e.oturum.clone(), yer: e.yer.clone(), model: String::new(), bas: e.ms, son: e.ms, istek: 0, token: 0, onbellek: 0, agirlik: 0.0, devam: false,
        }, HashMap::new()));
        s.bas = s.bas.min(e.ms);
        s.son = s.son.max(e.ms);
        s.istek += 1;
        s.token += e.token;
        s.onbellek += e.onbellek;
        s.agirlik += e.agirlik;
        *models.entry(&e.model).or_default() += e.agirlik;
    }
    let mut list: Vec<Session> = map.into_values().map(|(mut s, m)| {
        s.model = m.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(m, _)| m.to_string()).unwrap_or_default();
        s
    }).collect();
    list.sort_by(|a, b| b.agirlik.total_cmp(&a.agirlik));
    list
}

/// Claude modelinin girdi fiyatı ($/1M token) ve önbellekten okumanın buna oranı (Anthropic fiyat listesi, Aralık 2026).
/// Modeller arasındaki oran için kullanılır. Tanınmayan model Opus sayılır.
fn price(model: &str, prompt: u64) -> (f64, f64) {
    let m = |p: &str| model.contains(p);
    if m("fable-5-2") || m("mythos-5-2") { (8.0, 0.025) }
    else if m("fable") || m("mythos") { (10.0, 0.1) }
    else if m("opus-5-5") || m("opus-5-6") { (4.0, 0.05) }
    else if m("opus") { (5.0, 0.1) }
    else if m("sonnet-5-5") || m("sonnet-5-6") { (2.0, 0.05) }
    else if m("sonnet-5") { (2.0, 0.1) }
    else if m("sonnet") { (3.0, 0.1) }
    else if m("haiku-5-5") { (if prompt > 100_000 { 0.5 } else { 0.1 }, 0.1) }
    else if m("haiku") { (1.0, 0.1) }
    else { (4.0, 0.05) }
}

/// ADT adresindeki nesne adı: /sap/bc/adt/programs/programs/zfoo/source/main -> ZFOO
fn object_name(s: &str) -> String {
    let s = s.split(['?', '#']).next().unwrap_or("");
    if !s.contains("/sap/bc/adt/") {
        return s.trim().chars().take(80).collect();
    }
    let s = s.split("/source/").next().unwrap_or(s);
    let s = if s.contains("/oo/classes/") { s.split("/includes").next().unwrap_or(s) } else { s };
    s.trim_end_matches('/').rsplit('/').next().unwrap_or(s).replace("%2f", "/").replace("%2F", "/").to_uppercase()
}

/// Metin, nesne veya liste biçimindeki nesne tanımından ad çıkarır.
fn object_text(v: &Value) -> String {
    match v {
        Value::String(s) => object_name(s),
        Value::Array(l) => l.iter().map(object_text).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ").chars().take(200).collect(),
        Value::Object(_) => ["name", "object_name", "objectName", "object_url", "uri", "url"].iter()
            .map(|k| object_text(&v[*k])).find(|s| !s.is_empty()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// Çağrı SAP'de bir şey değiştiriyorsa (işlem, nesne, taşıma isteği). Okuma ve kilit çağrıları `None`.
fn change(tool: &str, input: &Value) -> Option<(String, String, String)> {
    let first = |v: &Value, keys: &[&str]| keys.iter().map(|k| object_text(&v[*k])).find(|s| !s.is_empty()).unwrap_or_default();
    const NAMES: &[&str] = &["object_url", "object_name", "name", "program_name", "class_name", "objects", "objectIdentifier", "objectIdentifiers", "objectName", "objectContent", "url"];
    let p = &input["params"];
    let transport = ["transport", "transportNumber", "transportRequestNumber"].iter()
        .find_map(|k| p[*k].as_str().or(input[*k].as_str())).unwrap_or("").trim().to_string();
    let verb = |s: &str| {
        let s = s.to_lowercase();
        Some(if s.contains("activate") { "Aktivasyon" }
            else if s.contains("delete") { "Silme" }
            else if s.contains("create") && !s.contains("creat_") { "Oluşturma" }
            else if ["edit", "write", "update", "deploy", "import", "rename", "move"].iter().any(|k| s.contains(k)) { "Değişiklik" }
            else { return None }.to_string())
    };
    if tool == "SAP" {
        let (action, target) = (input["action"].as_str().unwrap_or(""), input["target"].as_str().unwrap_or("").trim());
        let op = target.split(' ').next().unwrap_or("");
        if ["LOCK", "UNLOCK"].contains(&op) || ["help", "read", "query", "grep", "search", "analyze"].contains(&action) {
            return None;
        }
        let kind = match action {
            "edit" if op.starts_with("ACTIVATE") => "Aktivasyon".to_string(),
            "i18n" if !p["texts"].is_null() => "Metin / çeviri".into(),
            "create" | "edit" | "delete" => verb(action)?,
            // Taşıma isteği verilmişse bilinmeyen bir işlem de değişiklik sayılır.
            _ if !transport.is_empty() => format!("Diğer ({action})"),
            _ => return None,
        };
        let name = first(p, NAMES);
        return Some((kind, if name.is_empty() { target.chars().take(80).collect() } else { name }, transport));
    }
    let l = tool.to_lowercase();
    if ["get", "list", "read", "search", "check", "validate", "creatable", "diff", "find"].iter().any(|k| l.contains(k)) {
        return None;
    }
    let kind = if l.contains("run_action") { "Nesne işlemi".to_string() } else { verb(&l)? };
    Some((kind, first(input, NAMES), transport))
}

fn group<'a>(entries: impl Iterator<Item = &'a Entry>) -> Vec<Row> {
    let mut map: HashMap<(String, String, i64), Row> = HashMap::new();
    for e in entries {
        let hour = e.ms.div_euclid(HOUR_MS) * HOUR_MS;
        let r = map.entry((e.yer.clone(), e.model.clone(), hour)).or_insert(Row { yer: e.yer.clone(), model: e.model.clone(), saat_ms: hour, istek: 0, token: 0, onbellek: 0, agirlik: 0.0 });
        r.istek += 1;
        r.token += e.token;
        r.onbellek += e.onbellek;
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
        let sure_ms = Some(if l["group"] == "session" { 5 * HOUR_MS } else { 168 * HOUR_MS }).filter(|_| ad != "Diğer sınır");
        tool.limitler.push(Limit { ad, yuzde: percent, sifirlanma_ms: time(l), sure_ms });
    }
    if tool.limitler.is_empty() {
        for (key, ad, hours) in [("five_hour", "Oturum (5 saat)", 5), ("seven_day", "Haftalık", 168)] {
            if let Some(p) = u[key]["utilization"].as_f64() {
                tool.limitler.push(Limit { ad: ad.into(), yuzde: p, sifirlanma_ms: time(&u[key]), sure_ms: Some(hours * HOUR_MS) });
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

fn claude(roots: &[PathBuf], names: &Names, dir: &Path, config: &Path) -> Tool {
    let mut tool = Tool { ad: "Claude", ..Default::default() };
    claude_limits(&mut tool, config);
    let mut files = vec![];
    logs(&dir.join("projects"), &mut files);
    // Bir yanıt, içindeki her blok için ayrı satır olarak yazılır; aynı kimlik bir kez sayılır.
    let mut seen: HashMap<String, Entry> = HashMap::new();
    let mut places: HashMap<String, String> = HashMap::new();
    let (mut calls, mut changes) = (HashMap::<(String, String, i64), u32>::new(), Vec::<Change>::new());
    let name = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().to_string();
    // Alt ajanların kayıtları sohbetin alt klasöründedir; sohbetin kendisi proje klasörünün hemen içindedir.
    let started: HashMap<String, String> = files.iter().map(|f| (name(f.file_stem()), name(f.parent().and_then(Path::file_name)))).collect();
    let (mut called, mut failed) = (HashSet::<String>::new(), HashSet::<String>::new());
    for f in files {
        each_line(&f, &["\"usage\"", "\"is_error\":true"], |v| {
            if v["type"] == "user" {
                let results = v["message"]["content"].as_array().into_iter().flatten().filter(|c| c["is_error"] == true);
                failed.extend(results.filter_map(|c| c["tool_use_id"].as_str().map(String::from)));
                return;
            }
            let (m, u) = (&v["message"], &v["message"]["usage"]);
            let (Some(id), Some(ms), true) = (m["id"].as_str(), v["timestamp"].as_str().and_then(parse_time), v["type"] == "assistant") else { return };
            let cwd = v["cwd"].as_str().unwrap_or("");
            let yer = places.entry(cwd.to_string()).or_insert_with(|| place(roots, names, cwd)).clone();
            for c in m["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "tool_use") {
                let Some((server, name)) = c["name"].as_str().and_then(|n| n.strip_prefix("mcp__")).and_then(|n| n.split_once("__")) else { continue };
                let call = c["id"].as_str().unwrap_or("").to_string();
                if !server.starts_with("SAP-") || !called.insert(call.clone()) {
                    continue;
                }
                *calls.entry((yer.clone(), server.into(), ms.div_euclid(HOUR_MS) * HOUR_MS)).or_default() += 1;
                if let Some((islem, nesne, tasima)) = change(name, &c["input"]) {
                    let oturum = v["sessionId"].as_str().unwrap_or("").to_string();
                    changes.push(Change { id: call, oturum, yer: yer.clone(), sunucu: server.into(), ms, islem, nesne, tasima, hata: false });
                }
            }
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
            let (unit, cached) = price(model, inp + read + write);
            let agirlik = unit * (inp as f64 + 5.0 * out as f64 + cached * read as f64 + 2.0 * hour_write as f64 + 1.25 * (write - hour_write) as f64);
            let oturum = v["sessionId"].as_str().unwrap_or("").to_string();
            seen.insert(id.to_string(), Entry { oturum, yer, model: model.into(), ms, token, onbellek: read, agirlik });
        });
    }
    let entries: Vec<Entry> = seen.into_values().collect();
    tool.satirlar = group(entries.iter());
    tool.oturumlar = sessions(&entries);
    for s in &mut tool.oturumlar {
        s.devam = roots.first().zip(started.get(&s.id)).is_some_and(|(r, d)| project_dir(&r.join(&s.yer)).eq_ignore_ascii_case(d));
    }
    tool.cagrilar = calls.into_iter().map(|((yer, sunucu, saat_ms), adet)| Calls { yer, sunucu, saat_ms, adet }).collect();
    tool.cagrilar.sort_by(|a, b| (a.saat_ms, &a.yer, &a.sunucu).cmp(&(b.saat_ms, &b.yer, &b.sunucu)));
    tool.degisiklikler = changes.into_iter().map(|c| Change { hata: failed.contains(&c.id), ..c }).collect();
    tool.degisiklikler.sort_by_key(|c| -c.ms);
    tool.var = !tool.satirlar.is_empty() || !tool.limitler.is_empty();
    tool
}

fn codex(roots: &[PathBuf], names: &Names, dir: &Path) -> Tool {
    let mut tool = Tool { ad: "Codex", ..Default::default() };
    let mut files = vec![];
    logs(&dir.join("sessions"), &mut files);
    logs(&dir.join("archived_sessions"), &mut files);
    let mut entries = vec![];
    let mut last: Option<(i64, Value)> = None;
    for f in files {
        let oturum = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let (mut yer, mut model, mut total) = (place(roots, names, ""), "?".to_string(), 0);
        each_line(&f, &["\"token_count\"", "\"turn_context\"", "\"session_meta\""], |v| {
            let p = &v["payload"];
            if v["type"] == "session_meta" || v["type"] == "turn_context" {
                if let Some(c) = p["cwd"].as_str() {
                    yer = place(roots, names, c);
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
            entries.push(Entry { oturum: oturum.clone(), yer: yer.clone(), model: model.clone(), ms, token: inp + out, onbellek: cached.min(inp), agirlik });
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
            tool.limitler.push(Limit { ad, yuzde: p, sifirlanma_ms: w["resets_at"].as_i64().map(|s| s * 1000), sure_ms: w["window_minutes"].as_i64().map(|m| m * 60_000) });
        }
        tool.limit_zamani_ms = Some(ms);
    }
    tool.satirlar = group(entries.iter());
    tool.oturumlar = sessions(&entries);
    tool.var = !tool.satirlar.is_empty() || !tool.limitler.is_empty();
    tool
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

pub fn read(roots: &[PathBuf], names: &Names) -> Vec<Tool> {
    // İki program da klasörünü ortam değişkeniyle değiştirmeye izin verir.
    let custom = std::env::var("CLAUDE_CONFIG_DIR").ok().map(PathBuf::from);
    let config = custom.clone().unwrap_or_else(home).join(".claude.json");
    let claude_dir = custom.unwrap_or_else(|| home().join(".claude"));
    let codex_dir = std::env::var("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".codex"));
    vec![claude(roots, names, &claude_dir, &config), codex(roots, names, &codex_dir)]
}

/// Terminalde çalışan Claude Code: kendi kurulumu, npm veya PATH'teki (ör. winget).
pub fn claude_cli() -> Option<PathBuf> {
    let npm = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("npm").join("claude.cmd");
    let path = std::env::var_os("PATH").unwrap_or_default();
    [home().join(".local").join("bin").join("claude.exe"), npm].into_iter()
        .chain(std::env::split_paths(&path).flat_map(|d| [d.join("claude.exe"), d.join("claude.cmd")]))
        .find(|p| p.is_file())
}

fn claude_exe() -> Option<PathBuf> {
    if let Some(p) = claude_cli() {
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
        let yok = Names::new();
        let t = claude(std::slice::from_ref(&mcp), &yok, &d.0.join("c"), &d.0.join(".claude.json"));
        let yerler: Vec<_> = t.satirlar.iter().map(|r| (r.yer.as_str(), r.istek, r.token)).collect();
        assert_eq!(yerler, [("Diğer klasörler", 1, 134), ("MCP klasörü", 1, 134), ("Ornek", 1, 134), ("SAP Kokpit", 1, 134)]);
        assert!(t.satirlar.iter().all(|r| r.onbellek == 100));
        assert_eq!(t.satirlar[0].agirlik, 4.0 * (10.0 + 20.0 + 5.0 + 40.0)); // tanınmayan model: Opus oranı
        assert_eq!(t.satirlar[0].saat_ms, 1_798_182_000_000);
        // Arayüz bu adla okur.
        assert_eq!(serde_json::to_value(&t).unwrap()["satirlar"][0]["saatMs"], 1_798_182_000_000i64);
        assert_eq!((t.plan.as_str(), t.limit_zamani_ms, t.var), ("Pro", Some(5), true));
        assert_eq!(t.limitler.iter().map(|l| (l.ad.as_str(), l.yuzde, l.sifirlanma_ms)).collect::<Vec<_>>(),
            [("Oturum (5 saat)", 8.0, Some(1000)), ("Haftalık", 67.0, None), ("Haftalık · Opus", 3.0, None)]);
        assert_eq!(t.urunler, [("Sohbet (claude.ai)".to_string(), 48.0)]);
        assert!(!serde_json::to_string(&t).unwrap().contains("GIZLI"));

        // Başka hesaba geçilmişse eski limitler gösterilmez.
        let s = fs::read_to_string(d.0.join(".claude.json")).unwrap().replacen("\"accountUuid\":\"a\"", "\"accountUuid\":\"b\"", 1);
        fs::write(d.0.join(".claude.json"), s).unwrap();
        assert!(claude(std::slice::from_ref(&mcp), &yok, &d.0.join("yok"), &d.0.join(".claude.json")).limitler.is_empty());
        assert!(!claude(std::slice::from_ref(&mcp), &yok, &d.0.join("yok"), &d.0.join("yok")).var);
    }

    #[test]
    fn tasinan_klasordeki_eski_oturumlar_musterisine_sayilir() {
        let kokler = [PathBuf::from(r"D:\Yeni"), PathBuf::from(r"C:\MCP")];
        let adlar = Names::from([("eski".into(), "Yeni-Ad".into())]);
        let p = |cwd| place(&kokler, &adlar, cwd);
        assert_eq!((p(r"D:\Yeni\a"), p(r"c:\mcp\Eski\app"), p(r"C:\MCP")), ("a".into(), "Yeni-Ad".into(), "MCP klasörü".into()));
        assert_eq!((p(r"C:\MCP2\a"), place(&[PathBuf::new()], &adlar, r"C:\x")), ("Diğer klasörler".into(), "Diğer klasörler".into()));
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
        let t = codex(std::slice::from_ref(&d.0), &Names::new(), &d.0.join("x"));
        assert_eq!((t.oturumlar.len(), t.oturumlar[0].id.as_str(), t.oturumlar[0].istek), (1, "rollout-1", 2));
        assert_eq!((t.satirlar.len(), t.satirlar[0].istek, t.satirlar[0].token), (1, 2, 220));
        assert_eq!((t.satirlar[0].onbellek, t.oturumlar[0].onbellek), (120, 120));
        assert_eq!((t.satirlar[0].yer.as_str(), t.satirlar[0].model.as_str(), t.satirlar[0].agirlik), ("Ornek", "g1", 2.0 * 126.0));
        assert_eq!(t.limitler, [
            Limit { ad: "Oturum (5 saat)".into(), yuzde: 7.5, sifirlanma_ms: Some(1_000_000), sure_ms: Some(5 * HOUR_MS) },
            Limit { ad: "Haftalık".into(), yuzde: 40.0, sifirlanma_ms: Some(2_000_000), sure_ms: Some(168 * HOUR_MS) }]);
        assert_eq!(t.plan, "Plus");
        assert!(!codex(std::slice::from_ref(&d.0), &Names::new(), &d.0.join("yok")).var);
    }

    #[test]
    fn model_fiyati_paya_yansir() {
        let p = |m: &str| price(m, 1000);
        assert_eq!(p("claude-opus-5-6"), (4.0, 0.05));
        assert_eq!(p("claude-opus-4-8"), (5.0, 0.1));
        assert_eq!(p("claude-sonnet-5-6"), (2.0, 0.05));
        assert_eq!(p("claude-haiku-4-5"), (1.0, 0.1));
        assert_eq!((p("claude-haiku-5-5").0, price("claude-haiku-5-5", 100_001).0), (0.1, 0.5));
        assert_eq!(p("claude-fable-5-2"), (8.0, 0.025));
    }

    #[test]
    fn degisiklik_cagrilari_ayirt_edilir() {
        let c = |tool: &str, input: &str| change(tool, &serde_json::from_str(input).unwrap()).map(|(a, b, t)| format!("{a}|{b}|{t}"));
        let s = |i: &str| c("SAP", i);
        assert_eq!(s(r#"{"action":"edit","target":"EDITSOURCE","params":{"object_url":"/sap/bc/adt/programs/programs/zfoo/source/main","old_string":"GIZLI","transport":"DEVK1"}}"#).unwrap(), "Değişiklik|ZFOO|DEVK1");
        assert_eq!(s(r#"{"action":"edit","target":"INCL ZFOO_TOP","params":{"source":"GIZLI"}}"#).unwrap(), "Değişiklik|INCL ZFOO_TOP|");
        assert_eq!(s(r#"{"action":"create","target":"OBJECT","params":{"name":"ZCL_X"}}"#).unwrap(), "Oluşturma|ZCL_X|");
        assert_eq!(s(r#"{"action":"edit","target":"ACTIVATE_MULTI","params":{"objects":[{"name":"ZA"},{"object_url":"/sap/bc/adt/oo/classes/%2fabc%2fcl/includes/testclasses"}]}}"#).unwrap(), "Aktivasyon|ZA, /ABC/CL|");
        for i in [r#"{"action":"edit","target":"LOCK","params":{"object_url":"x"}}"#, r#"{"action":"query","params":{"sql":"x","transport":"T"}}"#, r#"{"action":"system","params":{"type":"info"}}"#, "{}"] {
            assert_eq!(s(i), None, "{i}");
        }
        assert_eq!(c("abap_object_edit_file", r#"{"objectIdentifier":{"name":"ZI_X"},"transportNumber":"T1"}"#).unwrap(), "Değişiklik|ZI_X|T1");
        assert_eq!(c("abap_object_activate", r#"{"objectIdentifiers":["ZA","ZB"]}"#).unwrap(), "Aktivasyon|ZA, ZB|");
        for t in ["abap_object_read_file", "abap_object_get_creatable_type_detail", "abap_object_validate_creation", "abap_transport_get_request"] {
            assert_eq!(c(t, r#"{"objectIdentifier":"X"}"#), None, "{t}");
        }
    }

    #[test]
    fn cagri_ve_sohbetler_sayilir() {
        let d = Gecici::new("cagri");
        let cwd = d.0.join("eski").to_string_lossy().replace('\\', "\\\\");
        let satir = |id: &str, arac: &str, cagri: &str| format!(
            r#"{{"type":"assistant","sessionId":"S1","timestamp":"2026-12-25T07:11:48.286Z","cwd":"{cwd}","message":{{"id":"{id}","model":"claude-opus-5-6","content":[{{"type":"tool_use","id":"{cagri}","name":"{arac}","input":{{"action":"edit","target":"PROG ZX","params":{{"source":"GIZLI"}}}}}}],"usage":{{"input_tokens":10}}}}}}"#);
        yaz(&d.0, "c/projects/p/a.jsonl", &[
            satir("1", "mcp__SAP-Dev__SAP", "t1"), satir("1", "mcp__SAP-Dev__SAP", "t2"), satir("2", "mcp__SAP-Dev__SAP", "t1"), satir("3", "mcp__baska__x", "t3"),
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"GIZLI"}]}}"#.into(),
        ]);
        let names = Names::from([("eski".to_string(), "Yeni".to_string())]);
        let t = claude(std::slice::from_ref(&d.0), &names, &d.0.join("c"), &d.0.join("yok"));
        assert_eq!(t.cagrilar, [Calls { yer: "Yeni".into(), sunucu: "SAP-Dev".into(), saat_ms: 1_798_182_000_000, adet: 2 }]);
        assert_eq!(t.degisiklikler.iter().map(|c| (c.id.as_str(), c.oturum.as_str(), c.nesne.as_str(), c.hata)).collect::<Vec<_>>(), [("t1", "S1", "PROG ZX", false), ("t2", "S1", "PROG ZX", true)]);
        assert_eq!((t.oturumlar.len(), t.oturumlar[0].istek, t.oturumlar[0].yer.as_str()), (1, 3, "Yeni"));
        assert!(!serde_json::to_string(&t).unwrap().contains("GIZLI"));
    }

    #[test]
    fn sohbet_basladigi_klasorde_surdurulur() {
        let d = Gecici::new("devam");
        std::fs::create_dir_all(d.0.join("A")).unwrap();
        let cwd = d.0.join("A").to_string_lossy().replace('\\', "\\\\");
        let satir = |id: &str| format!(r#"{{"type":"assistant","sessionId":"{id}","timestamp":"2026-12-25T07:11:48.286Z","cwd":"{cwd}","message":{{"id":"{id}","model":"m","usage":{{"input_tokens":10}}}}}}"#);
        yaz(&d.0, &format!("c/projects/{}/S1.jsonl", project_dir(&d.0.join("A"))), &[satir("S1")]);
        yaz(&d.0, "c/projects/baska/S2.jsonl", &[satir("S2")]);
        let t = claude(std::slice::from_ref(&d.0), &Names::new(), &d.0.join("c"), &d.0.join("yok"));
        let mut l: Vec<_> = t.oturumlar.iter().map(|s| (s.id.as_str(), s.yer.as_str(), s.devam)).collect();
        l.sort_unstable();
        assert_eq!(l, [("S1", "A", true), ("S2", "A", false)]);
    }

    /// Bu bilgisayardaki gerçek kayıtlar: `cargo test -- --ignored gercek --nocapture`
    #[test]
    #[ignore]
    fn gercek_kayitlar_okunur() {
        let yenile = Instant::now();
        println!("tazele: {:?} {:?}", refresh_claude(), yenile.elapsed());
        let t = Instant::now();
        for a in read(&[PathBuf::from(std::env::var("SAP_KOKPIT_MCP").unwrap())], &Names::new()) {
            let mut yer: HashMap<&str, (u32, u64)> = HashMap::new();
            for r in &a.satirlar {
                let y = yer.entry(&r.yer).or_default();
                y.0 += r.istek;
                y.1 += r.token;
            }
            println!("{} {} {:?} {:?} {:?} {yer:?} oturum {} (sürdürülebilir {}) çağrı {} değişiklik {}", a.ad, a.plan, a.limitler, a.urunler, a.limit_zamani_ms, a.oturumlar.len(), a.oturumlar.iter().filter(|o| o.devam).count(), a.cagrilar.iter().map(|c| c.adet).sum::<u32>(), a.degisiklikler.len());
            let mut tur: HashMap<(&str, bool), u32> = HashMap::new();
            a.degisiklikler.iter().for_each(|c| *tur.entry((&c.islem, c.nesne.is_empty())).or_default() += 1);
            println!("{tur:?}");
        }
        println!("okuma: {:?}", t.elapsed());
    }
}
