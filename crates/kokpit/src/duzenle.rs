//! Var olan bağlantıyı ve müşteriyi düzenleme / silme.
//!
//! Dosyalar değişmeden önce yedeklenir. Müşteri klasörü kalıcı silinmez, Geri Dönüşüm Kutusu'na gider.
//! Kasa işlemleri en sona bırakılır: olmazsa iş yine tamamlanmış sayılır ve nedeni uyarı olarak döner.

use crate::sistem::{check_client, check_language, check_sid, copy_vsp, find_vsp, folder_name, normalize_url, pretty, set_address, set_client, set_language, upper_tr, write};
use crate::{adt, ayar, dosya, kit, musteri, son};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const IN_USE: &str = "Klasör şu anda kullanımda. Bu müşterinin VS Code penceresini, Claude oturumlarını ve klasörü gösteren pencereleri kapatıp yeniden deneyin.";

#[derive(Deserialize, Clone)]
pub struct EditSystem {
    /// MCP sunucusunun adı (ör. SAP-Dev).
    pub ad: String,
    pub url: String,
    pub client: String,
    /// Boşsa sistem kimliği denetlenmez (--expect kaldırılır).
    pub sid: String,
    /// SAP oturum dili; boşsa değişmez.
    #[serde(default)]
    pub dil: String,
}

#[derive(Deserialize, Clone)]
pub struct EditCustomer {
    pub ad: String,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Done {
    /// Müşterinin (yeni) klasör adı.
    pub id: String,
    pub uyari: Option<String>,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = dosya::read_text(path).ok_or_else(|| format!("{name} okunamadı."))?;
    serde_json::from_str(&text).map_err(|_| format!("{name} yorum veya hata içeriyor; önce o düzeltilmeli."))
}

fn has_arg(mcp: &Value, system: &str, flag: &str) -> bool {
    mcp["mcpServers"][system]["args"].as_array().is_some_and(|a| a.iter().any(|x| x == flag))
}

fn join_warnings(list: Vec<String>) -> Option<String> {
    (!list.is_empty()).then(|| list.join(" "))
}

/// Kasa kaydını bu bağlantıdan başka kullanan var mı?
fn target_shared(mcp_dir: &Path, id: &str, system: &str, target: &str) -> bool {
    musteri::scan(mcp_dir)
        .iter()
        .flat_map(|c| c.systems.iter().map(move |s| (c, s)))
        .any(|(c, s)| (c.id != id || s.name != system) && s.cred_target.as_deref() == Some(target))
}

/// Bağlantıyı siler. .env'deki adres yalnızca bu bağlantıya aitse boşaltılır.
pub fn delete_system(mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, forget: impl Fn(&str) -> Result<(), String>) -> Result<Done, String> {
    let c = musteri::find(mcp_dir, id)?;
    let s = musteri::find_system(&c, system)?;
    if s.launcher == adt::LAUNCHER {
        let forget_target = s.cred_target.filter(|t| s.cred_saved && !target_shared(mcp_dir, id, system, t));
        adt::remove_system(mcp_dir, kokpit_dir, id, system)?;
        return Ok(Done { id: id.into(), uyari: forget_target.and_then(|t| forget(&t).err()) });
    }
    let dir = mcp_dir.join(id);
    let (path, env) = (dir.join(".mcp.json"), dir.join(".env"));
    let mut mcp = read_json(&path)?;
    let clear_env = env.exists()
        && !has_arg(&mcp, system, "--url")
        && !c.systems.iter().any(|o| o.name != system && !has_arg(&mcp, &o.name, "--url"));
    if clear_env && dosya::read_env(&env).has_plain_password {
        return Err(".env dosyasında açık şifre var. Önce .env dosyasındaki şifre satırını silin.".into());
    }
    let forget_target = s.cred_target.filter(|t| s.cred_saved && !target_shared(mcp_dir, id, system, t));

    // shift_remove: kalan sunucuların sırası değişmesin.
    mcp["mcpServers"].as_object_mut().ok_or("mcpServers yok")?.shift_remove(system);
    dosya::backup(kokpit_dir, id, &path)?;
    if clear_env {
        dosya::backup(kokpit_dir, id, &env)?;
    }
    write(&path, &pretty(&mcp))?;

    let mut warnings = Vec::new();
    if clear_env {
        for k in ["SAP_URL", "SAP_CLIENT", "SAP_USER"] {
            if let Err(e) = dosya::set_env_value(&env, k, "") {
                warnings.push(e);
                break;
            }
        }
    }
    let settings = dir.join(".claude").join("settings.local.json");
    if let Ok(mut v) = read_json(&settings) {
        if let Some(l) = v["enabledMcpjsonServers"].as_array_mut() {
            l.retain(|x| x != system);
            let _ = write(&settings, &pretty(&v));
        }
    }
    // Yalnızca Kokpit'in yazdığı bağlantı satırı silinir, elle yazılmış kurallar kalır.
    edit_text(&dir.join("CLAUDE.md"), |md| {
        let mut own = vec![format!("- Bağlantı: MCP sunucusu `{system}`"), format!("- Ek bağlantı: MCP sunucusu `{system}`")];
        // Son ADT'siz bağlantı da gittiyse "yalnızca okur" kuralı sonradan eklenecek ADT'li sisteme kalmasın.
        if s.launcher == musteri::RFC && c.systems.len() == 1 {
            own.push(crate::sistem::RFC_LINE.into());
        }
        md.split_inclusive('\n').filter(|l| !own.iter().any(|o| l.starts_with(o.as_str()))).collect()
    });
    if let Some(e) = forget_target.and_then(|t| forget(&t).err()) {
        warnings.push(e);
    }
    Ok(Done { id: id.into(), uyari: join_warnings(warnings) })
}

/// Metin dosyasını değiştirir; bağlantı için şart olmayan dosyalarda kullanılır, hata işi durdurmaz.
fn edit_text(path: &Path, f: impl Fn(&str) -> String) {
    if let Some(old) = dosya::read_text(path) {
        let new = f(&old);
        if new != old {
            let _ = write(path, &new);
        }
    }
}

fn check_server_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    if ok { Ok(()) } else { Err("Bağlantı adı yalnızca İngilizce harf, rakam, - ve _ içerebilir (ör. SAP-Dev).".into()) }
}

