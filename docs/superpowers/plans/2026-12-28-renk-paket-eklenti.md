# Renksiz VS Code, tüm paketler, plugin/skill anahtarları

**Spec:** docs/superpowers/specs/2026-12-28-renk-paket-eklenti-design.md  
**Yürütme:** bu oturumda, test önce; commit yok (istenmedi).

1. **Tüm paketler** (`musteri.rs`): `normalize_packages` yalnız `["*"]` listesini kabul eder ("*" iki sunucuda da hepsi demek). `cloud.rs` `*` reddeder. `sistem.rs`/`kit.rs` kural metninde "tüm paketler". Testler: `*` tek başına geçer, karışık reddedilir; vsp ve sap-adt'ye `*` yazılır.
2. **Renk** (`ayar.rs`, `sistem.rs`, `musteri.rs`, `main.rs`): `Settings.vsc_renk`; `set_painting(mcp, kokpit, on) -> Vec<String>` (atlanan müşteriler); renk `settings["sapKokpit.color"]`. Testler: kapat/aç renk korunur, başka ayar kalır; kapalıyken yeni müşteri ve renk değişimi boyamaz.
3. **Plugin ve skiller** (`uzanti.rs` yeni, `yedek.rs`, `dosya.rs`, `main.rs`): `list(claude, dir, home)`, `set(mcp, kokpit, id, tur, ad, acik)`. Testler: ayar dosyasının diğer alanları kalır, yedek alınır ve geri yüklenir; skill listesi ve durumu okunur.
4. **Arayüz** (`ui/app.js`, `en.json`): Ayarlar anahtarı, paket kutusu (kart ve yeni sistem), yeni sekme. Doğrulama: `cargo test`, `dil-denetle`, `node --check`.
5. **Hook doğrulaması:** kapalı plugin'le `claude -p` oturumu.

Dikkat: yorumlu workspace/ayar dosyası bozulmaz, atlanır ve söylenir; `claude` bulunamazsa skiller yine listelenir.
