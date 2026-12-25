# SAP Kokpit

SAP sistemlerini Claude Code'a (ADT / MCP) bağlayan müşteri klasörlerini tek pencereden yöneten Windows uygulaması: sistem ekleme, client, izin verilen paketler, salt okunur ayarı, pencere rengi, yedekler ve Windows kasasındaki şifreler.

## Kurulum
1. [Son sürümden](https://github.com/ErenFioriCanavari/AbapMCPKokpit/releases/latest) yalnızca **`Kokpit.exe`** dosyasını indirip açın.
   Windows "bilgisayarınızı korudu" uyarısı gösterirse: **Ek bilgi → Yine de çalıştır**. Uygulamanın Microsoft onaylı sertifikası olmadığı için çıkar.
2. Klasörü onaylayıp **Kur** deyin. Gerekli dosyalar iner, masaüstüne **SAP Kokpit** kısayolu konur ve Kokpit yeniden açılır.
3. **Sistem ekle** ile SAP sisteminizi seçin, kendi kullanıcınızı ve şifrenizi girin.

Gerekenler: Windows 10/11, [VS Code](https://code.visualstudio.com/) ve [Claude Code](https://claude.com/claude-code). Müşteri sistemlerine erişim için VPN gerekebilir.

## Kullanım sayfası
Claude ve Codex için kalan hakkı (oturum, haftalık) ve hangi müşteri klasöründe ne kadar kullanıldığını gösterir. Bilgiler bu programların bilgisayarınıza yazdığı kayıtlardan okunur; sohbet metinleri okunmaz.

## Güncelleme
Yeni sürüm çıkınca Kokpit'te **Güncelle** butonu görünür. Yalnızca yayıncının imzası doğrulanan sürüm kurulur. Müşteri klasörlerine, ayarlara ve şifrelere dokunulmaz.

## Gizlilik
Müşteri bilgileri, ayarlar ve şifreler yalnızca sizin bilgisayarınızda durur. Şifreler Windows kasasında saklanır, dosyaya yazılmaz.

## Geliştirme
Rust (rustup) ve Microsoft C++ Build Tools gerekir. Komutlar `kaynak` klasöründe çalıştırılır.

- Derleme: `powershell -ExecutionPolicy Bypass -File derle.ps1`
- Yeni sürüm: `powershell -ExecutionPolicy Bypass -File yayinla.ps1 -Surum 1.2.0 -Not "Neler değişti"`
  Derler, test eder, imzalar ve GitHub'a yüklenecek 4 dosyayı hazırlar. İmza anahtarı yalnızca yayıncının bilgisayarındadır.

SAP bağlantısını [vsp](https://github.com/oisee/vibing-steampunk) (MIT) sağlar; kurulum sırasında kendi sayfasından indirilir.
