// SAP Kokpit: MCP klasöründeki müşteri/SAP sistemlerini tek pencereden yönetir.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adt;
mod arsiv;
mod ayar;
mod ayaryedek;
mod baglanti;
mod belge;
mod bilgi;
mod bildirim;
mod cloud;
mod detay;
mod dil;
mod dosya;
mod duzenle;
mod ekle;
mod fark;
mod gecmis;
mod gereksinim;
mod guncelle;
mod islem;
mod kdurum;
mod kit;
mod kullanim;
mod esitle;
mod kural;
mod kurulum;
mod md;
mod musteri;
mod onarim;
mod paylas;
mod gui;
mod sapgui;
mod sistem;
mod son;
mod tasi;
mod uygulama;
mod uzanti;
mod yedek;

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Paths {
    /// Boşsa Kokpit henüz kurulmamıştır.
    mcp: PathBuf,
    kokpit: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ortam {
    mcp_dir: String,
    version: String,
    /// Program hâlâ proje klasörünün içinde: kurulum tamamlanmalı.
    eski_duzen: bool,
    /// Proje klasörü bulundu mu? false ise arayüz ilk kurulumu gösterir.
    kurulu: bool,
    kurulum_yeri: String,
    /// Komut satırında verilen müşteri (ör. `Kokpit.exe Ornek`): açılışta o sayfa gösterilir.
    baslangic: Option<String>,
    /// Önerilen pencere renkleri.
    renkler: Vec<&'static str>,
}

#[derive(Serialize)]
struct Kullanim {
    araclar: Vec<kullanim::Tool>,
    #[serde(flatten)]
    gecmis: gecmis::History,
}

fn arg_customer(args: &[String]) -> Option<String> {
    args.iter().skip(1).find(|a| !a.starts_with('-')).cloned()
}

/// Proje klasörü: seçilen klasör. 1.7 ve öncesinin düzeninde Kokpit o klasörün içindedir; işaretli ilk üst klasör alınır.
fn find_mcp_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let near = exe.iter().flat_map(|e| e.ancestors()).find(|d| guncelle::is_marked(d)).map(Path::to_path_buf);
    let near = near.filter(|_| std::env::var_os("SAP_KOKPIT_MCP").is_none());
    near.or_else(kasa::project_dir).filter(|d| guncelle::is_marked(d))
}

#[tauri::command]
fn ortam(p: State<'_, Paths>) -> Ortam {
    Ortam {
        mcp_dir: p.mcp.to_string_lossy().to_string(),
        version: VERSION.into(),
        eski_duzen: kurulum::old_layout(&p.mcp),
        kurulu: !p.mcp.as_os_str().is_empty(),
        // Seçilmiş klasör bulunamıyorsa (ör. takılı olmayan disk) o yol gösterilir.
        kurulum_yeri: kasa::project_dir().map_or_else(guncelle::default_dir, |d| d.to_string_lossy().to_string()),
        baslangic: arg_customer(&std::env::args().collect::<Vec<_>>()),
        renkler: sistem::COLORS.to_vec(),
    }
}

#[tauri::command]
fn musteriler(p: State<'_, Paths>) -> Vec<musteri::Customer> {
    musteri::expire_writes(&p.mcp, &p.kokpit);
    musteri::scan(&p.mcp)
}

/// Müşteri sayfasındaki "Düzelt" düğmesi.
#[tauri::command]
async fn musteri_onar(p: State<'_, Paths>, id: String, tur: String, sistem: String) -> Result<String, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || onarim::run(&mcp, &kokpit, &id, &tur, &sistem)).await
}

/// Müşteri sayfasındaki "Yeniden kur" düğmesi.
#[tauri::command]
async fn musteri_kur(p: State<'_, Paths>, id: String) -> Result<onarim::Report, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || onarim::setup(&mcp, &kokpit, &id)).await
}