/// Bağlantının adını, adresini, client'ını ve SID'ini değiştirir.
pub fn update_system(
    mcp_dir: &Path, kokpit_dir: &Path, id: &str, system: &str, r: &EditSystem,
    move_password: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<Done, String> {
    // Önce her şey denetlenir: yarısı değişmiş bir bağlantı kalmasın.
    let c = musteri::find(mcp_dir, id)?;
    let s = musteri::find_system(&c, system)?;
    let (name, client, sid) = (r.ad.trim(), r.client.trim(), r.sid.trim().to_uppercase());
    check_server_name(name)?;
    check_client(client)?;
    check_sid(&sid)?;
    let lang = if r.dil.trim().is_empty() { s.dil.clone() } else { check_language(&r.dil)? };
    let url = normalize_url(&r.url)?;
    let same_url = |u: &str| normalize_url(u).is_ok_and(|u| u.eq_ignore_ascii_case(&url));
    if let Some(o) = c.systems.iter().find(|o| o.name != system && same_url(&o.url) && o.client == client) {
        return Err(format!("Bu sistem zaten ekli: {} · {}", c.id, o.name));
    }
    // Canlı sistemin adı onay penceresini belirler; ad değişince onay kaybolmasın.
    if kasa::is_live(system) && !kasa::is_live(name) {
        return Err("Bu canlı bir sistem; adında Canlı veya Prod kalmalı. Yoksa bağlanırken onay sorulmaz.".into());
    }
    if s.launcher == adt::LAUNCHER {
        if name != system || sid != s.sid {
            return Err("sap-adt ile bağlanan sistemde yalnızca adres, client ve dil değiştirilebilir.".into());
        }
        if !same_url(&s.url) {
            adt::set_address(mcp_dir, kokpit_dir, id, system, &url)?;
        }
        if s.client != client {
            adt::set_client(mcp_dir, kokpit_dir, id, system, client)?;
        }
        if s.dil != lang {
            set_language(mcp_dir, kokpit_dir, id, system, &lang)?;
        }
        return Ok(Done { id: id.into(), uyari: None });
    }
    let dir = mcp_dir.join(id);
    let path = dir.join(".mcp.json");
    let mcp = read_json(&path)?;
    let servers = mcp["mcpServers"].as_object().ok_or("mcpServers yok")?;
    if servers.keys().any(|k| k != system && k.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} adında bir bağlantı zaten var."));
    }
    let (new_url, new_client) = (!same_url(&s.url), s.client != client);
    if (new_url || new_client) && !has_arg(&mcp, system, "--url") && dosya::read_env(&dir.join(".env")).has_plain_password {
        return Err(".env dosyasında açık şifre var. Önce şifreyi Windows kasasına girin, sonra .env dosyasındaki şifre satırını silin.".into());
    }

    if new_url {
        set_address(mcp_dir, kokpit_dir, id, system, &url)?;
    }
    if new_client {
        set_client(mcp_dir, kokpit_dir, id, system, client)?;
    }
    if s.dil != lang {
        set_language(mcp_dir, kokpit_dir, id, system, &lang)?;
    }
    if name == system && sid == s.sid {
        return Ok(Done { id: id.into(), uyari: None });
    }

    let mut mcp = read_json(&path)?;
    let args = mcp["mcpServers"][system]["args"].as_array_mut().ok_or("Sunucunun args listesi yok")?;
    if sid != s.sid {
        set_expect(args, &sid, client);
    }
    // Kasa kaydının adı bağlantı adını izler; ortak veya elle verilmiş kayıt olduğu gibi kalır.
    let (old_target, new_target) = (kasa::target(id, system), kasa::target(id, name));
    let moves = name != system && s.cred_target.as_deref() == Some(old_target.as_str()) && !target_shared(mcp_dir, id, system, &old_target);
    if moves {
        for a in args.iter_mut().filter(|a| **a == old_target.as_str()) {
            *a = json!(new_target);
        }
    }
    if name != system {
        let servers = mcp["mcpServers"].as_object_mut().ok_or("mcpServers yok")?;
        *servers = std::mem::take(servers).into_iter().map(|(k, v)| (if k == system { name.to_string() } else { k }, v)).collect();
    }
    dosya::backup(kokpit_dir, id, &path)?;
    write(&path, &pretty(&mcp))?;

    if name != system {
        // İzin kuralları (mcp__SAP-Dev__...) da yeni adı izlesin, yoksa yasaklar boşa düşer.
        for f in ["settings.local.json", "settings.json"] {
            edit_text(&dir.join(".claude").join(f), |t| {
                t.replace(&format!("\"{system}\""), &format!("\"{name}\""))
                    .replace(&format!("\"mcp__{system}\""), &format!("\"mcp__{name}\""))
                    .replace(&format!("mcp__{system}__"), &format!("mcp__{name}__"))
            });
        }
        edit_text(&dir.join("CLAUDE.md"), |t| {
            let t = t.replace(&format!("`{system}`"), &format!("`{name}`"));
            if moves { t.replace(&format!("`{old_target}`"), &format!("`{new_target}`")) } else { t }
        });
    }
    let uyari = if moves && s.cred_saved { move_password(&old_target, &new_target).err() } else { None };
    Ok(Done { id: id.into(), uyari })
}

