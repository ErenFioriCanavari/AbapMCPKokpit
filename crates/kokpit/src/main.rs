// SAP Kokpit: MCP klasöründeki müşteri/SAP sistemlerini tek pencereden yönetir.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod baglanti;
mod bildirim;
mod cloud;
mod dosya;
mod duzenle;
mod gecmis;
mod guncelle;
mod islem;
mod kullanim;
mod musteri;
mod paylas;
mod sapgui;
mod sistem;
mod yedek;

use serde::Serialize;
use std::path::{Path, PathBuf};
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
    /// MCP klasörü bulundu mu? false ise arayüz ilk kurulumu gösterir.
    kurulu: bool,
    kurulum_yeri: String,
    /// Komut satırında verilen müşteri (ör. `Kokpit.exe Ornek`): açılışta o sayfa gösterilir.
    baslangic: Option<String>,
    /// Önerilen pencere renkleri.
    renk_musteri: Vec<&'static str>,
    renk_sirket: Vec<&'static str>,
}

#[derive(Serialize)]
struct Kullanim {
    araclar: Vec<kullanim::Tool>,
    aylar: Vec<gecmis::Month>,
    /// Geçmiş kaydedilemediyse nedeni.
    uyari: Option<String>,
}

fn arg_customer(args: &[String]) -> Option<String> {
    args.iter().skip(1).find(|a| !a.starts_with('-')).cloned()
}

/// MCP ana klasörü: GENEL_KURALLAR.md içeren ilk üst klasör (exe'nin yanından aranır; geliştirme derlemesinde kaynak koddan da).
fn find_mcp_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SAP_KOKPIT_MCP") {
        return Some(PathBuf::from(p));
    }
    let from = |start: &Path| start.ancestors().find(|d| d.join("GENEL_KURALLAR.md").is_file()).map(Path::to_path_buf);
    std::env::current_exe()
        .ok()
        .and_then(|e| from(&e))
        .or_else(|| {
            #[cfg(debug_assertions)]
            return from(Path::new(env!("CARGO_MANIFEST_DIR")));
            #[cfg(not(debug_assertions))]
            None
        })
}

#[tauri::command]
fn ortam(p: State<'_, Paths>) -> Ortam {
    Ortam {
        mcp_dir: p.mcp.to_string_lossy().to_string(),
        version: VERSION.into(),
        kurulu: !p.mcp.as_os_str().is_empty(),
        kurulum_yeri: guncelle::default_dir(),
        baslangic: arg_customer(&std::env::args().collect::<Vec<_>>()),
        renk_musteri: sistem::CUSTOMER_COLORS.to_vec(),
        renk_sirket: sistem::OWN_COLORS.to_vec(),
    }
}

#[tauri::command]
fn musteriler(p: State<'_, Paths>) -> Vec<musteri::Customer> {
    musteri::expire_writes(&p.mcp, &p.kokpit);
    musteri::scan(&p.mcp)
}