#[tauri::command]
async fn durum(p: State<'_, Paths>, id: String) -> Result<islem::Status, String> {
    let mcp = p.mcp.clone();
    tauri::async_runtime::spawn_blocking(move || musteri::find(&mcp, &id).map(|c| islem::status(&c)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn calistir(p: State<'_, Paths>, id: String, islem: String, uygulama: Option<String>, oturum: Option<String>) -> Result<String, String> {
    let c = musteri::find(&p.mcp, &id)?;
    if let Some(a) = &uygulama {
        if !uygulama::list(&p.mcp.join(&id)).iter().any(|x| &x.klasor == a) {
            return Err(format!("{a} uygulaması bulunamadı; Yenile'ye basın."));
        }
    }
    // Claude güncel kurallar olmadan açılmaz. VS Code açılır: bozuk ayar dosyası orada düzeltilebilsin.
    let kurallar = if islem == "klasor" { Ok(()) } else { kural::sync(&p.mcp, &p.kokpit, &id).map(|_| ()) };
    if islem == "claude" {
        kurallar.clone()?;
    }
    let mut mesaj = islem::run(&p.mcp, &c, &islem, uygulama.as_deref(), oturum.as_deref())?;
    if let Err(e) = kurallar {
        mesaj = format!("Kurallar güncellenemedi: {e}");
    }
    if islem != "klasor" {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let _ = son::record(&p.kokpit, &id, ms); // kayıt yazılamasa da müşteri açıldı
    }
    Ok(mesaj)
}

#[tauri::command]
fn son_calisma(p: State<'_, Paths>) -> std::collections::BTreeMap<String, son::Last> {
    son::read(&p.kokpit)
}

#[tauri::command]
fn mcp_klasoru_ac(p: State<'_, Paths>) -> Result<(), String> {
    std::process::Command::new("explorer.exe").arg(&p.mcp).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn kurallar(p: State<'_, Paths>, id: String) -> Result<String, String> {
    musteri::find(&p.mcp, &id)?;
    dosya::read_text(&p.mcp.join(&id).join("CLAUDE.md")).ok_or_else(|| "CLAUDE.md bulunamadı.".into())
}

/// Kokpit'in yazdığı kural dosyaları. Henüz yazılmadıysa şimdi yazılır.
#[tauri::command]
fn kokpit_kurallari(p: State<'_, Paths>, id: String) -> Result<Vec<kural::RuleFile>, String> {
    kural::sync(&p.mcp, &p.kokpit, &id)
}

#[tauri::command]
async fn belgeler(p: State<'_, Paths>, id: String) -> Result<Vec<belge::Doc>, String> {
    musteri::find(&p.mcp, &id)?;
    let dir = p.mcp.join(&id);
    arka_planda(move || Ok(belge::list(&dir))).await
}

#[tauri::command]
async fn belge_ara(p: State<'_, Paths>, id: String, metin: String) -> Result<Vec<belge::Hit>, String> {
    musteri::find(&p.mcp, &id)?;
    let dir = p.mcp.join(&id);
    arka_planda(move || Ok(belge::search(&dir, &metin))).await
}

#[tauri::command]
async fn belge_oku(p: State<'_, Paths>, id: String, yol: String) -> Result<String, String> {
    musteri::find(&p.mcp, &id)?;
    let dir = p.mcp.join(&id);
    arka_planda(move || belge::read(&dir, &yol)).await
}

/// Arşive alınacak nesneleri SAP'de arar: ad, paket veya request.
#[tauri::command]
async fn arsiv_ara(p: State<'_, Paths>, id: String, sistem: String, onay: bool, metin: String) -> Result<serde_json::Value, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || arsiv::search(&mcp, &kokpit, &id, &canli_onayi(&mcp, &id, &sistem, onay)?, &metin)).await
}

/// Seçilen include'ların ana programlarını SAP'de bulur.
#[tauri::command]
async fn arsiv_ana_program(p: State<'_, Paths>, id: String, sistem: String, onay: bool, nesneler: serde_json::Value) -> Result<serde_json::Value, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || arsiv::main_programs(&mcp, &kokpit, &id, &canli_onayi(&mcp, &id, &sistem, onay)?, nesneler)).await
}

#[tauri::command]
async fn arsiv_kaydet(p: State<'_, Paths>, id: String, sistem: String, onay: bool, nesneler: serde_json::Value, ana: serde_json::Value, request: String) -> Result<serde_json::Value, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || arsiv::save(&mcp, &kokpit, &id, &canli_onayi(&mcp, &id, &sistem, onay)?, nesneler, ana, &request)).await
}

/// Belgeyi Gezgin'de seçili gösterir.
#[tauri::command]
fn belge_goster(p: State<'_, Paths>, id: String, yol: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    musteri::find(&p.mcp, &id)?;
    let dir = p.mcp.join(&id);
    belge::check(&dir, &yol)?;
    // Windows dosya adında tırnak olamaz; yol tırnak içinde güvenle verilir.
    let file = dir.join(yol.replace('/', "\\"));
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn not_kaydet(p: State<'_, Paths>, id: String, yol: String, eski: String, baslik: String, metin: String) -> Result<String, String> {
    musteri::find(&p.mcp, &id)?;
    belge::save_note(&p.mcp.join(&id), &yol, &eski, &baslik, &metin)
}

#[tauri::command]
fn sifre_kaydet(p: State<'_, Paths>, id: String, sistem: String, kullanici: String, sifre: String) -> Result<(), String> {
    let c = musteri::find(&p.mcp, &id)?;
    let s = musteri::find_system(&c, &sistem)?;
    let kullanici = kullanici.trim();
    if kullanici.is_empty() || sifre.is_empty() {
        return Err("Kullanıcı ve şifre boş olamaz.".into());
    }
    musteri::check_user(&s, kullanici)?;
    if s.launcher == adt::LAUNCHER {
        adt::set_user(&p.mcp, &p.kokpit, &id, &sistem, kullanici)?;
    }
    let target = s.cred_target.clone().ok_or("Bu sistem Windows kasasını kullanmıyor.")?;
    kasa::write(&target, kullanici, &sifre)?;
    for x in c.systems.iter().filter(|x| x.cred_target.as_ref() == Some(&target)) {
        bilgi::set_rejected(&p.mcp.join(&id), x, false);
    }
    Ok(())
}

#[tauri::command]
fn sifre_sil(p: State<'_, Paths>, id: String, sistem: String) -> Result<(), String> {
    let s = musteri::find_system(&musteri::find(&p.mcp, &id)?, &sistem)?;
    kasa::delete(&s.cred_target.ok_or("Bu sistem Windows kasasını kullanmıyor.")?)
}

/// SAP GUI'deki sistemler (notlar okunmaz).
#[tauri::command]
fn sap_listesi() -> Vec<sapgui::GuiSystem> {
    sapgui::list()
}

/// Canlı sisteme ancak kullanıcı arayüzde onay verdiyse bağlanılır.
fn canli_onayi(mcp: &Path, id: &str, sistem: &str, onay: bool) -> Result<musteri::System, String> {
    let s = musteri::find_system(&musteri::find(mcp, id)?, sistem)?;
    if s.live && !onay {
        return Err(format!("{id} · {sistem} canlı bir sistem; bağlanmak için onay gerekir."));
    }
    Ok(s)
}

/// Uzun sürebilen işi arayüzü dondurmadan çalıştırır.
async fn arka_planda<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// GitHub'da daha yeni bir sürüm varsa bilgisi.
#[tauri::command]
async fn guncelleme_bak() -> Result<Option<guncelle::Update>, String> {
    arka_planda(|| guncelle::check(VERSION)).await
}

/// Son sürümün kurulumunu başlatır; kurulum bitince Kokpit'i yeniden açar.
#[tauri::command]
async fn guncelle_kur(app: tauri::AppHandle, p: State<'_, Paths>) -> Result<(), String> {
    // Deneme klasörüyle açılan kopya, kurulu olanın yerine geçmez.
    if std::env::var_os("SAP_KOKPIT_MCP").is_some() {
        return Err("Kokpit deneme klasörüyle açılmış; Başlat menüsünden açıp yeniden deneyin.".into());
    }
    let mcp = p.mcp.clone();
    arka_planda(move || guncelle::install(&mcp, VERSION)).await?;
    app.exit(0);
    Ok(())
}

/// Önceki sürümün proje klasöründe kalan program dosyalarını Geri Dönüşüm Kutusu'na gönderir.
#[tauri::command]
async fn eski_program_sil(p: State<'_, Paths>) -> Result<(), String> {
    let mcp = p.mcp.clone();
    arka_planda(move || kurulum::recycle_leftovers(&mcp)).await
}

#[tauri::command]
fn sinir_kaydet(p: State<'_, Paths>, id: String, yuzde: Option<u8>) -> Result<(), String> {
    ayar::set_limit(&p.kokpit, &id, yuzde)
}

/// Windows'un klasör seçme penceresini açar.
#[tauri::command]
async fn klasor_sec(w: tauri::WebviewWindow, baslangic: String, musteri: Option<bool>) -> Result<Option<String>, String> {
    let sahip = w.hwnd().map_or(0, |h| h.0 as isize);
    let baslik = dil::tr(if musteri == Some(true) { "Eklenecek müşteri klasörünü seçin" } else { "Proje klasörünü seçin" });
    arka_planda(move || tasi::pick(sahip, &baslangic, &baslik)).await
}

/// Seçilen klasör müşteri olarak eklenebilir mi?
#[tauri::command]
async fn klasor_incele(p: State<'_, Paths>, yol: String) -> Result<ekle::Plan, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || ekle::inspect(&mcp, &yol)).await
}

/// Var olan klasörü müşteri olarak ekler; adımlar "tasima" olayıyla bildirilir.
#[tauri::command]
async fn klasor_ekle(app: tauri::AppHandle, p: State<'_, Paths>, yol: String, ad: String) -> Result<ekle::Done, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let mut done = ekle::add(&mcp, &kokpit, &yol, &ad, &|m| {
            let _ = app.emit("tasima", m);
        })?;
        done.uyarilar.extend(uzantilari_esitle(&mcp, &kokpit));
        Ok(done)
    })
    .await
}

/// Seçilen klasörün durumu: boş mu, içinde taşınmış bir Kokpit klasörü var mı?
#[tauri::command]
async fn klasor_tara(p: State<'_, Paths>, yol: String) -> Result<tasi::Scan, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || tasi::scan(&mcp, &yol)).await
}

#[tauri::command]
async fn klasor_durumu(p: State<'_, Paths>) -> Result<tasi::State, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || Ok(tasi::state(&mcp))).await
}

/// Proje klasörünü değiştirir ve Kokpit'i yeniden açar. `islem`: tasi, baglan veya kur.
#[tauri::command]
async fn klasor_degistir(app: tauri::AppHandle, p: State<'_, Paths>, islem: String, yol: String, gelistirici: Option<String>) -> Result<(), String> {
    let (mcp, kokpit, pencere) = (p.mcp.clone(), p.kokpit.clone(), app.clone());
    if kurulum::old_layout(&mcp) {
        return Err("Önce kurulumu tamamlayın: sol üstteki butonla Kokpit Program Files klasörüne kurulur.".into());
    }
    arka_planda(move || {
        let kok = match islem.as_str() {
            "tasi" => tasi::relocate(&mcp, &yol, &|m| {
                let _ = pencere.emit("tasima", m);
            })?,
            "baglan" => tasi::connect(&mcp, &yol)?,
            "kur" => tasi::fresh(&mcp, &yol)?,
            _ => return Err(format!("Bilinmeyen işlem: {islem}")),
        };
        let yeni = kok.join("_kokpit");
        if let Some(ad) = gelistirici.filter(|a| !a.trim().is_empty()) {
            ayar::set_developer(&yeni, &ad)?;
        }
        if !mcp.as_os_str().is_empty() {
            let veri = gecmis::data_dir(&yeni);
            let _ = kurulum::copy_history(&gecmis::data_dir(&kokpit), &veri);
            let _ = gecmis::add_root(&veri, &mcp); // olmazsa yalnızca eski kullanım "Diğer klasörler"e yazılır
        }
        // Deneme klasörüyle açılan Kokpit yeni klasörde de deneme olarak kalır.
        if std::env::var_os("SAP_KOKPIT_MCP").is_some() {
            std::env::set_var("SAP_KOKPIT_MCP", &kok);
        } else {
            kasa::set_project_dir(&kok)?;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        guncelle::start_after_exit(&exe).map_err(|e| format!("Klasör hazır ama {e}"))
    })
    .await?;
    app.exit(0);
    Ok(())
}

/// Kokpit dışında taşınmış klasördeki eski yolları yeniler.
#[tauri::command]
async fn klasor_onar(p: State<'_, Paths>) -> Result<(usize, Vec<String>), String> {
    let mcp = p.mcp.clone();
    arka_planda(move || tasi::repair(&mcp)).await
}

/// Taşımadan kalan eski klasör: Geri Dönüşüm Kutusu'na gönderir veya olduğu yerde bırakıp hatırlatmayı kapatır.
#[tauri::command]
async fn eski_klasor(p: State<'_, Paths>, sil: bool) -> Result<(), String> {
    let mcp = p.mcp.clone();
    arka_planda(move || if sil { tasi::recycle_old(&mcp) } else { tasi::forget(&mcp) }).await
}

#[tauri::command]
async fn kullanim_oku(p: State<'_, Paths>) -> Result<Kullanim, String> {
    let (mcp, dir) = (p.mcp.clone(), gecmis::data_dir(&p.kokpit));
    arka_planda(move || {
        let kayit = gecmis::load(&dir).unwrap_or_default();
        let kokler: Vec<_> = std::iter::once(mcp).chain(kayit.kokler).collect();
        let mut araclar = kullanim::read(&kokler, &kayit.adlar);
        let gecmis = gecmis::update(&dir, &mut araclar);
        Ok(Kullanim { araclar, gecmis })
    })
    .await
}

/// Seçilen değişiklik kayıtlarını Kokpit'in listesinden siler.
#[tauri::command]
async fn degisiklik_sil(p: State<'_, Paths>, kimlikler: Vec<String>) -> Result<(), String> {
    let dir = gecmis::data_dir(&p.kokpit);
    arka_planda(move || gecmis::delete_changes(&dir, kimlikler)).await
}

/// Değişikliklerin kodu; Claude'un kaydından o anda okunur.
#[tauri::command]
async fn degisiklik_kodu(p: State<'_, Paths>, kimlikler: Vec<String>) -> Result<Vec<fark::Code>, String> {
    let dir = gecmis::data_dir(&p.kokpit);
    arka_planda(move || Ok(fark::read(&kullanim::claude_dir(), &gecmis::changes(&dir, &kimlikler)?))).await
}

/// Kuralların ve ajanların müşterilerdeki durumu.
#[tauri::command]
async fn kural_durumu(p: State<'_, Paths>) -> Result<Vec<kdurum::Row>, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || Ok(kdurum::list(&mcp, &uzanti::claude_home()))).await
}

/// Kokpit'te hazırlanan raporu İndirilenler klasörüne HTML olarak yazar ve Gezgin'de gösterir.
#[tauri::command]
fn rapor_kaydet(ad: String, html: String) -> Result<String, String> {
    let ad = sistem::folder_name(&ad)?;
    let path = indirilenler().join(format!("{ad}.html"));
    dosya::write_safe(&path, &html).map_err(|e| format!("Dosya yazılamadı: {e}"))?;
    goster(&path);
    Ok(format!("{ad}.html"))
}

#[derive(Serialize)]
struct Yedeklendi {
    dosya: String,
    musteri: usize,
    uyarilar: Vec<String>,
}

/// Ayarların yedeğini İndirilenler klasörüne yazar.
#[tauri::command]
async fn ayar_yedekle(p: State<'_, Paths>) -> Result<Yedeklendi, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let y = ayaryedek::make(&mcp, &kokpit)?;
        let dosya = ayaryedek::file_name();
        let path = indirilenler().join(&dosya);
        dosya::write_safe(&path, &y.metin).map_err(|e| format!("Dosya yazılamadı: {e}"))?;
        goster(&path);
        Ok(Yedeklendi { dosya, musteri: y.musteri, uyarilar: y.uyarilar })
    }).await
}

