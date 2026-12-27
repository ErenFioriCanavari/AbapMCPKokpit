//! Uygulama ayrıntıları: `.ai-state\apps\<klasör>.md`. AGENTS.md şişmesin diye ayrı tutulur; yalnızca üzerinde
//! çalışılan uygulamanınki okunur. Bilgiler uygulamanın kendi dosyalarından çıkarılır.

use crate::{bilgi, dosya, uygulama, uygulama::App};
use serde_json::Value;
use std::fs;
use std::path::Path;

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

fn lines(yaml: &str) -> impl Iterator<Item = &str> {
    yaml.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
}

/// ui5.yaml'daki `backend:` listesinin adresleri.
fn backends(yaml: &str) -> Vec<String> {
    let (mut out, mut at): (Vec<String>, Option<usize>) = (vec![], None);
    for l in lines(yaml) {
        let item = l.trim_start().starts_with('-');
        if l.trim() == "backend:" {
            at = Some(indent(l));
        } else if at.is_some_and(|a| indent(l) < a || (indent(l) == a && !item)) {
            at = None;
        } else if at.is_some() {
            let l = l.trim_start().trim_start_matches('-');
            let v = uygulama::yaml_scalar(l, "url").or_else(|| uygulama::yaml_scalar(l, "destination").map(|d| format!("destination:{d}")));
            out.extend(v.filter(|v| !v.is_empty() && !out.contains(v)));
        }
    }
    out
}

/// ui5-deploy.yaml'daki `target:` ve `app:` bloklarından bir değer.
fn deploy(yaml: &str, block: &str, key: &str) -> String {
    let mut at = None;
    for l in lines(yaml) {
        match at {
            Some(a) if indent(l) <= a => at = None,
            Some(_) => {
                if let Some(v) = uygulama::yaml_scalar(l, key) {
                    return v;
                }
            }
            None => {}
        }
        if l.trim() == format!("{block}:") {
            at = Some(indent(l));
        }
    }
    String::new()
}

fn host(url: &str) -> &str {
    let h = url.split_once("://").map_or("", |x| x.1);
    h.split(['/', ':', '?']).next().unwrap_or("")
}

/// Kısa ad ile tam alan adı aynı sunucudur; IP adresinde tamamı karşılaştırılır.
fn host_key(h: &str) -> String {
    let ip = h.split('.').count() == 4 && h.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if ip { h.into() } else { h.split('.').next().unwrap_or("").to_lowercase() }
}

/// Yedek görünümlü dosyalar; ajan bunları örnek almasın.
fn old_files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let r = format!("{rel}/{name}");
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                walk(&e.path(), &r, out);
            } else {
                let n = name.to_lowercase();
                let stem = n.rsplit_once('.').map_or(n.as_str(), |x| x.0);
                if n.ends_with(".bak") || ["_eski", "_old", "_yedek", "_backup", ".bak"].iter().any(|x| stem.contains(x)) {
                    out.push(r);
                }
            }
        }
    }
    let mut out: Vec<String> = ["neo-app.json", "archive.zip"].iter().filter(|f| dir.join(f).is_file()).map(|f| f.to_string()).collect();
    walk(&dir.join("webapp"), "webapp", &mut out);
    out.sort();
    out
}

/// Tablo hücresine girecek metin.
fn cell(s: &str) -> String {
    s.replace(['\r', '\n', '`'], " ").replace('|', "\\|").trim().to_string()
}