#[tauri::command]
async fn durum(p: State<'_, Paths>, id: String) -> Result<islem::Status, String> {
    let mcp = p.mcp.clone();
    tauri::async_runtime::spawn_blocking(move || musteri::find(&mcp, &id).map(|c| islem::status(&c)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn calistir(p: State<'_, Paths>, id: String, islem: String) -> Result<String, String> {
    let c = musteri::find(&p.mcp, &id)?;
    islem::run(&p.mcp, &c, &islem)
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

#[tauri::command]
fn sifre_kaydet(p: State<'_, Paths>, id: String, sistem: String, kullanici: String, sifre: String) -> Result<(), String> {
    let c = musteri::find(&p.mcp, &id)?;
    let s = musteri::find_system(&c, &sistem)?;
    let kullanici = kullanici.trim();
    if kullanici.is_empty() || sifre.is_empty() {
        return Err("Kullanıcı ve şifre boş olamaz.".into());
    }
    musteri::check_user(&s, kullanici)?;
    let target = s.cred_target.ok_or("Bu sistem Windows kasasını kullanmıyor.")?;
    kasa::write(&target, kullanici, &sifre)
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

/// Uzun sürebilen işi arayüzü dondurmadan çalıştırır.
async fn arka_planda<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// GitHub'da daha yeni bir sürüm varsa bilgisi.
#[tauri::command]
async fn guncelleme_bak() -> Result<Option<guncelle::Update>, String> {
    arka_planda(|| guncelle::check(VERSION)).await
}

/// Son sürümü kurar ve Kokpit'i yeniden açar.
#[tauri::command]
async fn guncelle_kur(app: tauri::AppHandle, p: State<'_, Paths>) -> Result<(), String> {
    let bin = p.kokpit.join("bin");
    // Başka yerden çalışan bir kopya (ör. deneme derlemesi) kurulu olanın yerine geçmez.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if exe.parent().and_then(|d| d.canonicalize().ok()) != bin.canonicalize().ok() {
        return Err("Kokpit kurulu olduğu klasörden çalışmıyor; masaüstündeki kısayoldan açıp yeniden deneyin.".into());
    }
    arka_planda(move || {
        guncelle::apply(&bin, VERSION)?;
        guncelle::start_after_exit(&bin.join("Kokpit.exe"))
    })
    .await?;
    app.exit(0);
    Ok(())
}

/// İlk kurulum: klasörü hazırlar, kısayolu koyar ve kurulan Kokpit'i açar.
#[tauri::command]
async fn kur(app: tauri::AppHandle, klasor: String) -> Result<(), String> {
    arka_planda(move || {
        let exe = guncelle::setup(Path::new(klasor.trim()), VERSION)?;
        // Kısayol olmasa da kurulum geçerlidir.
        let _ = guncelle::desktop_shortcut(&exe);
        guncelle::start_after_exit(&exe)
    })
    .await?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn kullanim_oku(p: State<'_, Paths>) -> Result<Kullanim, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || {
        let dir = gecmis::data_dir();
        let araclar = kullanim::read(&mcp, &gecmis::load(&dir).map(|s| s.adlar).unwrap_or_default());
        // Geçmiş yazılamazsa güncel kullanım yine gösterilir.
        let (aylar, uyari) = match gecmis::update(&dir, &araclar) {
            Ok(a) => (a, None),
            Err(e) => (vec![], Some(e)),
        };
        Ok(Kullanim { araclar, aylar, uyari })
    })
    .await
}

/// Aylık kullanım raporunu İndirilenler klasörüne yazar ve Gezgin'de gösterir.
#[tauri::command]
fn kullanim_raporu(ay: String) -> Result<String, String> {
    let path = gecmis::report(&gecmis::data_dir(), &ay, &indirilenler())?;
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

#[tauri::command]
async fn adres_bul(p: State<'_, Paths>, sunucu: String, instance: String) -> Result<sistem::Address, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || sistem::detect(&mcp, &sunucu, &instance)).await
}

#[tauri::command]
async fn adres_yenile(p: State<'_, Paths>, id: String, sistem: String) -> Result<String, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || sistem::refresh_address(&mcp, &kokpit, &id, &sistem)).await
}

#[tauri::command]
fn client_degistir(p: State<'_, Paths>, id: String, sistem: String, client: String) -> Result<(), String> {
    sistem::set_client(&p.mcp, &p.kokpit, &id, &sistem, &client)
}

#[tauri::command]
fn sistem_duzenle(p: State<'_, Paths>, id: String, sistem: String, bilgi: duzenle::EditSystem) -> Result<duzenle::Done, String> {
    duzenle::update_system(&p.mcp, &p.kokpit, &id, &sistem, &bilgi, kasa::rename)
}

#[tauri::command]
fn sistem_sil(p: State<'_, Paths>, id: String, sistem: String) -> Result<duzenle::Done, String> {
    duzenle::delete_system(&p.mcp, &p.kokpit, &id, &sistem, kasa::delete)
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
            if let Err(e) = gecmis::rename(&gecmis::data_dir(), &id, &done.id) {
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
async fn baglanti_dene(p: State<'_, Paths>, id: String, sistem: String) -> Result<baglanti::Outcome, String> {
    let mcp = p.mcp.clone();
    arka_planda(move || baglanti::test(&musteri::find_system(&musteri::find(&mcp, &id)?, &sistem)?)).await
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
    arka_planda(move || paylas::import(&mcp, &kokpit, &metin, &kullanici)).await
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
async fn sistem_ekle(p: State<'_, Paths>, bilgi: sistem::NewSystem) -> Result<sistem::Added, String> {
    let (mcp, kokpit) = (p.mcp.clone(), p.kokpit.clone());
    arka_planda(move || sistem::add(&mcp, &kokpit, &bilgi, kasa::write)).await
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
    musteri::set_packages(&p.mcp, &p.kokpit, &id, &sistem, &paketler)
}

#[tauri::command]
fn salt_okunur(p: State<'_, Paths>, id: String, sistem: String, deger: bool, saat: Option<u32>) -> Result<(), String> {
    musteri::set_read_only(&p.mcp, &p.kokpit, &id, &sistem, deger, saat)
}

fn main() {
    guncelle::wait_for_previous(&std::env::args().collect::<Vec<_>>());
    let mcp = find_mcp_dir().unwrap_or_default();
    let kokpit = mcp.join("_kokpit");
    tauri::Builder::default()
        // İkinci kez açılırsa yeni pencere yerine mevcut pencere öne gelsin.
        // Müşteri adıyla açılmışsa (ör. masaüstü kısayolu) o sayfaya geç.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
                if let Some(id) = arg_customer(&args) {
                    let _ = w.emit("goster", id);
                }
            }
        }))
        .manage(Paths { mcp, kokpit })
        .invoke_handler(tauri::generate_handler![
            ortam,
            guncelleme_bak,
            guncelle_kur,
            kur,
            kullanim_oku,
            kullanim_tazele,
            kullanim_sayfasi,
            kullanim_raporu,
            bildir,
            yazma_suresi,
            musteriler,
            durum,
            calistir,
            mcp_klasoru_ac,
            kurallar,
            sifre_kaydet,
            sifre_sil,
            sap_listesi,
            adres_bul,
            adres_yenile,
            sistem_ekle,
            client_degistir,
            sistem_duzenle,
            baglanti_dene,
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
            yedekler,
            yedek_fark,
            yedek_geri_yukle,
            paketleri_kaydet,
            salt_okunur
        ])
        .run(tauri::generate_context!())
        .expect("SAP Kokpit başlatılamadı");
}
