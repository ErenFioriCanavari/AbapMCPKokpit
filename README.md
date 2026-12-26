# SAP Kokpit

SAP sistemlerini Claude Code'a (ADT / MCP) bağlayan müşteri klasörlerini tek pencereden yöneten Windows uygulaması: sistem ekleme, client, izin verilen paketler, salt okunur ayarı, pencere rengi, yedekler ve Windows kasasındaki şifreler.

## Kurulum
1. [Son sürümden](https://github.com/ErenFioriCanavari/AbapMCPKokpit/releases/latest) yalnızca **`Kokpit.exe`** dosyasını indirip açın.
   Windows "bilgisayarınızı korudu" uyarısı gösterirse: **Ek bilgi → Yine de çalıştır**. Uygulamanın Microsoft onaylı sertifikası olmadığı için çıkar.
2. Klasörü onaylayıp **Kur** deyin. Gerekli dosyalar iner, masaüstüne **SAP Kokpit** kısayolu konur ve Kokpit yeniden açılır.
3. **+** (Sistem ekle) ile SAP sisteminizi seçin, kendi kullanıcınızı ve şifrenizi girin. Liste SAP GUI'deki klasörlere göre gruplanır; klasör adı müşteri adı olur, aynı klasördeki sistemler aynı müşteride toplanır. Aynı sistemde client'lar farklı amaçlıysa (ör. 100 geliştirme, 200 test) hepsini aynı formda türüyle ekleyin; her biri ayrı bağlantı olur.

Gerekenler: Windows 10/11, [VS Code](https://code.visualstudio.com/) ve [Claude Code](https://claude.com/claude-code). Müşteri sistemlerine erişim için VPN gerekebilir.

## Çalışma (açılış)
**Kaldığın yer**, en son çalıştığınız müşteriyi sistemleri, uygulamaları ve **Claude ile devam et** butonuyla gösterir; diğer müşteriler son çalışma sırasıyla altındadır. Eksikler (girilmemiş şifre, ayar hatası, ulaşılamayan sistem) en alttaki satırda özetlenir; **Göster** ile düzelten butonlar açılır.

`Ctrl+F` ile müşteri, sistem veya uygulama aranır. Oklarla seçilir; `Enter` sayfasını açar, `Ctrl+Enter` Claude'u orada başlatır. Yeni sistem, müşteri listesinin yanındaki **+** ile veya `Ctrl+N` ile eklenir.

Kırmızı etiket yalnızca canlı sistemdedir. Etiketteki nokta: sarı şifre eksik, içi boş gri ulaşılamıyor (VPN kapalı olabilir). Son çalışma zamanı `_kokpit\son.json` dosyasında ve Claude'un bu bilgisayardaki kayıtlarında durur; hiçbir yere gönderilmez.

## Canlı sistemler
Adında canlı, prod, prd veya live geçen sisteme onaysız bağlanılmaz. Claude bağlanmak istediğinde ekrana bir Windows penceresi gelir; **Evet** denmezse veya 25 saniye yanıt verilmezse bağlantı açılmaz. Onay yalnızca o oturum içindir, saklanmaz. Kokpit de canlı sistemi kendiliğinden kontrol etmez; listeleme, indirme ve adres arama ayrıca onay ister.

## Fiori uygulamaları
Müşteri sayfasındaki **Uygulamalar** sekmesi o müşterinin klasöründeki Fiori uygulamalarını gösterir.

- **Sistemden indir:** SAP'deki Z ve Y ile başlayan BSP uygulamalarını listeler. Seçilenler `<müşteri>\<uygulama>\webapp` altına iner; `package.json`, `ui5*.yaml` ve `.gitignore` eklenir. SAP'den yalnızca okunur. `test` ve `localService` klasörleri deploy sırasında dışarıda bırakıldıysa sistemden de gelmez.
- **Klasörden ekle:** Bilgisayardaki uygulamayı müşteri klasörüne kopyalar. `node_modules`, `dist` ve şifre içerebilen `.env` kopyalanmaz.

Satırdaki **VS Code** ve **Claude** butonları müşteri klasörünü açar ve seçilen uygulamayı gösterir; SAP bağlantısı ve kurallar müşteri klasöründedir.

Var olan klasörün üzerine yazılmaz. Uygulama eklenince `AGENTS.md` (yoksa `CLAUDE.md`) içindeki uygulama tablosu yenilenir.

## Ayarlar > Kullanım
Claude ve Codex için kalan hakkı (oturum, haftalık) ve hangi müşteri klasöründe ne kadar kullanıldığını gösterir. Bilgiler bu programların bilgisayarınıza yazdığı kayıtlardan okunur; sohbet metinleri okunmaz.

Kalan hak kutusundaki **Ana sayfaya ekle** işaretliyse o bilgi Çalışma sayfasının üstünde küçük kart olarak görünür.

## Ayarlar > Genel ve Kurallar
Claude'un SAP'de neyi yapıp yapamayacağı **Kurallar** sekmesinde açıklamasıyla listelenir; her kural tüm müşteriler veya tek bir müşteri için açılıp kapatılır. Request açıklamalarında aranan geliştirici adı ve Kokpit'in açık / koyu teması **Genel** sekmesindedir. Seçimler `_kokpit\ayarlar.json` dosyasında durur.

Kurallar yalnızca **sap-adt** sunucusuyla bağlanan müşterilerde uygulanır. Bir müşteri, sayfasındaki **sap-adt'ye geç** butonuyla vsp'den geçirilir. Geçiş için [Node.js](https://nodejs.org/) 22.19 veya üstü gerekir. Geri dönmek için Yedekler sayfasından eski `.mcp.json` geri yüklenir.

## Güncelleme
Yeni sürüm çıkınca Kokpit'te **Güncelle** butonu görünür. Yalnızca yayıncının imzası doğrulanan sürüm kurulur. Müşteri klasörlerine, ayarlara ve şifrelere dokunulmaz.

## Gizlilik
Müşteri bilgileri, ayarlar ve şifreler yalnızca sizin bilgisayarınızda durur. Şifreler Windows kasasında saklanır, dosyaya yazılmaz.

## Geliştirme
Rust (rustup) ve Microsoft C++ Build Tools gerekir. Komutlar deponun ana klasöründe çalıştırılır.

| Klasör | İçerik |
|---|---|
| `crates/kokpit` | Ana uygulama (Tauri): komutlar, simgeler, müşteri klasörü şablonları |
| `crates/vsp-baslat` | vsp.exe'yi veya sap-adt sunucusunu Windows kasasındaki şifreyle başlatan küçük program |
| `crates/kasa` | Windows kasasına erişim; diğer ikisi kullanır |
| `ui` | Arayüz (HTML, CSS, JavaScript) |
| `betikler` | Derleme, yayın ve simge üretme betikleri |

Derleme `bin` klasörünü oluşturur; `bin`, `tools` ve `yedek` git'e girmez.

- Derleme: `powershell -ExecutionPolicy Bypass -File betikler\derle.ps1`
- Yeni sürüm: `powershell -ExecutionPolicy Bypass -File betikler\yayinla.ps1 -Surum 1.2.0 -Not "Neler değişti"`
  Derler, test eder, imzalar ve GitHub'a yüklenecek 5 dosyayı hazırlar. sap-adt sunucu paketini yandaki `sap-adt-mcp-tp` deposundan alır. İmza anahtarı yalnızca yayıncının bilgisayarındadır.

SAP bağlantısını [vsp](https://github.com/oisee/vibing-steampunk) (MIT) sağlar; kurulum sırasında kendi sayfasından indirilir.