#[tauri::command]
async fn ayar_yedek_ozeti(p: State<'_, Paths>, metin: String) -> Result<ayaryedek::Preview, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || ayaryedek::preview(&mcp, &kokpit, &metin)).await
}

#[tauri::command]
async fn ayar_yedek_yukle(p: State<'_, Paths>, metin: String, ayarlar: bool) -> Result<ayaryedek::Restored, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let mut r = ayaryedek::restore(&mcp, &kokpit, &metin, ayarlar)?;
        r.uyarilar.extend(uzantilari_esitle(&mcp, &kokpit));
        Ok(r)
    }).await
}

/// Aylık kullanım raporunu İndirilenler klasörüne yazar ve Gezgin'de gösterir.
#[tauri::command]
fn kullanim_raporu(p: State<'_, Paths>, ay: String) -> Result<String, String> {
    let path = gecmis::report(&gecmis::data_dir(&p.kokpit), &ay, &indirilenler())?;
    goster(&path);
    Ok(path.file_name().unwrap_or_default().to_string_lossy().to_string())
}

fn indirilenler() -> PathBuf {
    let home = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
    let d = home.join("Downloads");
    if d.is_dir() { d } else { home }
}

/// Dosyayı Gezgin'de seçili gösterir.
fn goster(path: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
}

