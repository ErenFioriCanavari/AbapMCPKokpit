fn main() {
    // Tauri simgeyi izlemiyor; değişince exe'ye eskisi gömülüyordu.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
