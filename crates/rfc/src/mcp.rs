//! MCP sunucusu: standart giriş ve çıkışta satır başına bir JSON-RPC iletisi. Yalnızca okuyan araçlar sunar.

use crate::soap::{Caller, SapError};
use crate::tools;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn catalog() -> Value {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let tool = |name: &str, text: &str, props: Value, required: &[&str]| json!({
        "name": name, "description": text,
        "inputSchema": { "type": "object", "properties": props, "required": required },
        "annotations": { "readOnlyHint": true },
    });
    json!([
        tool("read_source", "Program veya include kaynağını satır numaralarıyla okur.", json!({ "name": s("Program veya include adı") }), &["name"]),
        tool("read_function", "Fonksiyon modülünün kaynağını okur.", json!({ "name": s("Fonksiyon adı") }), &["name"]),
        tool("read_class", "Sınıfın include'larını metot adlarıyla listeler; her include read_source ile okunur.", json!({ "name": s("Sınıf adı") }), &["name"]),
        tool("find_objects", "Nesne dizininde (TADIR) arar; en fazla 200 nesne döner. Fonksiyon modülleri burada yoktur; onlar read_function ile aranır.",
            json!({ "pattern": s("Nesne adı; * joker"), "type": s("PROG, FUGR, CLAS, TABL ..."), "package": s("Paket") }), &["pattern"]),
        tool("table_structure", "Tablo veya yapının alanlarını gösterir.", json!({ "name": s("Tablo veya yapı adı") }), &["name"]),
        tool("read_table", "Tablo kayıtlarını okur; satır en fazla 512 karakter, en fazla 1000 kayıt (varsayılan 100).", json!({
            "table": s("Tablo adı"),
            "fields": { "type": "array", "items": { "type": "string" }, "description": "Okunacak alanlar" },
            "where": s("Open SQL koşulu, ör. BUKRS = '1000'"),
            "max_rows": { "type": "integer", "minimum": 1, "maximum": 1000 },
        }), &["table", "fields"]),
    ])
}

/// Dış `Err`: geçersiz parametre. İç sonuç: aracın çıktısı veya SAP hatası.
fn run(c: &dyn Caller, name: &str, a: &Value) -> Result<Result<String, SapError>, String> {
    let need = |k: &str| a[k].as_str().filter(|v| !v.trim().is_empty()).ok_or(format!("{name}: `{k}` gerekli."));
    let opt = |k: &str| a[k].as_str();
    Ok(match name {
        "read_source" => tools::read_source(c, need("name")?),
        "read_function" => tools::read_function(c, need("name")?),
        "read_class" => tools::read_class(c, need("name")?),
        "find_objects" => tools::find_objects(c, need("pattern")?, opt("type"), opt("package")),
        "table_structure" => tools::table_structure(c, need("name")?),
        "read_table" => {
            let fields = a["fields"].as_array().ok_or("read_table: `fields` liste olmalı.")?;
            let fields: Vec<String> = fields.iter().filter_map(|f| f.as_str().map(String::from)).collect();
            let max = a["max_rows"].as_u64().map(|n| n.min(1000) as u32);
            tools::read_table(c, need("table")?, &fields, opt("where"), max)
        }
        _ => return Err(format!("Bilinmeyen araç: {name}")),
    })
}

/// Bir iletiyi yanıtlar; bildirimlerde yanıt yoktur.
pub fn handle(c: &dyn Caller, line: &str) -> Option<String> {
    let fail = |id: &Value, code: i32, m: &str| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } }).to_string());
    let Ok(req) = serde_json::from_str::<Value>(line) else { return fail(&Value::Null, -32700, "Geçersiz JSON") };
    let id = req.get("id")?;
    let params = &req["params"];
    let result = match req["method"].as_str().unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "sap-rfc", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "ADT'si olmayan SAP sistemi; yalnızca okunur. Değişiklikler nesne, satır aralığı ve yeni kod olarak kullanıcıya verilir.",
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": catalog() }),
        "tools/call" => match run(c, params["name"].as_str().unwrap_or(""), &params["arguments"]) {
            Err(m) => return fail(id, -32602, &m),
            Ok(r) => {
                let error = r.is_err();
                json!({ "content": [{ "type": "text", "text": r.unwrap_or_else(|e| e.to_string()) }], "isError": error })
            }
        },
        m => return fail(id, -32601, &format!("Desteklenmeyen istek: {m}")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

/// İstemci girişi kapatana kadar çalışır.
pub fn serve(c: &dyn Caller) {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
        if let Some(r) = handle(c, &line) {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::tests::{hata, kaynak, sahte};

    fn sor(c: &dyn Caller, v: Value) -> Value { serde_json::from_str(&handle(c, &v.to_string()).unwrap()).unwrap() }

    #[test]
    fn el_sikisma() {
        let s = sahte(vec![]);
        let r = sor(&s, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}));
        assert_eq!((&r["id"], &r["result"]["protocolVersion"], &r["result"]["serverInfo"]["name"]), (&json!(1), &json!("2025-06-18"), &json!("sap-rfc")));
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert_eq!(sor(&s, json!({"jsonrpc":"2.0","id":"a","method":"ping"}))["result"], json!({}));
        assert_eq!(handle(&s, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), None);
    }

    #[test]
    fn arac_listesi() {
        let r = sor(&sahte(vec![]), json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
        let t = r["result"]["tools"].as_array().unwrap();
        assert_eq!(t.iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), ["read_source", "read_function", "read_class", "find_objects", "table_structure", "read_table"]);
        assert!(t.iter().all(|x| x["annotations"]["readOnlyHint"] == true && x["inputSchema"]["type"] == "object"));
    }

    #[test]
    fn arac_cagrisi() {
        let call = |c: &dyn Caller, a: Value| sor(c, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":a}));
        let r = call(&sahte(vec![kaynak(&["REPORT z."])]), json!({"name":"read_source","arguments":{"name":"z"}}));
        assert!(r["result"]["isError"] == false && r["result"]["content"][0]["text"].as_str().unwrap().contains("REPORT z."));
        assert_eq!(call(&sahte(vec![hata("X")]), json!({"name":"read_source","arguments":{"name":"z"}}))["result"]["isError"], true);
        for a in [json!({"name":"read_source","arguments":{}}), json!({"name":"write_source","arguments":{"name":"z"}}), json!({"name":"read_table","arguments":{"table":"t","fields":"A"}})] {
            assert_eq!(call(&sahte(vec![]), a)["error"]["code"], -32602);
        }
    }

    #[test]
    fn hatali_istek() {
        let s = sahte(vec![]);
        assert_eq!(sor(&s, json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}))["error"]["code"], -32601);
        let r: Value = serde_json::from_str(&handle(&s, "{bozuk").unwrap()).unwrap();
        assert_eq!((&r["error"]["code"], &r["id"]), (&json!(-32700), &Value::Null));
    }
}
