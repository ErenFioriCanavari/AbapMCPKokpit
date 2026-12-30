//! Okuma araçları. Her biri SAP'nin standart, uzaktan çağrılabilen bir fonksiyonunu kullanır ve metin döndürür.

use crate::soap::{Caller, Fields, Params, SapError, Value, AUTH};
use std::collections::BTreeMap;

/// RFC_READ_TABLE'ın OPTIONS satırı en fazla 72 karakterdir.
const WHERE_LINE: usize = 72;
const MAX_ROWS: u32 = 1000;
const MAX_OBJECTS: usize = 200;

fn norm(name: &str) -> String {
    name.trim().to_uppercase()
}

/// ABAP metin değişmezi.
fn literal(v: &str) -> String {
    format!("'{}'", v.replace('\'', "''"))
}

fn text(v: impl Into<String>) -> Value {
    Value::Text(v.into())
}

fn get<'a>(row: &'a Fields, name: &str) -> &'a str {
    row.get(name).map_or("", String::as_str)
}

fn missing(name: &str) -> String {
    format!("{name} bulunamadı")
}

/// Koşulu yalnızca boşluklardan böler; tırnak içi bölünmez.
pub(crate) fn split_where(w: &str) -> Result<Vec<String>, SapError> {
    let (mut words, mut word, mut quoted) = (vec![], String::new(), false);
    for c in w.chars() {
        if c == '\'' {
            quoted = !quoted;
        }
        if c.is_whitespace() && !quoted {
            words.push(std::mem::take(&mut word));
        } else {
            word.push(c);
        }
    }
    words.push(word);
    let mut lines: Vec<String> = vec![];
    for w in words.into_iter().filter(|w| !w.is_empty()) {
        let len = w.chars().count();
        if len > WHERE_LINE {
            return Err(SapError::new("BAD_INPUT", format!("Koşulun bir parçası {WHERE_LINE} karakterden uzun; boşluk ekleyin veya kısaltın: {}…", w.chars().take(40).collect::<String>())));
        }
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + len <= WHERE_LINE => {
                l.push(' ');
                l.push_str(&w);
            }
            _ => lines.push(w),
        }
    }
    Ok(lines)
}

/// (sütunlar, satırlar). Satır, SAP'nin bildirdiği konum ve uzunluğa göre karakter karakter bölünür.
fn rows(c: &dyn Caller, table: &str, fields: &[&str], filter: &str, max: u32) -> Result<(Vec<String>, Vec<Vec<String>>), SapError> {
    let list = |name: &str, l: Vec<String>| Value::Table(l.into_iter().map(|v| Fields::from([(name.to_string(), v)])).collect());
    let params: Params = &[
        ("QUERY_TABLE", text(norm(table))),
        ("DELIMITER", text("|")),
        ("ROWCOUNT", text(max.to_string())),
        ("OPTIONS", list("TEXT", split_where(filter)?)),
        ("FIELDS", list("FIELDNAME", fields.iter().map(|f| norm(f)).collect())),
        ("DATA", Value::Table(vec![])),
    ];
    let r = c.call("RFC_READ_TABLE", params)?;
    let table = |n: &str| r.get(n).map_or(&[][..], Value::rows);
    let num = |f: &Fields, n: &str| get(f, n).trim().parse::<usize>().unwrap_or(0);
    let meta: Vec<(String, usize, usize)> = table("FIELDS").iter().map(|f| (get(f, "FIELDNAME").trim().to_string(), num(f, "OFFSET"), num(f, "LENGTH"))).collect();
    let data = table("DATA").iter().map(|d| {
        let wa: Vec<char> = get(d, "WA").chars().collect();
        meta.iter().map(|(_, off, len)| wa.iter().skip(*off).take(*len).collect::<String>().trim().to_string()).collect()
    }).collect();
    Ok((meta.into_iter().map(|m| m.0).collect(), data))
}