#[tauri::command]
async fn bildir(baslik: String, metin: String) -> Result<(), String> {
    arka_planda(move || bildirim::show(&baslik, &metin)).await
}

/// Süresi dolan yazma izinlerini kapatır; kapatılan müşterileri döner.
#[tauri::command]
fn yazma_suresi(p: State<'_, Paths>) -> Vec<String> {
    musteri::expire_writes(&p.mcp, &p.kokpit)
}

#[tauri::command]
async fn kullanim_tazele() -> Result<(), String> {
    arka_planda(kullanim::refresh_claude).await
}

#[tauri::command]
fn kullanim_sayfasi(arac: String) -> Result<(), String> {
    let url = kullanim::page(&arac).ok_or("Bilinmeyen araç.")?;
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Gerekli programlar ve VS Code eklentileri.
#[tauri::command]
async fn gereksinimler(p: State<'_, Paths>) -> Result<Vec<gereksinim::Tool>, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || Ok(gereksinim::list(musteri::scan(&mcp).iter().any(|c| c.cloud.is_some())))).await
}

#[tauri::command]
async fn gereksinim_kur(kod: String) -> Result<(), String> {
    arka_planda(move || gereksinim::install(&kod)).await
}

/// Kurulum sihirbazı eksiklerin kurulmasını istedi mi? Yalnızca ilk soruşta true döner.
#[tauri::command]
fn gereksinim_istegi(p: State<'_, Paths>) -> bool {
    ayar::take_tools_request(&p.kokpit)
}

/// explorer.exe, adresteki `?` ve `=` işaretlerini parametre sanabilir.
#[tauri::command]
fn gereksinim_sayfasi(kod: String) -> Result<(), String> {
    let url = gereksinim::page(&kod).ok_or("Bilinmeyen bileşen.")?;
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn adres_bul(p: State<'_, Paths>, sunucu: String, instance: String) -> Result<sistem::Address, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || sistem::detect(&mcp, &sunucu, &instance)).await
}

#[tauri::command]
async fn adres_yenile(p: State<'_, Paths>, id: String, sistem: String, onay: bool) -> Result<String, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        canli_onayi(&mcp, &id, &sistem, onay)?;
        let r = sistem::refresh_address(&mcp, &kokpit, &id, &sistem)?;
        adt::pin_if_missing(&mcp, &kokpit, &id, &sistem);
        Ok(esitle::after_change(&mcp, &kokpit, &id).map_or(r.clone(), |e| format!("{r} {e}")))
    }).await
}

#[tauri::command]
fn client_degistir(p: State<'_, Paths>, id: String, sistem: String, client: String) -> Result<Option<String>, String> {
    sistem::set_client(&p.mcp, &p.kokpit, &id, &sistem, &client)?;
    Ok(esitle::after_change(&p.mcp, &p.kokpit, &id)) // eski client'ın bilgisi kurallarda kalmasın
}

#[tauri::command]
async fn sistem_duzenle(p: State<'_, Paths>, id: String, sistem: String, bilgi: duzenle::EditSystem) -> Result<duzenle::Done, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let mut done = duzenle::update_system(&mcp, &kokpit, &id, &sistem, &bilgi, kasa::rename)?;
        if let Some(e) = esitle::after_change(&mcp, &kokpit, &id) {
            done.uyari = Some([done.uyari.unwrap_or_default(), e].join(" ").trim().to_string());
        }
        adt::pin_if_missing(&mcp, &kokpit, &id, &sistem);
        Ok(done)
    }).await
}

#[tauri::command]
fn sistem_sil(p: State<'_, Paths>, id: String, sistem: String) -> Result<duzenle::Done, String> {
    let done = duzenle::delete_system(&p.mcp, &p.kokpit, &id, &sistem, kasa::delete)?;
    let _ = bilgi::sync(&p.mcp, &p.kokpit, &id);
    Ok(done)
}

/// Kokpit'in kasadaki kayıtlarının adları (şifreler okunmaz).
fn kasa_kayitlari() -> Vec<String> {
    kasa::list(&format!("{}*", kasa::PREFIX)).into_iter().map(|(t, _)| t).collect()
}

#[tauri::command]
async fn musteri_duzenle(p: State<'_, Paths>, id: String, bilgi: duzenle::EditCustomer) -> Result<duzenle::Done, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let mut done = duzenle::update_customer(&mcp, &kokpit, &id, &bilgi, &kasa_kayitlari(), kasa::rename)?;
        if done.id != id {
            if let Err(e) = gecmis::rename(&gecmis::data_dir(&kokpit), &id, &done.id) {
                done.uyari = Some([done.uyari.unwrap_or_default(), e].join(" ").trim().to_string());
            }
        }
        Ok(done)
    })
    .await
}

#[tauri::command]
async fn musteri_sil(p: State<'_, Paths>, id: String) -> Result<duzenle::Done, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || duzenle::delete_customer(&mcp, &kokpit, &id, &kasa_kayitlari(), duzenle::recycle, kasa::delete)).await
}

