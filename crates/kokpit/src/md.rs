//! Kural dosyalarında (`AGENTS.md`, `CLAUDE.md`) bölüm işlemleri. Metinler `\n` ile verilir; kullanıcının yazdığı yer değişmez.

/// `## ` başlıkları: (başlık, başlangıç, bitiş). Kokpit'in işaretli bölümü başlayınca önceki bölüm biter.
fn sections(t: &str) -> Vec<(&str, usize, usize)> {
    let (mut out, mut at, mut fence): (Vec<(&str, usize, usize)>, usize, bool) = (vec![], 0, false);
    let mut open = false;
    for l in t.split_inclusive('\n') {
        if l.trim_start().starts_with("```") {
            fence = !fence;
        }
        let head = l.strip_prefix("## ").filter(|_| !fence);
        if open && (head.is_some() || (!fence && l.starts_with("<!-- KOKPIT:"))) {
            if let Some(s) = out.last_mut() {
                s.2 = at;
            }
            open = false;
        }
        if let Some(h) = head {
            out.push((h.trim(), at, t.len()));
            open = true;
        }
        at += l.len();
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn section(t: &str, title: &str) -> Option<(usize, usize)> {
    sections(t).into_iter().find(|s| same(s.0, title)).map(|s| (s.1, s.2))
}

/// Metni bölümün sonuna ekler; bölüm yoksa dosyanın sonuna.
fn insert(t: &str, at: usize, text: &str) -> String {
    let (a, b) = (t[..at].trim_end(), t[at..].trim_start_matches('\n'));
    if b.is_empty() { format!("{a}\n\n{}\n", text.trim_end()) } else { format!("{a}\n\n{}\n\n{b}", text.trim_end()) }
}

/// Şablonda olup metinde olmayan `##` bölümlerini sona ekler.
pub fn add_missing(t: &str, template: &str) -> String {
    let mut out = t.to_string();
    for (title, a, b) in sections(template) {
        if section(&out, title).is_none() {
            out = insert(&out, out.len(), &template[a..b]);
        }
    }
    out
}

/// Bölümde `### ad` yoksa ekler.
pub fn add_sub(t: &str, title: &str, name: &str, body: &str) -> String {
    let Some((a, b)) = section(t, title) else { return t.into() };
    if t[a..b].lines().any(|l| l.strip_prefix("### ").is_some_and(|h| same(h.trim().trim_matches('`'), name))) {
        return t.into();
    }
    insert(t, b, &format!("### {name}\n\n{body}"))
}

/// `<!-- AUTO:ad:START ... -->` bloğunu yeniler; yoksa bölümün sonuna koyar (bölüm de yoksa açar).
pub fn put_auto(t: &str, name: &str, title: &str, body: &str) -> String {
    let (start, end) = (format!("<!-- AUTO:{name}:START"), format!("<!-- AUTO:{name}:END -->"));
    let block = format!("{start} - SAP Kokpit yeniler, elle düzenleme -->\n{}\n{end}", body.trim_end());
    if let Some((a, b)) = t.find(&start).and_then(|a| Some((a, a + t[a..].find(&end)? + end.len()))) {
        return format!("{}{block}{}", &t[..a], &t[b..]);
    }
    match section(t, title) {
        Some((_, b)) => insert(t, b, &block),
        None => insert(t, t.len(), &format!("## {title}\n\n{block}")),
    }
}

/// Metni `\n` ile değiştirir, dosyanın kendi satır sonunu korur.
pub fn keep_eol(old: &str, f: impl Fn(&str) -> String) -> String {
    let new = f(&old.replace("\r\n", "\n"));
    if old.contains("\r\n") { new.replace('\n', "\r\n") } else { new }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bolumler_yerinde_kalir() {
        let t = "# A\n\n## Bir\nx\n```\n## kod\n```\n\n<!-- KOKPIT:SISTEM:START - x -->\n## SAP\ny\n<!-- KOKPIT:SISTEM:END -->\n";
        assert_eq!(sections(t).iter().map(|s| s.0).collect::<Vec<_>>(), ["Bir", "SAP"]);
        let n = add_sub(t, "Bir", "app", "not");
        assert!(n.contains("```\n\n### app\n\nnot\n\n<!-- KOKPIT:SISTEM:START"), "{n}");
        assert_eq!(add_sub(&n, "bir", "APP", "z"), n);
        let n = put_auto(t, "X", "Bir", "1");
        assert!(n.contains("END -->\n\n<!-- KOKPIT:SISTEM") && put_auto(&n, "X", "Bir", "1") == n);
        let m = add_missing(t, "# S\n\n## BIR\nq\n\n## İki\nz\n");
        assert!(m.ends_with("<!-- KOKPIT:SISTEM:END -->\n\n## İki\nz\n") && !m.contains("\nq"), "{m}");
        assert_eq!(keep_eol("a\r\nb\r\n", |t| t.replace('a', "c\n")), "c\r\n\r\nb\r\n");
    }
}