pub fn read_source(c: &dyn Caller, name: &str) -> Result<String, SapError> {
    let name = norm(name);
    // RFC_READ_REPORT 7.01'de hata vermeden boş kaynak döndürüyor; RPY_PROGRAM_READ çalışıyor.
    let r = c.call("RPY_PROGRAM_READ", &[
        ("PROGRAM_NAME", text(name.clone())), ("ONLY_SOURCE", text("X")), ("WITH_INCLUDELIST", text(" ")),
        ("WITH_LOWERCASE", text("X")), ("SOURCE_EXTENDED", Value::Table(vec![])),
    ]);
    let r = match r {
        Err(e) if e.code == "NOT_FOUND" => return Ok(missing(&name)),
        r => r?,
    };
    let lines = r.get("SOURCE_EXTENDED").map_or(&[][..], Value::rows);
    if lines.is_empty() {
        return Ok(missing(&name));
    }
    let body: Vec<String> = lines.iter().enumerate().map(|(i, l)| format!("{:>5}  {}", i + 1, get(l, "LINE"))).collect();
    Ok(format!("* {name} ({} satır)\n{}", lines.len(), body.join("\n")))
}

pub fn read_function(c: &dyn Caller, name: &str) -> Result<String, SapError> {
    let name = norm(name);
    let (_, found) = rows(c, "TFDIR", &["PNAME", "INCLUDE"], &format!("FUNCNAME = {}", literal(&name)), 1)?;
    let Some([program, number]) = found.first().map(Vec::as_slice) else { return Ok(missing(&name)) };
    // SAPLZGRP -> LZGRPU01; ad alanlı grupta /ABC/SAPLX -> /ABC/LXU01
    let (space, group) = program.rfind('/').map_or(("", program.as_str()), |i| program.split_at(i + 1));
    let include = format!("{space}L{}U{number}", group.strip_prefix("SAPL").unwrap_or(group));
    Ok(format!("* Fonksiyon {name}: include {include}\n{}", read_source(c, &include)?))
}

/// Metot numarasının include adındaki karşılığı: 36 tabanında, üç hane.
fn method_suffix(mut n: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        s.insert(0, char::from_digit(n % 36, 36).unwrap_or('0').to_ascii_uppercase());
        n /= 36;
    }
    format!("{s:0>3}")
}

pub fn read_class(c: &dyn Caller, name: &str) -> Result<String, SapError> {
    let name = norm(name);
    let prefix = format!("{name:=<30}");
    let (_, includes) = rows(c, "TRDIR", &["NAME"], &format!("NAME LIKE {}", literal(&format!("{prefix}%"))), MAX_ROWS)?;
    if includes.is_empty() {
        return Ok(missing(&name));
    }
    let (_, methods) = rows(c, "TMDIR", &["METHODINDX", "METHODNAME"], &format!("CLASSNAME = {}", literal(&name)), MAX_ROWS)?;
    let methods: BTreeMap<String, &str> = methods.iter()
        .filter_map(|m| Some((format!("{prefix}CM{}", method_suffix(m.first()?.parse().ok()?)), m.get(1)?.as_str()))).collect();
    let mut list: Vec<String> = includes.into_iter().filter_map(|r| r.into_iter().next())
        .map(|n| match methods.get(&n) { Some(m) => format!("{n}  {m}"), None => n }).collect();
    list.sort();
    Ok(format!("* Sınıf {name}: {} include (her biri read_source ile okunur)\n{}", list.len(), list.join("\n")))
}

pub fn find_objects(c: &dyn Caller, pattern: &str, kind: Option<&str>, package: Option<&str>) -> Result<String, SapError> {
    let mut filter = format!("PGMID = 'R3TR' AND OBJ_NAME LIKE {}", literal(&norm(pattern).replace('*', "%")));
    for (field, v) in [("OBJECT", kind), ("DEVCLASS", package)] {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            filter += &format!(" AND {field} = {}", literal(&norm(v)));
        }
    }
    let (_, found) = rows(c, "TADIR", &["OBJECT", "OBJ_NAME", "DEVCLASS"], &filter, MAX_OBJECTS as u32)?;
    if found.is_empty() {
        return Ok("Nesne bulunamadı".into());
    }
    let list: Vec<String> = found.iter().map(|r| format!("{:<5} {:<40} {}", r[0], r[1], r[2])).collect();
    let more = if found.len() == MAX_OBJECTS { format!("\n(ilk {MAX_OBJECTS} nesne; aramayı daraltın)") } else { String::new() };
    Ok(list.join("\n") + &more)
}