#[tauri::command]
async fn baglanti_dene(p: State<'_, Paths>, id: String, sistem: String, onay: bool) -> Result<baglanti::Outcome, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        let s = canli_onayi(&mcp, &id, &sistem, onay)?;
        let r = baglanti::test(&s)?;
        if r.ok || r.giris_hatasi {
            bilgi::set_rejected(&mcp.join(&id), &s, r.giris_hatasi);
        }
        Ok(r)
    })
    .await
}

/// Sistemi SAP GUI'de açar. Canlı sistemde ve kayıt belirsizse önce ne gerektiğini döndürür.
#[tauri::command]
async fn sap_gui_ac(p: State<'_, Paths>, id: String, sistem: String, onay: bool, kayit: Option<String>, yeniden: bool) -> Result<gui::Outcome, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        let s = musteri::find_system(&musteri::find(&mcp, &id)?, &sistem)?;
        gui::open(&mcp.join(&id), &s, onay, kayit.as_deref(), yeniden)
    })
    .await
}

/// Sistem özelliklerini SAP'den okur, müşterinin kurallarına yazar.
#[tauri::command]
async fn sistem_bilgisi_oku(p: State<'_, Paths>, id: String, sistem: String, onay: bool) -> Result<bilgi::Done, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let r = bilgi::read(&mcp, &kokpit, &id, &canli_onayi(&mcp, &id, &sistem, onay)?)?;
        esitle::apply(&mcp, &kokpit, &id, esitle::Mode::Bos)?;
        Ok(r)
    }).await
}

#[tauri::command]
fn cloud_duzenle(p: State<'_, Paths>, id: String, bilgi: cloud::EditCloud) -> Result<(), String> {
    cloud::update(&p.mcp, &p.kokpit, &id, &bilgi)
}

#[tauri::command]
async fn cloud_yeniden_baslat(p: State<'_, Paths>, id: String) -> Result<(), String> {
    let mcp = p.mcp.clone();
    arka_planda(move || cloud::restart(&mcp, &id, std::time::Duration::from_secs(4))).await
}

#[tauri::command]
fn cloud_denetle(p: State<'_, Paths>, id: String) -> Result<Vec<String>, String> {
    cloud::check(&p.mcp, &id)
}

#[tauri::command]
fn kural_kaydet(p: State<'_, Paths>, id: String, eski: String, yeni: String) -> Result<(), String> {
    musteri::save_rules(&p.mcp, &p.kokpit, &id, &eski, &yeni)
}

/// Müşterinin ayarlarını (kullanıcı ve şifre olmadan) İndirilenler klasörüne yazar.
#[tauri::command]
fn musteri_aktar(p: State<'_, Paths>, id: String) -> Result<String, String> {
    let text = paylas::export(&p.mcp, &id)?;
    let path = indirilenler().join(format!("{id}.kokpit.json"));
    dosya::write_safe(&path, &text).map_err(|e| format!("Dosya yazılamadı: {e}"))?;
    goster(&path);
    Ok(path.file_name().unwrap_or_default().to_string_lossy().to_string())
}

#[tauri::command]
fn aktarim_ozeti(metin: String) -> Result<paylas::Preview, String> {
    paylas::preview(&metin)
}

#[tauri::command]
async fn musteri_al(p: State<'_, Paths>, metin: String, kullanici: String) -> Result<String, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let id = paylas::import(&mcp, &kokpit, &metin, &kullanici)?;
        let _ = kural::sync(&mcp, &kokpit, &id); // müşteri eklendi; yazılamadıysa açılırken yeniden denenir
        Ok(id)
    }).await
}

#[tauri::command]
async fn vsp_durumu(p: State<'_, Paths>) -> Result<guncelle::VspState, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || Ok(guncelle::vsp_state(&mcp))).await
}

#[tauri::command]
async fn vsp_guncelle(p: State<'_, Paths>) -> Result<Vec<String>, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || guncelle::update_vsp(&mcp)).await
}

#[tauri::command]
fn renk_degistir(p: State<'_, Paths>, id: String, renk: String) -> Result<(), String> {
    sistem::set_color(&p.mcp, &p.kokpit, &id, &renk)
}

#[tauri::command]
fn vsc_renk_kaydet(p: State<'_, Paths>, acik: bool) -> Result<Vec<String>, String> {
    sistem::set_painting(&p.mcp, &p.kokpit, acik)
}

#[tauri::command]
fn musteri_tema_kaydet(p: State<'_, Paths>, acik: bool) -> Result<(), String> {
    ayar::set_customer_theme(&p.kokpit, acik)
}

#[tauri::command]
async fn uzantilar(p: State<'_, Paths>, id: String) -> Result<uzanti::Uzantilar, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || uzanti::list(&mcp, &id, &uzanti::claude_home(), uzanti::ask_claude)).await
}

#[tauri::command]
fn uzanti_kaydet(p: State<'_, Paths>, id: String, plugin: bool, ad: String, acik: bool) -> Result<(), String> {
    uzanti::set(&p.mcp, &p.kokpit, &id, plugin, &ad, acik)
}

/// Müşterideki bütün plugin'leri ve Kokpit'e ait olmayan skill'leri kapatır.
#[tauri::command]
async fn uzantilari_kapat(p: State<'_, Paths>, id: String) -> Result<uzanti::Kapatilan, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || uzanti::close_all(&mcp, &kokpit, &id, &uzanti::claude_home(), uzanti::ask_claude)).await
}

/// Ayarlar'daki liste: plugin ve skill'lerin bütün müşterilerdeki durumu.
#[tauri::command]
async fn uzanti_genel(p: State<'_, Paths>) -> Result<uzanti::Genel, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || uzanti::overview(&mcp, &kokpit, &uzanti::claude_home(), uzanti::ask_claude)).await
}

/// Bir plugin'i veya skill'i bütün müşterilerde açar, kapatır; uygulanamayan müşterileri döner.
#[tauri::command]
async fn uzanti_genel_kaydet(p: State<'_, Paths>, plugin: bool, ad: String, acik: bool) -> Result<Vec<String>, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || uzanti::set_all(&mcp, &kokpit, &uzanti::claude_home(), plugin, &ad, acik, uzanti::ask_claude)).await
}

/// Kokpit'e ait olmayan her şeyi bütün müşterilerde kapatır.
#[tauri::command]
async fn uzanti_genel_kapat(p: State<'_, Paths>) -> Result<Vec<String>, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || uzanti::close_everywhere(&mcp, &kokpit, &uzanti::claude_home(), uzanti::ask_claude)).await
}