/// --expect SID[.CLIENT][/KULLANICI] değerini ayarlar; SID boşsa bayrağı kaldırır.
fn set_expect(args: &mut Vec<Value>, sid: &str, client: &str) {
    let at = args.iter().position(|a| a == "--expect").filter(|i| i + 1 < args.len());
    match at {
        Some(i) if sid.is_empty() => {
            args.drain(i..=i + 1);
        }
        Some(i) => {
            let user = args[i + 1].as_str().and_then(|v| v.split_once('/')).map(|(_, u)| format!("/{u}")).unwrap_or_default();
            args[i + 1] = json!(format!("{sid}.{client}{user}"));
        }
        None if sid.is_empty() => {}
        None => args.extend([json!("--expect"), json!(format!("{sid}.{client}"))]),
    }
}

/// JSON içindeki tüm metinleri dolaşır.
fn walk(v: &mut Value, f: &mut impl FnMut(&mut String)) {
    match v {
        Value::String(s) => f(s),
        Value::Array(l) => l.iter_mut().for_each(|x| walk(x, f)),
        Value::Object(m) => m.values_mut().for_each(|x| walk(x, f)),
        _ => {}
    }
}

/// `prefix` ile (büyük/küçük harf ayırmadan) başlıyorsa kalanı döner.
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len()).filter(|p| p.to_lowercase() == prefix.to_lowercase()).map(|_| &s[prefix.len()..])
}

/// Bu müşterinin dosyalarını (ör. ortak vsp.exe) veya kasa kaydını kullanan başka müşteri varsa işlemi durdurur.
fn check_not_shared(mcp_dir: &Path, id: &str) -> Result<(), String> {
    let (dir, target) = (format!("{}\\", mcp_dir.join(id).display()), kasa::target(id, ""));
    let mut users = Vec::new();
    for c in musteri::scan(mcp_dir).iter().filter(|c| c.id != id) {
        let mut v = dosya::read_text(&mcp_dir.join(&c.id).join(".mcp.json")).and_then(|t| dosya::parse_jsonc(&t)).unwrap_or(Value::Null);
        let mut hit = false;
        walk(&mut v, &mut |s| hit |= strip_prefix_ci(&s.replace('/', "\\"), &dir).is_some() || strip_prefix_ci(s, &target).is_some());
        if hit {
            users.push(c.id.clone());
        }
    }
    if users.is_empty() {
        return Ok(());
    }
    Err(format!("{} bu müşterinin dosyalarını veya şifresini kullanıyor. Önce onun .mcp.json dosyası düzeltilmeli.", users.join(", ")))
}

/// Müşteri klasörünü Geri Dönüşüm Kutusu'na taşır ve kasadaki şifrelerini siler. `saved`: kasadaki kayıt adları.
pub fn delete_customer(
    mcp_dir: &Path, kokpit_dir: &Path, id: &str, saved: &[String],
    trash: impl Fn(&Path) -> Result<(), String>, forget: impl Fn(&str) -> Result<(), String>,
) -> Result<Done, String> {
    musteri::find(mcp_dir, id)?;
    check_not_shared(mcp_dir, id)?;
    let dir = mcp_dir.join(id);
    // Açık dosya varsa klasörün adı değişmez. Böylece yarısı silinmiş bir klasör kalmaz.
    let probe = mcp_dir.join(format!(".{id}.kokpit-silinecek"));
    fs::rename(&dir, &probe).map_err(|_| IN_USE)?;
    fs::rename(&probe, &dir).map_err(|e| format!("Klasörün adı {} olarak kaldı: {e}", probe.display()))?;
    // Yeni müşteriler vsp.exe'yi var olan bir klasörden kopyalar; sonuncusu da gitmesin.
    if let Some(vsp) = find_vsp(mcp_dir).filter(|_| !has_other_vsp(mcp_dir, id)) {
        copy_vsp(&vsp, kokpit_dir)?;
    }
    kit::unlink(&dir)?;
    trash(&dir)?;
    if dir.exists() {
        return Err("Klasör silinemedi.".into());
    }
    let prefix = kasa::target(id, "");
    let failed: Vec<_> = saved.iter().filter(|t| strip_prefix_ci(t, &prefix).is_some()).filter(|t| forget(t).is_err()).cloned().collect();
    let mut warnings: Vec<String> = (!failed.is_empty()).then(|| format!("Kasadan silinemeyen şifreler: {}.", failed.join(", "))).into_iter().collect();
    // Aynı adla sonradan eklenen müşteri eski kural istisnalarını almasın.
    warnings.extend(ayar::move_customer(kokpit_dir, id, None).err());
    let _ = son::move_customer(kokpit_dir, id, None);
    Ok(Done { id: id.into(), uyari: join_warnings(warnings) })
}

fn has_other_vsp(mcp_dir: &Path, id: &str) -> bool {
    fs::read_dir(mcp_dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| !e.file_name().eq_ignore_ascii_case(id) && e.path().join("tools").join("vsp").join("vsp.exe").is_file())
}