fn text(dir: &Path, a: &App, all: &[App], abap: &str) -> String {
    let dir = dir.join(&a.klasor);
    let read = |f: &str| dosya::read_text(&dir.join(f)).unwrap_or_default();
    let json = |f: &str| dosya::parse_jsonc(&read(f)).unwrap_or(Value::Null);
    let (m, pkg) = (json("webapp\\manifest.json"), json("package.json"));
    let (app, dep) = (&m["sap.app"], read("ui5-deploy.yaml"));
    let str = |v: &Value| v.as_str().unwrap_or("").to_string();
    let min = &m["sap.ui5"]["dependencies"]["minUI5Version"];
    let flp = app["crossNavigation"]["inbounds"].as_object().and_then(|o| o.values().next())
        .map(|i| format!("{}-{}", str(&i["semanticObject"]), str(&i["action"]))).unwrap_or_default();

    let mut t = format!("# {}\n\n> Otomatik üretilir (SAP Kokpit / app-sync); elle düzenleme, değişiklikler silinir. Amaç, backend ve ekran notları AGENTS.md → 'Uygulama notları' altındadır.\n\n| Alan | Değer |\n|---|---|\n", a.klasor);
    let mut row = |k: &str, v: String| t += &format!("| {k} | {v} |\n");
    row("App ID", format!("`{}` (değiştirilmez)", cell(&a.app_id)));
    for (k, v) in [("Başlık", a.baslik.clone()), ("Şablon", str(&app["sourceTemplate"]["id"])), ("minUI5Version", min.as_str().map_or_else(|| str(&min[0]), String::from)), ("sapuxLayer", str(&pkg["sapuxLayer"])), ("FLP intent", flp)] {
        if !v.is_empty() {
            row(k, cell(&v));
        }
    }
    for s in app["dataSources"].as_object().into_iter().flatten().map(|x| x.1).filter(|s| s["type"].as_str().is_none_or(|t| t == "OData")) {
        let uri = str(&s["uri"]);
        let name = uri.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
        let shared: Vec<&str> = all.iter().filter(|o| o.klasor != a.klasor && o.servisler.contains(&name)).map(|o| o.klasor.as_str()).collect();
        row("OData", format!("`{}`{}", cell(&uri), if shared.is_empty() { String::new() } else { format!(" (paylaşılan: {})", shared.join(", ")) }));
    }
    if !a.bsp.is_empty() {
        row("BSP", format!("`{}` (değiştirilmez)", cell(&a.bsp)));
    }
    if !a.paket.is_empty() {
        row("Paket", format!("`{}`", cell(&a.paket)));
    }
    let target = deploy(&dep, "target", "url");
    if !target.is_empty() {
        row("Deploy hedefi", format!("{} (client {})", cell(&target), cell(&deploy(&dep, "target", "client"))));
    }
    let tr = deploy(&dep, "app", "transport");
    if !tr.is_empty() {
        row("ui5-deploy.yaml transport", format!("{}; kullanılmaz, request `.ai-state/transport.json` dosyasından komut satırıyla verilir", cell(&tr)));
    }

    let (proxy, local) = (backends(&read("ui5.yaml")), backends(&read("ui5-local.yaml")));
    let mut rows = String::new();
    for (name, cmd) in pkg["scripts"].as_object().into_iter().flatten() {
        if !["start", "start-local", "start-mock", "start-noflp", "build", "deploy", "deploy-verbose", "lint", "test"].contains(&name.as_str()) {
            continue;
        }
        let cmd = str(cmd);
        let backend = if name.contains("mock") { "mock server".into() }
            else if name.starts_with("start") { if cmd.contains("ui5-local.yaml") { &local } else { &proxy }.join(", ") }
            else if name.starts_with("deploy") { target.clone() } else { String::new() };
        let short = if cmd.chars().count() > 70 { cmd.chars().take(67).collect::<String>() + "..." } else { cmd };
        rows += &format!("| `npm run {name}` | `{}` | {} |\n", cell(&short), if backend.is_empty() { "—".into() } else { cell(&backend) });
    }
    if !rows.is_empty() {
        t += &format!("\n**Script → backend**\n\n| Script | Komut | Backend |\n|---|---|---|\n{rows}");
    }
    let other: Vec<&str> = proxy.iter().map(String::as_str).filter(|u| !host(u).is_empty() && !abap.is_empty() && host_key(host(u)) != host_key(abap)).collect();
    if !other.is_empty() {
        t += &format!("\n> **Dikkat:** `ui5.yaml` backend'i ({}) geliştirme sistemi ({abap}) ile aynı değil. ABAP değişikliğini denerken geliştirme sistemine bağlanan script kullanılmalı.\n", other.join(", "));
    }
    let old = old_files(&dir);
    if !old.is_empty() {
        t += "\n**Eski/yedek dosyalar**: örnek alınmaz, düzenlenmez:\n";
        t += &old.iter().map(|f| format!("- `{f}`\n")).collect::<String>();
    }
    if m.is_null() {
        t += "\n> **Uyarı:** manifest.json okunamadı.\n";
    }
    t
}