/// Bütün müşterilerde varsayılan olarak kapalı olsun mu; uygulanamayan müşterileri döner.
#[tauri::command]
async fn uzanti_varsayilan_kaydet(p: State<'_, Paths>, kapali: bool) -> Result<Vec<String>, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        ayar::set_extensions_off(&kokpit, kapali)?;
        Ok(uzantilari_esitle(&mcp, &kokpit))
    }).await
}

/// Kokpit açılınca ve pencereye her dönüşte: son bakıştan beri kurulan plugin ve skill'ler Ayarlar'daki seçime uyar.
/// Claude'a sorulduğu için arkada; kurulan bir şey yoksa sorulmaz.
fn yeni_uzantilari_kapat(p: &Paths) {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    if !mcp.as_os_str().is_empty() {
        std::thread::spawn(move || {
            if uzanti::changed(&uzanti::claude_home()) {
                uzantilari_esitle(&mcp, &kokpit);
            }
        });
    }
}

fn uzantilari_esitle(mcp: &Path, kokpit: &Path) -> Vec<String> {
    uzanti::sync(mcp, kokpit, &uzanti::claude_home(), uzanti::ask_claude)
}

#[tauri::command]
async fn sistem_ekle(p: State<'_, Paths>, bilgi: sistem::NewSystem) -> Result<sistem::Added, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        let mut a = sistem::add(&mcp, &kokpit, &bilgi, kasa::write)?;
        if a.yeni && bilgi.rol == "Dev" && bilgi.tur != musteri::RFC {
            // Yeni müşteri ajan kitiyle kurulur; bunun için SAP'ye sap-adt ile bağlanması gerekir.
            match yeni_kurulum(&mcp, &kokpit, &a) {
                Ok(n) => a.notlar.extend(n),
                Err(e) => a.notlar.extend(["Müşteri şimdilik vsp ile bağlanıyor; ajan kiti kurulmadı. Nedeni aşağıdadır; giderilirse müşteri sayfasındaki \"sap-adt'ye geç\" ile tamamlanır.".into(), e]),
            }
        }
        adt::pin_if_missing(&mcp, &kokpit, &a.id, &a.sistem);
        // Sistem eklendi; kurallar yazılamadıysa bu, eklemeyi geri almaz ama söylenir.
        if let Err(e) = kural::sync(&mcp, &kokpit, &a.id) {
            a.notlar.push(format!("Kurallar yazılamadı: {e}"));
        }
        if a.yeni {
            a.notlar.extend(uzantilari_esitle(&mcp, &kokpit));
        }
        Ok(a)
    }).await
}

#[tauri::command]
fn yedekler(p: State<'_, Paths>, id: String) -> Result<Vec<yedek::Backup>, String> {
    musteri::find(&p.mcp, &id)?;
    Ok(yedek::list(&p.kokpit, &id))
}

#[tauri::command]
fn yedek_fark(p: State<'_, Paths>, id: String, yedek: String) -> Result<yedek::Diff, String> {
    yedek::diff(&p.mcp, &p.kokpit, &id, &yedek)
}

#[tauri::command]
fn yedek_geri_yukle(p: State<'_, Paths>, id: String, yedek: String) -> Result<String, String> {
    yedek::restore(&p.mcp, &p.kokpit, &id, &yedek)
}

#[tauri::command]
fn paketleri_kaydet(p: State<'_, Paths>, id: String, sistem: String, paketler: Vec<String>) -> Result<Vec<String>, String> {
    let notlar = musteri::set_packages(&p.mcp, &p.kokpit, &id, &sistem, &paketler)?;
    let _ = kural::sync(&p.mcp, &p.kokpit, &id); // CLAUDE.md'deki paket satırı; yazılamazsa müşteri açılırken denenir
    Ok(notlar)
}

#[tauri::command]
fn salt_okunur(p: State<'_, Paths>, id: String, sistem: String, deger: bool, saat: Option<u32>) -> Result<(), String> {
    musteri::set_read_only(&p.mcp, &p.kokpit, &id, &sistem, deger, saat)
}

#[tauri::command]
fn ayarlar(p: State<'_, Paths>) -> ayar::Settings {
    ayar::read(&p.kokpit)
}

#[tauri::command]
fn gelistirici_kaydet(p: State<'_, Paths>, ad: String) -> Result<String, String> {
    let r = ayar::set_developer(&p.kokpit, &ad)?;
    kural::sync_all(&p.mcp, &p.kokpit);
    Ok(r)
}

/// Boş `kalip` varsayılana döner.
#[tauri::command]
fn request_kalibi_kaydet(p: State<'_, Paths>, kalip: String) -> Result<String, String> {
    let r = ayar::set_request_pattern(&p.kokpit, &kalip)?;
    kural::sync_all(&p.mcp, &p.kokpit);
    Ok(r)
}

/// `musteri` boşsa bütün müşteriler için.
#[tauri::command]
fn kural_degistir(p: State<'_, Paths>, musteri: Option<String>, kural: String, acik: bool) -> Result<(), String> {
    if let Some(id) = &musteri {
        musteri::find(&p.mcp, id)?;
    }
    ayar::set_rule(&p.kokpit, musteri.as_deref(), &kural, acik)?;
    kural::sync_all(&p.mcp, &p.kokpit);
    Ok(())
}

#[tauri::command]
fn kurallari_sifirla(p: State<'_, Paths>, musteri: Option<String>) -> Result<(), String> {
    ayar::reset_rules(&p.kokpit, musteri.as_deref())?;
    kural::sync_all(&p.mcp, &p.kokpit);
    Ok(())
}

/// Müşterinin ortak kurallardan farkı; sıfırlamadan önce gösterilir.
#[tauri::command]
fn ozel_kurallar(p: State<'_, Paths>, id: String) -> Result<kural::Own, String> {
    kural::own(&p.mcp, &p.kokpit, &id)
}

/// Talimatlar sekmesindeki "Kuralları sıfırla" düğmesi.
#[tauri::command]
async fn musteri_kurallarini_sifirla(p: State<'_, Paths>, id: String) -> Result<(), String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || kural::reset(&mcp, &kokpit, &id)).await
}

#[tauri::command]
fn sertifika_kaydet(p: State<'_, Paths>, id: String, sistem: String, dosya: String) -> Result<(), String> {
    adt::set_ca(&p.mcp, &p.kokpit, &id, &sistem, &dosya)
}

/// Sunucunun sertifikasını alıp saklar.
#[tauri::command]
async fn sertifika_al(p: State<'_, Paths>, id: String, sistem: String, onay: bool) -> Result<String, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        canli_onayi(&mcp, &id, &sistem, onay)?;
        adt::check_node()?;
        adt::pin(&mcp, &kokpit, &id, &sistem)
    }).await
}