pub fn table_structure(c: &dyn Caller, name: &str) -> Result<String, SapError> {
    let name = norm(name);
    let r = match c.call("DDIF_FIELDINFO_GET", &[("TABNAME", text(name.clone())), ("DFIES_TAB", Value::Table(vec![]))]) {
        Err(e) if e.code == "NOT_FOUND" => return Ok(missing(&name)),
        r => r?,
    };
    let fields = r.get("DFIES_TAB").map_or(&[][..], Value::rows);
    if fields.is_empty() {
        return Ok(missing(&name));
    }
    let list: Vec<String> = fields.iter().map(|f| {
        let kind = format!("{}({})", get(f, "DATATYPE").trim(), get(f, "LENG").trim().trim_start_matches('0'));
        format!("{:<30} {:<1} {kind:<12} {}", get(f, "FIELDNAME").trim(), get(f, "KEYFLAG").trim(), get(f, "FIELDTEXT").trim())
    }).collect();
    Ok(format!("* {name} (alan, anahtar, tip, açıklama)\n{}", list.join("\n")))
}

pub fn read_table(c: &dyn Caller, table: &str, fields: &[String], filter: Option<&str>, max_rows: Option<u32>) -> Result<String, SapError> {
    let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
    let max = max_rows.unwrap_or(100).clamp(1, MAX_ROWS);
    let (cols, data) = match rows(c, table, &fields, filter.unwrap_or(""), max) {
        Err(e) if e.code == "TABLE_NOT_AVAILABLE" => return Ok(missing(&norm(table))),
        Err(e) if e.code == "DATA_BUFFER_EXCEEDED" => return Err(SapError::new(&e.code, "Satır 512 karakter sınırını aşıyor; daha az alan isteyin.")),
        r => r?,
    };
    if data.is_empty() {
        return Ok("Kayıt yok".into());
    }
    let more = (data.len() >= max as usize).then(|| format!("(ilk {max} kayıt; daha fazlası olabilir)"));
    Ok(std::iter::once(cols.join("|")).chain(data.iter().map(|r| r.join("|"))).chain(more).collect::<Vec<_>>().join("\n"))
}

#[derive(Debug, Default)]
pub struct SystemInfo {
    pub sid: String,
    pub database: String,
    pub kernel: String,
    /// (bileşen, sürüm, destek paketi)
    pub components: Vec<(String, String, String)>,
}