/// Bütün uygulamaların ayrıntı dosyalarını yazar.
pub fn write(dir: &Path, apps: &[App]) -> Result<(), String> {
    let agents = dosya::read_text(&dir.join("AGENTS.md")).unwrap_or_default();
    let url = bilgi::cell(&agents, "ADT URL");
    let to = dir.join(".ai-state").join("apps");
    for a in apps {
        let new = text(dir, a, apps, host(&url));
        let p = to.join(format!("{}.md", a.klasor));
        if dosya::read_text(&p).as_deref() != Some(new.as_str()) {
            fs::create_dir_all(&to).and_then(|_| dosya::write_safe(&p, &new)).map_err(|e| format!("{} yazılamadı: {e}", p.display()))?;
        }
    }
    Ok(())
}

/// Uygulamaların deploy aracı (`Müşteri profili` tablosu için); bilinmiyorsa boş.
pub fn deploy_tool(dir: &Path, apps: &[App]) -> String {
    let has = |w: &str| apps.iter().any(|a| dosya::read_text(&dir.join(&a.klasor).join("package.json")).is_some_and(|t| t.contains(w)));
    [("fiori deploy", "fiori deploy"), ("nwabap", "nwabap-deployer")].iter().filter(|x| has(x.0)).map(|x| x.1).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;

    #[test]
    fn ayrinti_uygulamanin_dosyalarindan_cikar() {
        let d = Gecici::new("detay");
        for (p, t) in [
            ("AGENTS.md", "| ADT URL | https://dev.ornek.local:44300 |\n"),
            ("bir/webapp/manifest.json", r#"{"sap.app":{"id":"com.x.bir","title":"Bir|iki","dataSources":{"m":{"uri":"/sap/opu/odata/sap/ZPP_SRV/","type":"OData"},"a":{"uri":"a.xml","type":"XML"}},"crossNavigation":{"inbounds":{"i":{"semanticObject":"Zbir","action":"display"}}}},"sap.ui5":{"dependencies":{"minUI5Version":["1.96.0"]}}}"#),
            ("bir/webapp/view/Main_eski.view.xml", "x"),
            ("bir/package.json", r#"{"scripts":{"start":"fiori run --open x","start-local":"fiori run --config ./ui5-local.yaml","deploy":"npm run build && fiori deploy","baska":"y"}}"#),
            ("bir/ui5.yaml", "server:\n  customMiddleware:\n    - name: p\n      configuration:\n        backend:\n          - path: /sap\n            url: https://qas:44300\n        ui5:\n          url: https://ui5.sap.com\n"),
            ("bir/ui5-local.yaml", "        backend:\n        - url: 'https://dev:44300'\n        port: 1\n"),
            ("bir/ui5-deploy.yaml", "configuration:\n  target:\n    url: \"https://dev:44300\"\n    client: \"100\"\n  app:\n    name: ZPP_BIR\n    package: ZPP\n    transport: S4DK900001\n"),
            ("iki/webapp/manifest.json", r#"{"sap.app":{"id":"com.x.iki","dataSources":{"m":{"uri":"/sap/opu/odata/sap/ZPP_SRV/"}}}}"#),
        ] {
            fs::create_dir_all(d.0.join(p).parent().unwrap()).unwrap();
            fs::write(d.0.join(p), t).unwrap();
        }
        let apps = uygulama::list(&d.0);
        write(&d.0, &apps).unwrap();
        let t = fs::read_to_string(d.0.join(".ai-state/apps/bir.md")).unwrap();
        for x in ["| Başlık | Bir\\|iki |", "| minUI5Version | 1.96.0 |", "| FLP intent | Zbir-display |", "(paylaşılan: iki)", "| BSP | `ZPP_BIR` (değiştirilmez) |",
            "| Deploy hedefi | https://dev:44300 (client 100) |", "S4DK900001; kullanılmaz", "| `npm run start` | `fiori run --open x` | https://qas:44300 |",
            "ui5-local.yaml` | https://dev:44300 |", "backend'i (https://qas:44300) geliştirme sistemi (dev.ornek.local)", "- `webapp/view/Main_eski.view.xml`"] {
            assert!(t.contains(x), "{x}\n{t}");
        }
        assert!(!t.contains("a.xml") && !t.contains("baska") && !t.contains("ui5.sap.com"));
        assert_eq!(deploy_tool(&d.0, &apps), "fiori deploy");
    }
}