/// Yeni müşterinin sistemini okur ve müşteriyi sap-adt'ye geçirir. Olmazsa müşteri vsp ile çalışır durumda kalır.
fn yeni_kurulum(mcp: &Path, kokpit: &Path, a: &sistem::Added) -> Result<Vec<String>, String> {
    let c = musteri::find(mcp, &a.id)?;
    let s = musteri::find_system(&c, &a.sistem)?;
    if s.live {
        return Err("Canlı sistem sap-adt sunucusuna eklenmez.".into());
    }
    if !s.cred_saved {
        return Err("Şifre girilmediği için sistemin sürümü okunamadı.".into());
    }
    adt::check_node()?;
    // Eski sürümler (ECC) sap-adt ile çalışmaz; sürüm okunmadan geçilmez.
    bilgi::read(mcp, kokpit, &a.id, &s)?;
    let notlar = adt::migrate(mcp, kokpit, &a.id, &adt::Migration { sid: String::new() })?;
    // Az önce Kokpit yazdı; ajan kitinin şablonundan yeniden kurulur. Kullanıcının kendi dosyası silinmez.
    if !a.kendi_kurali {
        let _ = std::fs::remove_file(mcp.join(&a.id).join("CLAUDE.md"));
    }
    Ok(notlar)
}

/// Uygulama tablosunu, notlarını ve ayrıntılarını yeniler (app-sync skill'i çağırır): `Kokpit.exe --uygulamalar <müşteri>`.
fn uygulamalari_yenile(mcp: &Path, kokpit: &Path, id: &str) -> Result<(), String> {
    kural::sync(mcp, kokpit, id)?;
    uygulama::write_table(&mcp.join(&musteri::find(mcp, id)?.id))
}

/// Müşteriyi vsp'den sap-adt sunucusuna geçirir.
#[tauri::command]
async fn adt_gecir(p: State<'_, Paths>, id: String, bilgi: adt::Migration) -> Result<Vec<String>, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || {
        adt::check_node()?;
        let c = musteri::find(&mcp, &id)?;
        // SID ve sürüm bilinmiyorsa SAP'den okunur; reddedilmiş şifre yeniden denenmez.
        let main = adt::main_system(&mcp.join(&id), &c).filter(|s| s.bilgi.is_none() && s.cred_saved && !s.giris_red && bilgi.sid.trim().is_empty());
        if let Some(s) = main {
            bilgi::read(&mcp, &kokpit, &id, &s).map_err(|e| format!("{} sisteminin bilgileri okunamadı: {e}", s.name))?;
        }
        let mut notlar = adt::migrate(&mcp, &kokpit, &id, &bilgi)?;
        if let Err(e) = kural::sync(&mcp, &kokpit, &id) {
            notlar.push(format!("Kurallar güncellenemedi: {e}"));
        }
        Ok(notlar)
    })
    .await
}

#[tauri::command]
fn uygulamalar(p: State<'_, Paths>, id: String) -> Result<Vec<uygulama::App>, String> {
    musteri::find(&p.mcp, &id)?;
    Ok(uygulama::list(&p.mcp.join(&id)))
}

/// SAP'deki Z/Y uygulamaları.
#[tauri::command]
async fn bsp_listesi(p: State<'_, Paths>, id: String, sistem: String, onay: bool) -> Result<uygulama::BspList, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        let s = canli_onayi(&mcp, &id, &sistem, onay)?;
        uygulama::remote(&uygulama::connect(&s)?, &std::env::temp_dir())
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // arayüzden gelen alanlar
async fn uygulama_indir(p: State<'_, Paths>, id: String, sistem: String, onay: bool, bsp: String, klasor: String, aciklama: String, paket: String) -> Result<usize, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        let s = canli_onayi(&mcp, &id, &sistem, onay)?;
        let d = uygulama::Download { bsp: &bsp, klasor: &klasor, aciklama: &aciklama, paket: &paket };
        uygulama::download(&mcp.join(&id), &uygulama::connect(&s)?, &d)
    })
    .await
}

/// Verilen klasördeki kopyalanabilir uygulamalar.
#[tauri::command]
async fn uygulama_ara(yol: String) -> Result<Vec<uygulama::Candidate>, String> {
    arka_planda(move || uygulama::candidates(&yol)).await
}

#[tauri::command]
async fn uygulama_kopyala(p: State<'_, Paths>, id: String, yol: String, klasor: String) -> Result<String, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        musteri::find(&mcp, &id)?;
        uygulama::copy(&mcp.join(&id), &yol, &klasor)
    })
    .await
}

/// Pencerenin teması; arayüz ve Mica arka planı onu izler.
fn apply_theme(w: &tauri::WebviewWindow, theme: &str) -> Result<(), String> {
    let t = match theme {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    w.set_theme(t).map_err(|e| e.to_string())
}

/// Arayüzün dili; İngilizceyse sözlükle birlikte.
#[tauri::command]
fn dil(p: State<'_, Paths>) -> serde_json::Value {
    dil::set(ayar::language(&p.kokpit));
    dil::json()
}

#[tauri::command]
fn dil_kaydet(app: tauri::AppHandle, p: State<'_, Paths>, dil: String) -> Result<(), String> {
    ayar::set_language(&p.kokpit, &dil)?;
    if let Some(t) = app.tray_by_id(TRAY) {
        let _ = tray_menu(&app, &p.kokpit).and_then(|m| t.set_menu(Some(m)));
    }
    Ok(())
}

/// Başlık çubuğunun rengi (Windows 11). Eski Windows'ta çağrı etkisizdir.
#[tauri::command]
fn baslik_rengi(w: tauri::WebviewWindow, r: u8, g: u8, b: u8) -> Result<(), String> {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
    let hwnd = w.hwnd().map_err(|e| e.to_string())?;
    let color = u32::from_le_bytes([r, g, b, 0]);
    // SAFETY: pencere açıktır; değer 4 baytlık COLORREF'tir ve çağrı boyunca yaşar.
    unsafe { DwmSetWindowAttribute(hwnd.0 as _, DWMWA_CAPTION_COLOR as u32, (&color as *const u32).cast(), 4) };
    Ok(())
}

#[tauri::command]
fn tema_kaydet(p: State<'_, Paths>, w: tauri::WebviewWindow, tema: String) -> Result<(), String> {
    ayar::set_theme(&p.kokpit, &tema)?;
    apply_theme(&w, &tema)
}

const TRAY: &str = "tepsi";

fn show_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn tray_menu(app: &tauri::AppHandle, kokpit: &Path) -> tauri::Result<Menu<tauri::Wry>> {
    let en = ayar::language(kokpit) == "en";
    let open = MenuItem::with_id(app, "ac", if en { "Open SAP Kokpit" } else { "SAP Kokpit'i aç" }, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "cik", if en { "Quit" } else { "Çıkış" }, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &quit])
}