pub fn system_info(c: &dyn Caller) -> Result<SystemInfo, SapError> {
    let r = c.call("RFC_SYSTEM_INFO", &[])?;
    let empty = Fields::new();
    let si = if let Some(Value::Row(f)) = r.get("RFCSI_EXPORT") { f } else { &empty };
    let field = |n: &str| get(si, n).trim().to_string();
    let components = match rows(c, "CVERS", &["COMPONENT", "RELEASE", "EXTRELEASE"], "", 200) {
        Ok((_, l)) if !l.is_empty() => l.into_iter().map(|r| (r[0].clone(), r[1].clone(), r[2].clone())).collect(),
        Err(e) if e.code == AUTH => return Err(e),
        // Tablo okuma yetkisi olmayabilir; SAP_BASIS sürümü sistem bilgisinden de gelir.
        _ => vec![("SAP_BASIS".into(), field("RFCSAPRL"), String::new())],
    };
    Ok(SystemInfo { sid: field("RFCSYSID"), database: field("RFCDBSYS"), kernel: field("RFCKERNRL"), components })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    type Yanit = Result<BTreeMap<String, Value>, SapError>;

    /// Yanıtları sırayla veren sahte SAP; çağrıları saklar.
    pub(crate) struct Sahte { yanit: RefCell<Vec<Yanit>>, pub cagri: RefCell<Vec<(String, Vec<(String, Value)>)>> }

    impl Caller for Sahte {
        fn call(&self, fm: &str, p: Params) -> Yanit {
            self.cagri.borrow_mut().push((fm.into(), p.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()));
            self.yanit.borrow_mut().remove(0)
        }
    }

    pub(crate) fn sahte(y: Vec<Yanit>) -> Sahte { Sahte { yanit: RefCell::new(y), cagri: RefCell::default() } }
    fn satir(l: &[(&str, &str)]) -> Fields { l.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
    pub(crate) fn hata(code: &str) -> Yanit { Err(SapError::new(code, format!("SAP hatası: {code}"))) }
    pub(crate) fn kaynak(l: &[&str]) -> Yanit {
        Ok(BTreeMap::from([("SOURCE_EXTENDED".to_string(), Value::Table(l.iter().map(|x| satir(&[("LINE", x)])).collect()))]))
    }
    fn tablo(meta: &[(&str, usize, usize)], data: &[&str]) -> Yanit {
        Ok(BTreeMap::from([
            ("FIELDS".to_string(), Value::Table(meta.iter().map(|(n, o, l)| satir(&[("FIELDNAME", n), ("OFFSET", &format!("{o:06}")), ("LENGTH", &format!("{l:06}"))])).collect())),
            ("DATA".to_string(), Value::Table(data.iter().map(|d| satir(&[("WA", d)])).collect())),
        ]))
    }
    fn deger(s: &Sahte, n: usize, ad: &str) -> Value { s.cagri.borrow()[n].1.iter().find(|x| x.0 == ad).unwrap().1.clone() }

    #[test]
    fn where_bolunur() {
        let uzun = "A = 'B  C''D' AND ".repeat(8) + "X = 'son'";
        let l = split_where(&uzun).unwrap();
        assert!(l.len() > 1 && l.iter().all(|x| x.chars().count() <= 72), "{l:?}");
        assert_eq!(l.join(" "), uzun);
        assert!(split_where(&format!("A = '{}'", "x y ".repeat(20))).is_err());
        assert!(split_where("  ").unwrap().is_empty());
    }

    #[test]
    fn kaynak_numarali() {
        let s = sahte(vec![kaynak(&["REPORT zprog.", "  WRITE 'ş'."])]);
        assert_eq!(read_source(&s, " zprog ").unwrap(), "* ZPROG (2 satır)\n    1  REPORT zprog.\n    2    WRITE 'ş'.");
        assert_eq!((s.cagri.borrow()[0].0.as_str(), deger(&s, 0, "PROGRAM_NAME")), ("RPY_PROGRAM_READ", Value::Text("ZPROG".into())));
    }

    #[test]
    fn yoksa_bulunamadi() {
        assert_eq!(read_source(&sahte(vec![hata("NOT_FOUND")]), "zyok").unwrap(), "ZYOK bulunamadı");
        assert_eq!(read_source(&sahte(vec![kaynak(&[])]), "zyok").unwrap(), "ZYOK bulunamadı");
        assert_eq!(read_function(&sahte(vec![tablo(&[], &[])]), "zyok").unwrap(), "ZYOK bulunamadı");
        assert_eq!(read_class(&sahte(vec![tablo(&[], &[])]), "zyok").unwrap(), "ZYOK bulunamadı");
        assert_eq!(table_structure(&sahte(vec![hata("NOT_FOUND")]), "zyok").unwrap(), "ZYOK bulunamadı");
        assert_eq!(read_table(&sahte(vec![hata("TABLE_NOT_AVAILABLE")]), "zyok", &[], None, None).unwrap(), "ZYOK bulunamadı");
        assert_eq!(read_source(&sahte(vec![hata("PERMISSION_ERROR")]), "z").unwrap_err().code, "PERMISSION_ERROR");
    }

    #[test]
    fn fonksiyon_include() {
        for (pname, inc) in [("SAPLZGRP", "LZGRPU01"), ("/ABC/SAPLX", "/ABC/LXU01")] {
            let s = sahte(vec![tablo(&[("PNAME", 0, 40), ("INCLUDE", 41, 2)], &[&format!("{pname:<40}|01")]), kaynak(&["FUNCTION z."])]);
            assert!(read_function(&s, "z_fm").unwrap().contains(inc));
            assert_eq!(deger(&s, 1, "PROGRAM_NAME"), Value::Text(inc.into()));
        }
    }

    #[test]
    fn sinif_metotlari() {
        let p = format!("{:=<30}", "ZCL_A");
        let s = sahte(vec![tablo(&[("NAME", 0, 40)], &[&format!("{p}CU"), &format!("{p}CM011")]), tablo(&[("METHODINDX", 0, 5), ("METHODNAME", 6, 61)], &["00037|GET_DATA"])]);
        assert_eq!(read_class(&s, "zcl_a").unwrap(), format!("* Sınıf ZCL_A: 2 include (her biri read_source ile okunur)\n{p}CM011  GET_DATA\n{p}CU"));
    }

    #[test]
    fn turkce_satir_bolunur() {
        let s = sahte(vec![tablo(&[("B", 0, 2), ("A", 3, 2)], &["ŞĞ|AB", "İ"])]);
        assert_eq!(read_table(&s, "ztab", &["b".into(), "a".into()], Some("X = 'ş'"), None).unwrap(), "B|A\nŞĞ|AB\nİ|");
        assert_eq!(deger(&s, 0, "ROWCOUNT"), Value::Text("100".into()));
    }

    #[test]
    fn satir_siniri() {
        for (istek, giden) in [(5000, "1000"), (0, "1")] {
            let s = sahte(vec![tablo(&[("A", 0, 1)], &[])]);
            assert_eq!(read_table(&s, "t", &[], None, Some(istek)).unwrap(), "Kayıt yok");
            assert_eq!(deger(&s, 0, "ROWCOUNT"), Value::Text(giden.into()));
        }
        // Sınıra gelen sonuç bütün tablo sanılmasın.
        let iki = || sahte(vec![tablo(&[("A", 0, 1)], &["1", "2"])]);
        assert_eq!(read_table(&iki(), "t", &[], None, Some(2)).unwrap(), "A\n1\n2\n(ilk 2 kayıt; daha fazlası olabilir)");
        assert_eq!(read_table(&iki(), "t", &[], None, Some(3)).unwrap(), "A\n1\n2");
        assert!(read_table(&sahte(vec![hata("DATA_BUFFER_EXCEEDED")]), "t", &[], None, None).unwrap_err().message.contains("daha az alan"));
    }

    #[test]
    fn nesne_arama() {
        let s = sahte(vec![tablo(&[("OBJECT", 0, 4), ("OBJ_NAME", 5, 40), ("DEVCLASS", 46, 30)], &[&format!("PROG|{:<40}|ZMM", "ZMM_R_A")])]);
        assert!(find_objects(&s, "zmm*'x", Some("prog"), Some("zmm")).unwrap().starts_with("PROG  ZMM_R_A "));
        let Value::Table(o) = deger(&s, 0, "OPTIONS") else { panic!() };
        let w = o.iter().map(|x| x["TEXT"].as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(w, "PGMID = 'R3TR' AND OBJ_NAME LIKE 'ZMM%''X' AND OBJECT = 'PROG' AND DEVCLASS = 'ZMM'");
    }

    #[test]
    fn sistem_ozellikleri() {
        let si = || Ok(BTreeMap::from([("RFCSI_EXPORT".to_string(), Value::Row(satir(&[("RFCSYSID", "ABC"), ("RFCDBSYS", "ORACLE"), ("RFCSAPRL", "700"), ("RFCKERNRL", "721")])))]));
        let i = system_info(&sahte(vec![si(), tablo(&[("COMPONENT", 0, 30), ("RELEASE", 31, 10), ("EXTRELEASE", 42, 10)], &[&format!("{:<30}|{:<10}|0021", "SAP_BASIS", "700")])])).unwrap();
        assert_eq!((i.sid.as_str(), i.database.as_str(), i.kernel.as_str()), ("ABC", "ORACLE", "721"));
        assert_eq!(i.components, [("SAP_BASIS".to_string(), "700".to_string(), "0021".to_string())]);
        // CVERS okunamazsa sürüm yine bilinir.
        assert_eq!(system_info(&sahte(vec![si(), hata("NOT_AUTHORIZED")])).unwrap().components, [("SAP_BASIS".to_string(), "700".to_string(), String::new())]);
        assert_eq!(system_info(&sahte(vec![hata("AUTH")])).unwrap_err().code, "AUTH");
    }
}
