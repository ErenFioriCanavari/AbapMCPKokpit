//! "SAP'den al": nesneleri SAP'den okuyup müşterinin arşivine (`docs\nesne`) yazar.
//!
//! İşi sap-adt sunucu paketi yapar (`--arsiv`): sayfa biçimi, aktivasyondan sonra kendiliğinden yazılanla aynı kalır.
//! Şifre pakete standart girişten verilir; komut satırına veya ortam değişkenine girmez. SAP'ye yazılmaz.

use crate::musteri::System;
use crate::{adt, bilgi, kurulum, uygulama};
use serde_json::{json, Value};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run(mcp: &Path, kokpit: &Path, id: &str, s: &System, mut req: Value) -> Result<Value, String> {
    let server = kurulum::program_dir(kokpit).join(adt::SERVER_FILE);
    if !server.is_file() {
        return Err(format!("{} kurulu değil.", adt::SERVER_FILE));
    }
    adt::check_node()?;
    let dir = mcp.join(id);
    req["sistem"] = uygulama::connect(s)?.request();
    req["sistem"]["ad"] = json!(s.name);
    req["klasor"] = json!(dir);
    let r = call(&server, &dir, &req)?;
    // Reddedilen şifre, değiştirilene kadar kendiliğinden denenmez.
    if r["red"] == true {
        bilgi::set_rejected(&dir, s, true);
    }
    match r["hata"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(r),
    }
}

pub fn call(server: &Path, dir: &Path, req: &Value) -> Result<Value, String> {
    let mut child = Command::new("node").arg(server).arg("--arsiv").current_dir(dir)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW)
        .spawn().map_err(|e| format!("Node.js başlatılamadı: {e}"))?;
    let sent = child.stdin.take().map(|mut i| i.write_all(req.to_string().as_bytes()));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let old = || format!("{} yanıt vermedi veya eski; Kokpit'i güncelleyin.", adt::SERVER_FILE);
    match (serde_json::from_slice(&out.stdout), sent) {
        (Ok(v), Some(Ok(()))) => Ok(v),
        _ => Err(old()),
    }
}

/// Ada (`ZPP*`), pakete veya request numarasına göre nesneler.
pub fn search(mcp: &Path, kokpit: &Path, id: &str, s: &System, metin: &str) -> Result<Value, String> {
    run(mcp, kokpit, id, s, json!({ "islem": "ara", "metin": metin }))
}

/// Seçilen include'ların ana programları: `ekle` (tek), `sor` (birden çok), `yok`.
pub fn main_programs(mcp: &Path, kokpit: &Path, id: &str, s: &System, nesneler: Value) -> Result<Value, String> {
    run(mcp, kokpit, id, s, json!({ "islem": "anaProgram", "nesneler": nesneler }))
}

/// Programların include'ları ve fonksiyon gruplarının modülleri de birlikte kaydedilir.
pub fn save(mcp: &Path, kokpit: &Path, id: &str, s: &System, nesneler: Value, ana: Value, request: &str) -> Result<Value, String> {
    run(mcp, kokpit, id, s, json!({ "islem": "kaydet", "nesneler": nesneler, "anaProgramlar": ana, "request": request }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use std::fs;

    #[test]
    fn istek_standart_giristen_gider() {
        let d = Gecici::new("arsiv-cagri");
        let f = d.0.join("s.mjs");
        fs::write(&f, "let t='';for await(const c of process.stdin)t+=c;const q=JSON.parse(t);console.log(JSON.stringify({ad:q.ad,arg:process.argv.slice(2)}))").unwrap();
        let r = call(&f, &d.0, &json!({ "ad": "Işık\n\"x\"" })).unwrap();
        assert_eq!(r, json!({ "ad": "Işık\n\"x\"", "arg": ["--arsiv"] }));
        // Bu isteği tanımayan eski sunucu
        fs::write(&f, "console.log('Config hatası');process.exit(2)").unwrap();
        assert!(call(&f, &d.0, &json!({})).unwrap_err().contains("veya eski"));
    }
}