/// Klasörü Geri Dönüşüm Kutusu'na gönderir. Kutu kullanılamıyorsa Windows kalıcı silmeden önce sorar.
pub fn recycle(dir: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};
    // Liste çift sıfırla biter.
    let from: Vec<u16> = dir.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING) as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted != 0 {
        return Err(format!("Klasör Geri Dönüşüm Kutusu'na taşınamadı (kod {code})."));
    }
    Ok(())
}

/// Pencere başlığındaki `[AD - CLOUD]` bölümünün adını yeniler; "- CLOUD", "- MÜŞTERİ" gibi ekler ve kalan başlık korunur.
fn new_title(title: &str, name: &str) -> String {
    let (before, label, after) = match title.split_once('[').and_then(|(b, r)| r.split_once(']').map(|(l, a)| (b, l, a))) {
        Some(x) => x,
        None => ("", "", if title.is_empty() { " ${activeEditorShort}" } else { title }),
    };
    let suffix = label.split(" - ").skip(1).skip_while(|p| !["MÜŞTERİ", "MUSTERI", "CLOUD"].contains(&p.trim()));
    let label: Vec<String> = std::iter::once(upper_tr(&name.replace(['[', ']'], ""))).chain(suffix.map(String::from)).collect();
    let gap = if after.is_empty() || after.starts_with(' ') { "" } else { " " };
    format!("{before}[{}]{gap}{after}", label.join(" - "))
}

/// Müşterinin adını değiştirir (klasör, workspace, kasa kayıtları, kural istisnaları).
pub fn update_customer(
    mcp_dir: &Path, kokpit_dir: &Path, id: &str, r: &EditCustomer, saved: &[String],
    move_password: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<Done, String> {
    musteri::find(mcp_dir, id)?;
    let folder = folder_name(&r.ad)?;
    // Yalnızca harf büyüklüğü veya Türkçe harf farkı varsa klasör aynı kalır, pencere başlığı değişir.
    let new_id = if folder.eq_ignore_ascii_case(id) { id.to_string() } else { folder };
    let name = r.ad.trim();
    let (dir, new_dir) = (mcp_dir.join(id), mcp_dir.join(&new_id));
    let renamed = new_id != id;
    if name == id {
        return Ok(Done { id: new_id, uyari: None });
    }
    if kasa::is_live_system(id, "") && !kasa::is_live_system(&new_id, "") {
        return Err("Bu müşterinin adı sistemlerini canlı olarak işaretliyor; yeni adda da Canlı geçmeli. Yoksa bağlanırken onay sorulmaz.".into());
    }
    if renamed {
        if new_dir.exists() {
            return Err(format!("{new_id} adında bir müşteri veya klasör zaten var."));
        }
        check_not_shared(mcp_dir, id)?;
    }

    // Yeni içerikler önce bellekte hazırlanır: (eski ad, yeni ad, eski metin, yeni metin)
    let ws_path = musteri::workspace_file(&dir).ok_or("Workspace dosyası (.code-workspace) yok.")?;
    let ws_name = ws_path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut ws = read_json(&ws_path)?;
    if !ws.is_object() {
        return Err("Workspace dosyası geçerli değil.".into());
    }
    if !ws["settings"].is_object() {
        ws["settings"] = json!({});
    }
    let title = new_title(ws["settings"]["window.title"].as_str().unwrap_or(""), name);
    ws["settings"]["window.title"] = json!(title);
    let new_ws = if ws_name.eq_ignore_ascii_case(&format!("{id}.code-workspace")) { format!("{new_id}.code-workspace") } else { ws_name.clone() };
    let old_text = |f: &str| fs::read_to_string(dir.join(f)).map_err(|e| format!("{f} okunamadı: {e}"));
    let mut files = vec![(ws_name.clone(), new_ws, old_text(&ws_name)?, pretty(&ws))];
    let (old_target, new_target) = (kasa::target(id, ""), kasa::target(&new_id, ""));
    if renamed {
        let (from, to) = (dir.display().to_string(), new_dir.display().to_string());
        // config.json'da saklanan sertifikanın yolu vardır.
        for f in [".mcp.json", ".claude/settings.local.json", ".sap-adt/config.json"] {
            if !dir.join(f).exists() {
                continue;
            }
            let mut v = match read_json(&dir.join(f)) {
                Ok(v) => v,
                Err(e) if f == ".mcp.json" => return Err(e),
                Err(_) => continue,
            };
            walk(&mut v, &mut |s| {
                if let Some(rest) = strip_prefix_ci(s, &from).filter(|r| r.is_empty() || r.starts_with(['\\', '/'])) {
                    *s = format!("{to}{rest}");
                } else if let Some(rest) = strip_prefix_ci(s, &old_target) {
                    *s = format!("{new_target}{rest}");
                }
            });
            // sap-adt başlatıcısı müşterinin adını ayrı bir argüman olarak alır.
            for srv in v["mcpServers"].as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
                if let Some(a) = srv["args"].as_array_mut().filter(|a| a.len() > 1 && a[0] == "--sap-adt" && a[1] == id) {
                    a[1] = json!(new_id);
                }
            }
            files.push((f.into(), f.into(), old_text(f)?, pretty(&v)));
        }
    }
    if dir.join("CLAUDE.md").exists() {
        let old = old_text("CLAUDE.md")?;
        let mut new = old.replace(&format!("`{old_target}"), &format!("`{new_target}"));
        if let Some(rest) = new.strip_prefix(&format!("# {id}:")) {
            new = format!("# {new_id}:{rest}");
        }
        files.push(("CLAUDE.md".into(), "CLAUDE.md".into(), old, new));
    }
    for f in ["AGENTS.md", "GEMINI.md"] {
        if dir.join(f).exists() {
            let old = old_text(f)?;
            let first = old.lines().next().unwrap_or("");
            if first == format!("# {id}") {
                let new = format!("# {new_id}{}", &old[first.len()..]);
                files.push((f.into(), f.into(), old, new));
            }
        }
    }

    for f in [&ws_name, ".mcp.json"] {
        if files.iter().any(|x| x.0 == *f) {
            dosya::backup(kokpit_dir, id, &dir.join(f))?;
        }
    }
    if renamed {
        fs::rename(&dir, &new_dir).map_err(|_| IN_USE)?;
    }
    let result = files.iter().filter(|(a, b, old, new)| a != b || old != new).try_for_each(|(from, to, _, new)| {
        write(&new_dir.join(to), new)?;
        if from != to {
            fs::remove_file(new_dir.join(from)).map_err(|e| format!("{from} silinemedi: {e}"))?;
        }
        Ok(())
    });
    if let Err(e) = result {
        // Hepsini eski hâline döndür.
        for (from, to, old, _) in &files {
            let _ = dosya::write_safe(&new_dir.join(from), old);
            if from != to {
                let _ = fs::remove_file(new_dir.join(to));
            }
        }
        if renamed {
            fs::rename(&new_dir, &dir).map_err(|e2| format!("{e} Klasörün adı {new_id} olarak kaldı: {e2}"))?;
        }
        return Err(e);
    }

    let mut warnings = Vec::new();
    if renamed {
        move_backups(&kokpit_dir.join("yedek"), id, &new_id);
        for t in saved {
            if let Some(rest) = strip_prefix_ci(t, &old_target) {
                if let Err(e) = move_password(t, &format!("{new_target}{rest}")) {
                    warnings.push(format!("{rest} şifresi taşınamadı, yeniden girin: {e}"));
                }
            }
        }
        if let Err(e) = ayar::move_customer(kokpit_dir, id, Some(&new_id)) {
            warnings.push(format!("Kural istisnaları taşınamadı: {e}"));
        }
        let _ = son::move_customer(kokpit_dir, id, Some(&new_id));
    }
    Ok(Done { id: new_id, uyari: join_warnings(warnings) })
}

