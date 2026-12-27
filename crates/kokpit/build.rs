use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn main() {
    // Tauri simgeyi izlemiyor; değişince exe'ye eskisi gömülüyordu.
    println!("cargo:rerun-if-changed=icons");
    kit();
    tauri_build::build()
}

/// `sablon\kit` altındaki dosyaları exe'ye gömer: `(yol, metin)` listesi.
fn kit() {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).expect("sablon/kit okunamadı").flatten() {
            let r = format!("{rel}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() { walk(&e.path(), &format!("{r}/"), out) } else { out.push(r) }
        }
    }
    println!("cargo:rerun-if-changed=sablon/kit");
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("sablon").join("kit");
    let mut files = vec![];
    walk(&root, "", &mut files);
    files.sort();
    let mut s = String::from("[\n");
    for f in &files {
        writeln!(s, "({f:?}, include_str!({:?})),", root.join(f)).unwrap();
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("kit.rs"), s + "]").unwrap();
}
