//! Claude'un SAP'de yaptığı bir değişikliğin kodu: eskisi ve yenisi.
//!
//! Kod, istendiğinde Claude'un bu bilgisayardaki kendi kaydından okunur; Kokpit onu saklamaz. Claude eski
//! kayıtlarını sildiği için birkaç haftadan eski değişikliklerin kodu bulunmayabilir.

use crate::kullanim::{self, Change};
use crate::yedek;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Serialize, Debug, PartialEq)]
pub struct Line {
    /// "+" eklendi, "-" silindi, " " aynı.
    pub tur: char,
    pub metin: String,
}

#[derive(Serialize, Debug)]
pub struct Code {
    pub id: String,
    pub ms: i64,
    /// Kaynağın tamamı mı gönderildi? false ise yalnızca değişen parça.
    pub tam: bool,
    /// Önceki hâli biliniyor mu?
    pub onceki: bool,
    pub satirlar: Vec<Line>,
}

/// Çağrıdaki kod: (eski parça, yeni metin). Eski parça yoksa kaynağın tamamı yazılmıştır.
fn code(input: &Value) -> Option<(Option<&str>, &str)> {
    let get = |keys: &[&str]| [&input["params"], input].into_iter().find_map(|v| keys.iter().find_map(|k| v[*k].as_str()));
    match (get(&["old_string", "oldString"]), get(&["new_string", "newString"])) {
        (Some(old), Some(new)) => Some((Some(old), new)),
        _ => get(&["source", "source_code", "sourceCode"]).map(|s| (None, s)),
    }
}

/// `list`: kodu istenen değişiklikler (geçmişteki kayıtları). Kaydı bulunamayanlar sonuçta yer almaz.
pub fn read(claude: &Path, list: &[Change]) -> Vec<Code> {
    let mut out: Vec<Code> = vec![];
    let mut sessions: Vec<&str> = list.iter().map(|c| c.oturum.as_str()).filter(|s| !s.is_empty()).collect();
    sessions.sort_unstable();
    sessions.dedup();
    for session in sessions {
        let mut writes: Vec<(i64, String, String, Value)> = vec![];
        kullanim::sap_changes(claude, session, |id, ms, nesne, input| writes.push((ms, id, nesne, input.clone())));
        writes.sort_by_key(|w| w.0);
        for (i, (ms, id, nesne, input)) in writes.iter().enumerate() {
            if !list.iter().any(|c| c.id == *id) || out.iter().any(|c| c.id == *id) {
                continue;
            }
            let Some((old, new)) = code(input) else { continue };
            // Kaynağın tamamı yazılmışsa öncesi, aynı sohbetteki bir önceki tam yazımdır.
            let before = old.or_else(|| writes[..i].iter().rev().filter(|w| w.2 == *nesne).find_map(|w| code(&w.3).filter(|c| c.0.is_none()).map(|c| c.1)));
            let satirlar = yedek::lines(before.unwrap_or(""), new).into_iter().map(|(tur, s)| Line { tur, metin: s.into() }).collect();
            out.push(Code { id: id.clone(), ms: *ms, tam: old.is_none(), onceki: before.is_some(), satirlar });
        }
    }
    out.sort_by_key(|c| -c.ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dosya::tests::Gecici;
    use serde_json::json;
    use std::fs;

    fn satir(id: &str, dk: u32, arac: &str, input: Value) -> String {
        json!({"type":"assistant","sessionId":"s1","cwd":"C:\\MCP\\Ornek","timestamp":format!("2026-12-29T10:{dk:02}:00.000Z"),
            "message":{"id":id,"content":[{"type":"tool_use","id":id,"name":format!("mcp__SAP-Dev__{arac}"),"input":input}]}}).to_string() + "\n"
    }
    fn degisiklik(id: &str, oturum: &str) -> Change {
        Change { id: id.into(), oturum: oturum.into(), yer: "Ornek".into(), sunucu: "SAP-Dev".into(), ms: 0, islem: String::new(), nesne: String::new(), tasima: String::new(), hata: false }
    }
    fn metin(c: &Code) -> String {
        c.satirlar.iter().map(|l| format!("{}{}\n", l.tur, l.metin)).collect()
    }

    #[test]
    fn degisikligin_kodu_kayittan_okunur() {
        let d = Gecici::new("fark");
        let p = d.0.join("projects").join("C--MCP-Ornek");
        let alt = p.join("s1").join("subagents");
        fs::create_dir_all(&alt).unwrap();
        let url = "/sap/bc/adt/programs/programs/zfoo/source/main";
        fs::write(p.join("s1.jsonl"),
            satir("a", 1, "WriteSource", json!({"object_url":url,"source":"REPORT zfoo.\nDATA x."}))
            + &satir("b", 2, "WriteSource", json!({"object_url":url,"source":"REPORT zfoo.\nDATA y."}))
            + &satir("c", 3, "SAP", json!({"action":"edit","target":"PROG ZFOO","params":{"old_string":"DATA y.","new_string":"DATA y.\nDATA z KEY = 'k'."}}))
            + &satir("d", 4, "Activate", json!({"object_url":url}))).unwrap();
        fs::write(alt.join("agent-1.jsonl"), satir("e", 5, "adt_kit_edit", json!({"name":"ZBAR","oldString":"a","newString":"b"}))).unwrap();
        fs::write(p.join("s2.jsonl"), satir("f", 6, "EditSource", json!({"object_url":url,"old_string":"1","new_string":"2"}))).unwrap();

        let istenen: Vec<Change> = ["a", "b", "c", "d", "e", "yok"].iter().map(|i| degisiklik(i, "s1")).collect();
        let l = read(&d.0, &istenen);
        assert_eq!(l.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["e", "c", "b", "a"], "aktivasyonun kodu yoktur");
        assert_eq!(metin(&l[0]), "-a\n+b\n");
        // Kod gizlenmeden, olduğu gibi gösterilir.
        assert_eq!(metin(&l[1]), " DATA y.\n+DATA z KEY = 'k'.\n");
        assert_eq!((metin(&l[2]).as_str(), l[2].tam, l[2].onceki), (" REPORT zfoo.\n-DATA x.\n+DATA y.\n", true, true));
        assert_eq!((l[3].tam, l[3].onceki), (true, false));
        // Kayıttaki sohbet adı klasör dışına çıkaramaz ve başka sohbete bakılmaz.
        assert!(read(&d.0, &[degisiklik("f", "s1"), degisiklik("f", ".."), degisiklik("f", "")]).is_empty());
    }

    /// Bu bilgisayardaki gerçek geçmişle; yalnızca sayıları yazar.
    #[test]
    #[ignore]
    fn gercek_degisikliklerin_kodu() {
        let claude = kullanim::claude_dir();
        let list = kullanim::read(&[], &Default::default()).into_iter().flat_map(|t| t.degisiklikler).collect::<Vec<_>>();
        let l = read(&claude, &list);
        println!("{} değişiklik, {} kod, {} tam, {} öncesi bilinen", list.len(), l.len(), l.iter().filter(|c| c.tam).count(), l.iter().filter(|c| c.onceki).count());
    }
}