/// Simge her zaman kurulur, yalnızca ayar açıkken görünür.
fn build_tray(app: &tauri::AppHandle, kokpit: &Path) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("SAP Kokpit")
        .menu(&tray_menu(app, kokpit)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "ac" => show_window(app),
            "cik" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_window(t.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?.set_visible(ayar::read(kokpit).tepsi)
}

#[tauri::command]
fn tepsi_kaydet(app: tauri::AppHandle, p: State<'_, Paths>, acik: bool) -> Result<(), String> {
    ayar::set_tray(&p.kokpit, acik)?;
    app.tray_by_id(TRAY).map_or(Ok(()), |t| t.set_visible(acik)).map_err(|e| e.to_string())
}

#[tauri::command]
fn kullanim_goster(p: State<'_, Paths>, anahtar: String, goster: bool) -> Result<(), String> {
    ayar::set_usage_visible(&p.kokpit, &anahtar, goster)
}

fn main() {
    guncelle::wait_for_previous(&std::env::args().collect::<Vec<_>>());
    let args: Vec<String> = std::env::args().collect();
    // Kurulum sihirbazı çağırır: seçilen klasörü ve geliştirici adını kaydeder.
    if let Some(i) = args.iter().position(|a| a == "--kur") {
        let dev = args.get(i + 2).filter(|a| !a.starts_with("--")).map(String::as_str);
        let r = kurulum::prepare(args.get(i + 1).map_or("", String::as_str), dev);
        if let Some(root) = r.as_ref().ok().filter(|_| args.iter().any(|a| a == "--gerekenler")) {
            let _ = ayar::request_tools(&root.join("_kokpit")); // yazılamazsa Ayarlar'dan kurulur
        }
        std::process::exit(r.is_err().into());
    }
    let mcp = find_mcp_dir().unwrap_or_default();
    let kokpit = mcp.join("_kokpit");
    if let Some(i) = args.iter().position(|a| a == "--uygulamalar") {
        let r = args.get(i + 1).ok_or("Müşteri adı yok.".to_string()).and_then(|id| uygulamalari_yenile(&mcp, &kokpit, id));
        if let Err(e) = &r {
            eprintln!("{e}");
        }
        std::process::exit(r.is_err().into());
    }
    if guncelle::restart_unblocked() {
        return;
    }
    let tema = ayar::read(&kokpit).tema;
    if !mcp.as_os_str().is_empty() {
        kurulum::adopt(&mcp, &kokpit);
        guncelle::upgrade_rules(&mcp);
        kural::sync_all(&mcp, &kokpit);
    }
    tauri::Builder::default()
        // İkinci kez açılırsa yeni pencere yerine mevcut pencere öne gelsin.
        // Müşteri adıyla açılmışsa (ör. masaüstü kısayolu) o sayfaya geç.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_window(app);
            if let (Some(w), Some(id)) = (app.get_webview_window("main"), arg_customer(&args)) {
                let _ = w.emit("goster", id);
            }
        }))
        .setup(move |app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = apply_theme(&w, &tema);
            }
            build_tray(app.handle(), &app.state::<Paths>().kokpit)?;
            yeni_uzantilari_kapat(&app.state::<Paths>());
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::Focused(true) = e {
                yeni_uzantilari_kapat(&w.state::<Paths>());
            }
            // Ayar açıkken kapatmak pencereyi tepsiye indirir; çıkış tepsi menüsündendir.
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.label() == "main" && ayar::read(&w.state::<Paths>().kokpit).tepsi && w.app_handle().tray_by_id(TRAY).is_some() {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .manage(Paths { mcp, kokpit })
        .invoke_handler(tauri::generate_handler![
            ortam,
            guncelleme_bak,
            guncelle_kur,
            klasor_sec,
            klasor_tara,
            klasor_incele,
            klasor_ekle,
            klasor_durumu,
            klasor_degistir,
            klasor_onar,
            eski_program_sil,
            sinir_kaydet,
            eski_klasor,
            kullanim_oku,
            kullanim_tazele,
            degisiklik_sil,
            degisiklik_kodu,
            kural_durumu,
            rapor_kaydet,
            ayar_yedekle,
            ayar_yedek_ozeti,
            ayar_yedek_yukle,
            kullanim_sayfasi,
            kullanim_raporu,
            bildir,
            yazma_suresi,
            musteriler,
            musteri_onar,
            musteri_kur,
            durum,
            calistir,
            son_calisma,
            mcp_klasoru_ac,
            kurallar,
            kokpit_kurallari,
            sifre_kaydet,
            sifre_sil,
            sap_listesi,
            gereksinimler,
            gereksinim_kur,
            gereksinim_istegi,
            gereksinim_sayfasi,
            adres_bul,
            adres_yenile,
            sistem_ekle,
            client_degistir,
            sistem_duzenle,
            baglanti_dene,
            sistem_bilgisi_oku,
            sap_gui_ac,
            belgeler,
            belge_ara,
            arsiv_ara,
            arsiv_ana_program,
            arsiv_kaydet,
            belge_oku,
            belge_goster,
            not_kaydet,
            cloud_duzenle,
            cloud_yeniden_baslat,
            cloud_denetle,
            kural_kaydet,
            musteri_aktar,
            aktarim_ozeti,
            musteri_al,
            vsp_durumu,
            vsp_guncelle,
            sistem_sil,
            musteri_duzenle,
            musteri_sil,
            renk_degistir,
            vsc_renk_kaydet,
            musteri_tema_kaydet,
            tepsi_kaydet,
            uzantilar,
            uzanti_kaydet,
            uzantilari_kapat,
            uzanti_varsayilan_kaydet,
            uzanti_genel,
            uzanti_genel_kaydet,
            uzanti_genel_kapat,
            yedekler,
            yedek_fark,
            yedek_geri_yukle,
            paketleri_kaydet,
            salt_okunur,
            ayarlar,
            gelistirici_kaydet,
            request_kalibi_kaydet,
            dil,
            dil_kaydet,
            baslik_rengi,
            tema_kaydet,
            kullanim_goster,
            kural_degistir,
            kurallari_sifirla,
            ozel_kurallar,
            musteri_kurallarini_sifirla,
            sertifika_kaydet,
            sertifika_al,
            adt_gecir,
            uygulamalar,
            bsp_listesi,
            uygulama_indir,
            uygulama_ara,
            uygulama_kopyala
        ])
        .run(tauri::generate_context!())
        .expect("SAP Kokpit başlatılamadı");
}