/// Yedekleri yeni ada taşır; aynı adla daha önce silinmiş bir müşterinin yedekleri varsa birleşir.
fn move_backups(root: &Path, id: &str, new_id: &str) {
    let (from, to) = (root.join(id), root.join(new_id));
    if fs::create_dir_all(&to).is_err() {
        return;
    }
    for e in fs::read_dir(&from).into_iter().flatten().flatten() {
        let dest = to.join(e.file_name());
        if !dest.exists() {
            let _ = fs::rename(e.path(), dest);
        }
    }
    let _ = fs::remove_dir(&from); // yalnızca boşsa silinir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use crate::sistem::{add, NewSystem};
    use std::cell::RefCell;
    use std::path::PathBuf;

    fn kur(ad: &str) -> (Gecici, PathBuf) {
        let d = Gecici::new(ad);
        let v = d.0.join("Kaynak").join("tools").join("vsp");
        fs::create_dir_all(&v).unwrap();
        fs::write(v.join("vsp.exe"), "sahte").unwrap();
        let k = d.0.join("_kokpit");
        for (rol, url) in [("Dev", "https://10.0.0.1:44300"), ("Test", "https://10.0.0.2:44300"), ("Prod", "https://10.0.0.3:44300")] {
            let r = NewSystem {
                musteri: "Ornek".into(), ad: String::new(), rol: rol.into(), url: url.into(), sid: "abc".into(), client: "100".into(),
                kullanici: "KUL".into(), sifre: String::new(), dil: String::new(), paketler: vec!["ZPP".into()], tur: String::new(),
            };
            add(&d.0, &k, &r, |_, _, _| Ok(())).unwrap();
        }
        (d, k)
    }
    fn oku(d: &Gecici, yol: &str) -> String {
        fs::read_to_string(d.0.join(yol)).unwrap()
    }
    fn adlar(d: &Gecici, id: &str) -> Vec<String> {
        musteri::find(&d.0, id).unwrap().systems.into_iter().map(|s| s.name).collect()
    }
    fn sistem(ad: &str, url: &str, client: &str, sid: &str) -> EditSystem {
        EditSystem { ad: ad.into(), url: url.into(), client: client.into(), sid: sid.into(), dil: String::new() }
    }

    #[test]
    fn baglanti_silinir_digerleri_kalir() {
        let (d, k) = kur("sil");
        let env = oku(&d, "Ornek/.env");
        delete_system(&d.0, &k, "Ornek", "SAP-Test", |_| panic!("kayıt yok")).unwrap();
        assert_eq!(adlar(&d, "Ornek"), ["SAP-Dev", "SAP-Prod"]);
        assert_eq!(oku(&d, "Ornek/.env"), env);
        assert!(!oku(&d, "Ornek/CLAUDE.md").contains("SAP-Test") && !oku(&d, "Ornek/.claude/settings.local.json").contains("SAP-Test"));
        assert!(delete_system(&d.0, &k, "Ornek", "SAP-Test", |_| Ok(())).is_err());

        // .env'deki bağlantı silinince adres boşalır ve sıra korunur; yenisi yine .env'e eklenebilir.
        delete_system(&d.0, &k, "Ornek", "SAP-Dev", |_| Ok(())).unwrap();
        assert_eq!(adlar(&d, "Ornek"), ["SAP-Prod"]);
        assert!(oku(&d, "Ornek/.env").contains("SAP_URL=\n") && oku(&d, "Ornek/.env").contains("SAP_READ_ONLY=true"));
        delete_system(&d.0, &k, "Ornek", "SAP-Prod", |_| Ok(())).unwrap();
        assert!(adlar(&d, "Ornek").is_empty());
        assert!(dosya::backups(&k.join("yedek").join("Ornek")).len() >= 4);
    }

    #[test]
    fn baglanti_duzenlenir() {
        let (d, k) = kur("duzenle");
        let s = d.0.join("Ornek/.claude/settings.local.json");
        fs::write(&s, r#"{"enabledMcpjsonServers":["SAP-Dev"],"permissions":{"deny":["mcp__SAP-Dev__Sil"]}}"#).unwrap();
        let yok = |_: &str, _: &str| -> Result<(), String> { panic!("kayıt yok") };
        update_system(&d.0, &k, "Ornek", "SAP-Dev", &sistem("SAP-Yeni", "https://10.0.0.9:44301/sap", "200", "xyz"), yok).unwrap();
        let c = musteri::find(&d.0, "Ornek").unwrap();
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let y = &c.systems[0];
        assert_eq!((y.name.as_str(), y.url.as_str(), y.client.as_str(), y.sid.as_str()), ("SAP-Yeni", "https://10.0.0.9:44301", "200", "XYZ"));
        assert_eq!(y.cred_target.as_deref(), Some("SAP-Kokpit:Ornek:SAP-Yeni"));
        assert!(y.read_only && c.systems[1].url == "https://10.0.0.2:44300");
        let t = fs::read_to_string(&s).unwrap();
        assert!(t.contains("\"SAP-Yeni\"") && t.contains("mcp__SAP-Yeni__Sil") && !t.contains("SAP-Dev"));
        assert!(!oku(&d, "Ornek/CLAUDE.md").contains("SAP-Dev") && oku(&d, "Ornek/CLAUDE.md").contains("SAP-Kokpit:Ornek:SAP-Yeni"));

        // Bayrakla tanımlı bağlantı; SID boşaltılınca denetim kalkar.
        update_system(&d.0, &k, "Ornek", "SAP-Prod", &sistem("SAP-Prod", "https://10.0.0.7:443", "300", ""), yok).unwrap();
        let p = musteri::find_system(&musteri::find(&d.0, "Ornek").unwrap(), "SAP-Prod").unwrap();
        assert_eq!((p.url.as_str(), p.client.as_str(), p.sid.as_str()), ("https://10.0.0.7:443", "300", ""));
        assert!(p.read_only && p.read_only_source == "flag" && p.packages == ["ZPP"]);
    }

    #[test]
    fn agents_tablosu_vsp_duzenlemesini_izler() {
        let (d, k) = kur("tablo-vsp");
        let yok = |_: &str, _: &str| -> Result<(), String> { panic!("kayıt yok") };
        let tablo = "# Ornek\r\n\r\n| Alan | Değer |\r\n|---|---|\r\n| MCP bağlantı kimliği | SAP-Dev |\r\n| SID | <SID> |\r\n| ADT URL | https://10.0.0.1:44300 |\r\n| Client / dil | 100 / TR |\r\n\r\nson\r\n";
        fs::write(d.0.join("Ornek/AGENTS.md"), tablo).unwrap();
        // Tablo SAP-Dev'i gösterir; başka sistemin değişmesi onu etkilemez.
        update_system(&d.0, &k, "Ornek", "SAP-Test", &sistem("SAP-Test", "https://10.0.0.2:44300", "210", "ABC"), yok).unwrap();
        assert_eq!(oku(&d, "Ornek/AGENTS.md"), tablo);
        update_system(&d.0, &k, "Ornek", "SAP-Dev", &sistem("SAP-Dev", "https://10.0.0.1:44300", "300", "ABC"), yok).unwrap();
        let yeni = tablo.replace("100 / TR", "300 / TR");
        assert_eq!(oku(&d, "Ornek/AGENTS.md"), yeni);
        // Adres, client ve dil birlikte değişir.
        let r = EditSystem { dil: "EN".into(), ..sistem("SAP-Dev", "https://10.0.0.9:44300", "400", "ABC") };
        update_system(&d.0, &k, "Ornek", "SAP-Dev", &r, yok).unwrap();
        assert_eq!(oku(&d, "Ornek/AGENTS.md"), yeni.replace("10.0.0.1", "10.0.0.9").replace("300 / TR", "400 / EN"));

        // Client değişikliğinden sonra sap-adt'ye geçiş takılmaz.
        fs::create_dir_all(k.join("bin")).unwrap();
        fs::write(k.join("bin").join(adt::SERVER_FILE), "sahte").unwrap();
        delete_system(&d.0, &k, "Ornek", "SAP-Prod", |_| Ok(())).unwrap();
        let m = oku(&d, "Ornek/.mcp.json").replacen("\"--read-only\"", "\"--read-only\", \"--user\", \"KUL\"", 1);
        fs::write(d.0.join("Ornek/.mcp.json"), m).unwrap();
        adt::migrate_with(&d.0, &k, "Ornek", &adt::Migration { sid: "ABC".into() }, |_| Ok(Some(adt::tests::sert()))).unwrap();
        assert!(oku(&d, "Ornek/AGENTS.md").contains("| Client / dil | 400 / EN |"));
    }

    #[test]
    fn hatali_duzenleme_hicbir_seyi_degistirmez() {
        let (d, k) = kur("hatali");
        let once = (oku(&d, "Ornek/.mcp.json"), oku(&d, "Ornek/.env"));
        let u = "https://10.0.0.8:44300";
        for r in [
            sistem("SAP-Test", u, "100", "ABC"), sistem("sap-prod", u, "100", "ABC"), sistem("SAP Dev", u, "100", "ABC"), sistem("", u, "100", "ABC"),
            sistem("SAP-Dev", "ftp://x", "100", "ABC"), sistem("SAP-Dev", u, "1", "ABC"), sistem("SAP-Dev", u, "100", "ABCD"),
            sistem("SAP-Dev", "https://10.0.0.2:44300", "100", "ABC"),
        ] {
            assert!(update_system(&d.0, &k, "Ornek", "SAP-Dev", &r, |_, _| Ok(())).is_err());
        }
        assert_eq!(once, (oku(&d, "Ornek/.mcp.json"), oku(&d, "Ornek/.env")));
    }

    #[test]
    fn musteri_yeniden_adlandirilir() {
        let (d, k) = kur("ad");
        let tasinan = RefCell::new(vec![]);
        let saved = ["SAP-Kokpit:Ornek:SAP-Dev".to_string(), "SAP-Kokpit:Ornek2:SAP-Dev".to_string()];
        let r = EditCustomer { ad: "Yeni İş".into() };
        let done = update_customer(&d.0, &k, "Ornek", &r, &saved, |a, b| { tasinan.borrow_mut().push(format!("{a}>{b}")); Ok(()) }).unwrap();
        assert_eq!(done, Done { id: "Yeni-Is".into(), uyari: None });
        assert_eq!(*tasinan.borrow(), ["SAP-Kokpit:Ornek:SAP-Dev>SAP-Kokpit:Yeni-Is:SAP-Dev"]);
        assert!(!d.0.join("Ornek").exists() && !k.join("yedek/Ornek").exists() && k.join("yedek/Yeni-Is").exists());
        let c = musteri::find(&d.0, "Yeni-Is").unwrap();
        assert!(c.problems.is_empty() && c.systems.len() == 3);
        assert_eq!((c.label.as_str(), c.workspace.as_str()), ("YENİ İŞ", "Yeni-Is.code-workspace"));
        for f in [".mcp.json", "CLAUDE.md", "Yeni-Is.code-workspace"] {
            assert!(!oku(&d, &format!("Yeni-Is/{f}")).contains("Ornek"), "{f}");
        }
        assert!(oku(&d, "Yeni-Is/.mcp.json").contains("Yeni-Is\\\\tools\\\\vsp\\\\vsp.exe"));

        // Yalnızca Türkçe harf farkı: klasör aynı kalır, başlık değişir.
        update_customer(&d.0, &k, "Yeni-Is", &EditCustomer { ad: "Yeni Iş".into() }, &[], |_, _| Ok(())).unwrap();
        assert_eq!(musteri::find(&d.0, "Yeni-Is").unwrap().label, "YENİ IŞ");
        assert!(update_customer(&d.0, &k, "Yeni-Is", &EditCustomer { ad: "Kaynak".into() }, &[], |_, _| Ok(())).is_err());
    }

    #[test]
    fn baslik_ekleri_korunur() {
        assert_eq!(new_title("[ORNEK - MÜŞTERİ - CLOUD] ${x}", "Mars"), "[MARS - MÜŞTERİ - CLOUD] ${x}");
        assert_eq!(new_title("[A - B - CLOUD]${x}", "Mars"), "[MARS - CLOUD] ${x}");
        assert_eq!(new_title("[Ornek] ${x}", "Mars"), "[MARS] ${x}");
        assert_eq!(new_title("", "A"), "[A] ${activeEditorShort}");
    }

    #[test]
    fn acik_klasor_silinmez_ve_adlandirilmaz() {
        let (d, k) = kur("acik");
        let acik = fs::File::open(d.0.join("Ornek/tools/vsp/vsp.exe")).unwrap();
        let sil = || delete_customer(&d.0, &k, "Ornek", &[], |p| fs::remove_dir_all(p).map_err(|e| e.to_string()), |_| Ok(()));
        assert_eq!(sil().unwrap_err(), IN_USE);
        let r = EditCustomer { ad: "Baska".into() };
        assert_eq!(update_customer(&d.0, &k, "Ornek", &r, &[], |_, _| Ok(())).unwrap_err(), IN_USE);
        assert_eq!(adlar(&d, "Ornek").len(), 3);
        drop(acik);
        sil().unwrap();
        assert!(!d.0.join("Ornek").exists());
    }

    #[test]
    fn musteri_silinir_sifreleri_temizlenir() {
        let (d, k) = kur("musil");
        fs::remove_dir_all(d.0.join("Kaynak")).unwrap();
        let saved = ["SAP-Kokpit:Ornek:SAP-Dev".to_string(), "SAP-Kokpit:Ornek-2:SAP-Dev".to_string()];
        let silinen = RefCell::new(vec![]);
        let forget = |t: &str| { silinen.borrow_mut().push(t.to_string()); Ok(()) };
        // Klasör silinemezse şifrelere dokunulmaz.
        assert!(delete_customer(&d.0, &k, "Ornek", &saved, |_| Err("olmadı".into()), forget).is_err());
        assert!(silinen.borrow().is_empty() && d.0.join("Ornek").exists());
        delete_customer(&d.0, &k, "Ornek", &saved, |p| fs::remove_dir_all(p).map_err(|e| e.to_string()), forget).unwrap();
        assert_eq!(*silinen.borrow(), ["SAP-Kokpit:Ornek:SAP-Dev"]);
        // Son vsp.exe kaybolmaz: yeni müşteri eklenebilir.
        assert!(k.join("tools/vsp/vsp.exe").is_file());
        for id in ["_kokpit", "..", ""] {
            assert!(delete_customer(&d.0, &k, id, &[], |_| panic!("silinmemeli"), |_| Ok(())).is_err(), "{id}");
        }
    }

    #[test]
    fn canli_isareti_adla_kaldirilamaz() {
        let (d, k) = kur("canliad");
        let r = |ad: &str| sistem(ad, "https://10.0.0.3:44300", "100", "ABC");
        assert!(update_system(&d.0, &k, "Ornek", "SAP-Prod", &r("SAP-Asil"), |_, _| Ok(())).unwrap_err().contains("canlı"));
        update_system(&d.0, &k, "Ornek", "SAP-Prod", &r("SAP-Canli"), |_, _| Ok(())).unwrap();
        update_customer(&d.0, &k, "Ornek", &EditCustomer { ad: "Ornek Canlı".into() }, &[], |_, _| Ok(())).unwrap();
        assert!(update_customer(&d.0, &k, "Ornek-Canli", &EditCustomer { ad: "Ornek".into() }, &[], |_, _| Ok(())).is_err());
    }

    #[test]
    fn sap_adt_musterisi_duzenlenir() {
        let (d, k) = kur("adt");
        delete_system(&d.0, &k, "Ornek", "SAP-Prod", |_| Ok(())).unwrap();
        fs::create_dir_all(k.join("bin")).unwrap();
        fs::write(k.join("bin").join(adt::SERVER_FILE), "sahte").unwrap();
        // Bayraklı bağlantıda kullanıcı kasadan gelir; burada --user ile verilir.
        let m = oku(&d, "Ornek/.mcp.json").replacen("\"--read-only\"", "\"--read-only\", \"--user\", \"KUL\"", 1);
        fs::write(d.0.join("Ornek/.mcp.json"), m).unwrap();
        adt::migrate_with(&d.0, &k, "Ornek", &adt::Migration { sid: "ABC".into() }, |_| Ok(Some(adt::tests::sert()))).unwrap();
        ayar::set_rule(&k, Some("Ornek"), &ayar::read(&k).katalog["rules"][0]["id"].as_str().unwrap().to_string(), false).unwrap();
        son::record(&k, "Ornek", 7).unwrap();

        let yok = |_: &str, _: &str| -> Result<(), String> { panic!("kayıt yok") };
        assert!(update_system(&d.0, &k, "Ornek", "SAP-Dev", &sistem("SAP-Yeni", "https://10.0.0.1:44300", "100", ""), yok).is_err());
        update_system(&d.0, &k, "Ornek", "SAP-Dev", &sistem("SAP-Dev", "https://10.0.0.9:44300", "200", ""), yok).unwrap();
        assert!(oku(&d, "Ornek/AGENTS.md").contains("https://10.0.0.9:44300"));
        assert!(delete_system(&d.0, &k, "Ornek", "SAP-Dev", |_| Ok(())).unwrap_err().contains("ana sistem"));
        delete_system(&d.0, &k, "Ornek", "SAP-Test", |_| Ok(())).unwrap();
        assert!(musteri::set_read_only(&d.0, &k, "Ornek", "SAP-Dev", false, Some(2)).is_err());

        let pem = d.0.join("Ornek/.sap-adt/x.pem");
        fs::write(&pem, "-----BEGIN CERTIFICATE-----").unwrap();
        adt::set_ca(&d.0, &k, "Ornek", "SAP-Dev", &pem.to_string_lossy()).unwrap();

        update_customer(&d.0, &k, "Ornek", &EditCustomer { ad: "Yeni".into() }, &[], yok).unwrap();
        let c = musteri::find(&d.0, "Yeni").unwrap();
        assert!(Path::new(&c.systems[0].ca_file).is_file(), "{}", c.systems[0].ca_file);
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        assert_eq!((c.systems.len(), c.systems[0].url.as_str(), c.systems[0].client.as_str()), (1, "https://10.0.0.9:44300", "200"));
        let m = oku(&d, "Yeni/.mcp.json");
        assert!(m.contains("\"Yeni\"") && !m.contains("Ornek"), "{m}");
        assert!(ayar::read(&k).customers["Yeni"].is_object() && ayar::read(&k).customers["Ornek"].is_null());
        assert_eq!(son::read(&k)["Yeni"].zaman, 7);

        delete_customer(&d.0, &k, "Yeni", &[], |p| fs::remove_dir_all(p).map_err(|e| e.to_string()), |_| Ok(())).unwrap();
        assert!(ayar::read(&k).customers["Yeni"].is_null() && son::read(&k).is_empty());
    }

    #[test]
    fn baskasinin_kullandigi_musteri_silinmez() {
        let (d, k) = kur("ortak");
        let b = d.0.join("Baska");
        fs::create_dir_all(&b).unwrap();
        let vsp = d.0.join("Ornek/tools/vsp/vsp.exe").display().to_string().replace('/', "\\");
        fs::write(b.join(".mcp.json"), json!({"mcpServers":{"X":{"command":vsp,"args":[]}}}).to_string()).unwrap();
        let e = delete_customer(&d.0, &k, "Ornek", &[], |_| panic!("silinmemeli"), |_| Ok(())).unwrap_err();
        assert!(e.contains("Baska"), "{e}");
    }
}
