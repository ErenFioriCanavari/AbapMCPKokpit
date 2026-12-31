# SAP Kokpit

**Bütün SAP müşterileriniz tek pencerede; Claude Code her birine doğru sistemle, doğru kurallarla bağlanır.**

SAP Kokpit, SAP sistemlerini Claude Code'a (ADT / MCP) bağlayan müşteri klasörlerini yöneten bir Windows uygulamasıdır. Sistemi bir kez eklersiniz; adres, client, paketler, kurallar ve şifre bundan sonra hazırdır.

![Çalışma sayfası: kalan kullanım, son çalışılan müşteri, günün zaman çizgisi ve son sohbetler](docs/goruntuler/calisma.png)

## Neler yapar?

- **Tek tıkla işe başlama:** Kaldığınız müşteriyi Claude veya VS Code ile açar.
- **Canlı sistem koruması:** Adında canlı geçen hiçbir sisteme onayınız olmadan bağlanılmaz.
- **Kurallar:** Claude'un SAP'de neyi yapıp yapamayacağını 44 kuralla siz belirlersiniz.
- **Belge arşivi:** Üzerinde çalışılan nesneleri koduyla birlikte SE80'deki paket düzeniyle saklar.
- **SAP GUI'ye giriş:** Kasadaki şifreyle sistemi SAP GUI'de açar.
- **Fiori uygulamaları:** Z ve Y uygulamalarını SAP'den müşteri klasörüne indirir.
- **Güvenli şifre:** Şifreler dosyada değil, Windows kasasında durur.
- **Müşterinin rengi:** Arayüz seçili müşterinin rengini alır; hangi müşteride olduğunuz bir bakışta görünür.
- **Türkçe ve İngilizce arayüz,** açık ve koyu tema.

> Görüntülerdeki müşteriler, adresler ve kodlar örnektir.

**İçindekiler:** [Kurulum](#kurulum) · [Çalışma](#çalışma) · [Müşteri sayfası](#müşteri-sayfası) · [Canlı sistemler](#canlı-sistemler) · [Belgeler](#belgeler) · [Fiori uygulamaları](#fiori-uygulamaları) · [Kurallar](#kurallar) · [Ayarlar](#ayarlar) · [Güncelleme](#güncelleme) · [Gizlilik](#gizlilik) · [Geliştirme](#geliştirme)

## Kurulum
1. [Son sürümden](https://github.com/ErenFioriCanavari/AbapMCPKokpit/releases/latest) **`SAP-Kokpit-Setup.exe`** dosyasını indirip açın.
   Windows "bilgisayarınızı korudu" uyarısı gösterirse: **Ek bilgi → Yine de çalıştır**. Uygulamanın Microsoft onaylı sertifikası olmadığı için çıkar. Ardından gelen izin sorusuna **Evet** deyin.
2. **Proje klasörünü** seçin, SAP'deki **geliştirici adınızı** yazın ve **Kur** deyin. **Eksik olanları da kur** işaretliyse Kokpit ilk açılışta VS Code'u, Node.js'i ve Claude Code'u kurar. Masaüstüne ve Başlat menüsüne **SAP Kokpit** kısayolu konur.
3. **+** (Sistem ekle) ile SAP sisteminizi seçin, kendi kullanıcınızı ve şifrenizi girin. Liste SAP GUI'deki klasörlere göre gruplanır; klasör adı müşteri adı olur, aynı klasördeki sistemler aynı müşteride toplanır. Aynı sistemde client'lar farklı amaçlıysa (ör. 100 geliştirme, 200 test) hepsini aynı formda türüyle ekleyin; her biri ayrı bağlantı olur.
   Sistemde **ADT yoksa** (ör. NetWeaver 7.00 / 7.01) **Bağlantı türü** olarak **ADT'siz (SOAP-RFC, salt okunur)** seçin. SAP'ye kurulum gerekmez; `SICF` içinde `/sap/bc/soap/rfc` servisi açık, kullanıcının `S_RFC` yetkisi tam olmalıdır. Adres `http` ise şifre ağda şifrelenmeden gider: yalnızca VPN içinde kullanın.

| Nerede | Ne durur |
|---|---|
| `C:\Program Files\SAP Kokpit` | Yalnızca programın kendisi; herkeste aynıdır |
| Seçtiğiniz proje klasörü | Size, müşterilerinize ve bu bilgisayara özel her şey: müşteri klasörleri, kurallar; `_kokpit` içinde ayarlar, yedekler ve kullanım geçmişi |
| Windows kasası | SAP şifreleri |

Program Windows'un **Yüklü uygulamalar** listesinden kaldırılır; proje klasörüne ve kasadaki şifrelere dokunulmaz.

**1.7 veya öncesini kullanıyorsanız:** Güncelleyince Kokpit bir kez **Kurulumu tamamla** der ve kendini Program Files'a kurar. Müşteriler ve ayarlar yerinde kalır; bağlantılar yeni yere göre düzeltilir. `_kokpit` içinde kalan eski program dosyalarını **Ayarlar > Genel** sayfasından silebilirsiniz.

Gerekenler: Windows 10/11, [VS Code](https://code.visualstudio.com/), [Claude Code](https://claude.com/claude-code) ve sap-adt için [Node.js](https://nodejs.org/) 22.19 veya üstü. Eksikler **Ayarlar > Genel > Gerekli bileşenler** kartından da kurulur; Public Cloud müşterisi varsa SAP'nin ADT eklentisi de orada görünür. Kurulum için internet ve Windows'un paket yöneticisi (winget) gerekir; Windows izin isteyebilir. Kurulu ve yeterli olan programa dokunulmaz. Claude hesabına girişi siz yaparsınız. Müşteri sistemlerine erişim için VPN gerekebilir.

## Çalışma
Dört sekmesi vardır:

- **Bugün:** **Kaldığın yer**, en son çalıştığınız müşteriyi sistemleri, uygulamaları ve **Claude ile devam et** butonuyla gösterir. Altında günün zaman çizgisi (hangi saatte hangi müşteride çalışıldığı), son sohbetler ve son değişiklikler vardır. Oklarla önceki günlere gidilir; **Gün raporu** o günün müşterilerini, nesnelerini ve taşıma isteklerini kopyalanabilir veya kaydedilebilir bir belgeye döker. Sohbetin yanındaki **Devam et** onu kaldığı yerden açar. Claude bir sohbeti yalnızca başladığı klasörde açabildiği için burada yalnızca müşteri klasöründe başlamış sohbetler görünür.
- **Değişiklikler:** Claude'un bütün müşterilerde yaptığı SAP değişiklikleri, güne veya taşıma isteğine göre. Müşteri, dönem, nesne adı ve hataya göre süzülür. Nesne adına tıklayınca eski ve yeni kod yan yana açılır; kod Claude'un bu bilgisayardaki kaydından o anda okunur, saklanmaz ve Claude eski kayıtlarını sildiyse bulunmaz. Taşıma isteğine göre gruplanınca **Özet**, isteğin nesnelerini ve hatalarını tek belgede toplar. Kayıtlar siz silene kadar saklanır; tek tek, grup olarak veya **Listelenenleri sil** ile silinir. Silmek yalnızca Kokpit'in listesini etkiler, SAP'ye ve Claude sohbetlerine dokunmaz; geri alınamaz.
- **Yapay zekâ:** kalan hakkın harcanma hızı, etkinlik takvimi, günün saatleri, model karşılaştırması (yanıt başına hak ve hata oranı) ve müşterilere göre yanıt, SAP çağrısı, değişiklik ve hata sayıları.
- **Yapılacaklar:** eksikler (girilmemiş şifre, ayar hatası, eski vsp) ve düzelten butonları.

Soldaki listede müşterinin üstüne gelince çıkan butonlar onu Claude veya VS Code ile açar.

`Ctrl+F` ile müşteri, sistem veya uygulama aranır. Oklarla seçilir; `Enter` sayfasını açar, `Ctrl+Enter` müşteriyi Claude ile açar. Yeni sistem, müşteri listesinin yanındaki **+** ile veya `Ctrl+N` ile eklenir.

**Klasör ekle** (artının yanındaki klasör düğmesi) elinizdeki bir klasörü müşteri yapar. Klasör proje klasörünün içindeyse yerinde kalır; dışarıdaysa kopyalanır, aslına dokunulmaz ve içindeki yollar yeni yere göre düzeltilir. SAP bağlantısı varsa kurallar ve ajanlar hemen kurulur; yoksa ilk sistemi ekleyince kurulur. Kendi `CLAUDE.md` dosyanız silinmez.

Kırmızı etiket yalnızca canlı sistemdedir. Etiketteki nokta: sarı şifre eksik, içi boş gri ulaşılamıyor (VPN kapalı olabilir). Son çalışma zamanı `_kokpit\son.json` dosyasında ve Claude'un bu bilgisayardaki kayıtlarında durur; hiçbir yere gönderilmez.

## Müşteri sayfası
Bir müşterinin sistemleri, uygulamaları, belgeleri ve yedekleri tek sayfadadır. Her sistem kartında adres, client, kullanıcı, sürüm bilgisi ve izin verilen paketler görünür; ayrıntılar satıra tıklayınca açılır. Müşterinin rengi başlıktaki yuvarlak renk düğmesinden değişir. Canlı sistemin kartı, müşterinin renginden bağımsız olarak kırmızı çerçeveli ve kilitlidir.

![Müşteri sayfası: geliştirme, test ve canlı bağlantılar](docs/goruntuler/musteri.png)

- **SAP GUI:** Sistemi SAP GUI'de açar ve kasadaki şifreyle giriş yapar. SAP Logon'daki kayıt adresten bulunur; emin olunamazsa bir kez sorulur. Şifre giriş ekranına SAP GUI Scripting ile yazılır (SAP GUI bunun için izin sorar), komut satırına veya dosyaya yazılmaz ve yalnızca bir kez denenir. Sunucuda scripting kapalıysa (`sapgui/user_scripting`) client ve kullanıcısı dolu ekran açılır, şifreyi siz yazarsınız; parametre açıldıktan sonra penceredeki **Yeniden dene** ile şifreyi yine Kokpit yazar. Canlı sistemde önce onay ister. Salt okunur ayarı ve kurallar SAP GUI'de geçerli değildir.
- **Bağlantıyı dene:** Kasadaki şifreyle yalnızca bir kez giriş dener, kendiliğinden yinelemez. Canlı sistemde önce onay ister.
- **Sistem bilgileri:** Bir sisteme ilk bağlanıldığında (şifre girilince, sistem eklenince, bağlantı denenince veya Claude / VS Code açılırken) Kokpit ürünü, ABAP ve SAPUI5 sürümünü, veritabanını, client rolünü ve yüklü dilleri SAP'den okur; yalnızca okuma yapar. Bilgiler sistem kartında görünür ve müşterinin `CLAUDE.md` dosyasında (`CLAUDE.md` içinde `@AGENTS.md` varsa `AGENTS.md` dosyasında) işaretli bir bölüme yazılır; o bölümün dışındaki metne dokunulmaz. **Yeniden oku** ile yenilenir. Canlı sistem yalnızca onayınızla okunur, SAP'nin reddettiği şifre kendiliğinden yeniden denenmez.
- **Süreli yazma izni:** Yazma izni 1, 2, 4 veya 8 saat için açılabilir. Süre dolunca bağlantı kesilir ve yeniden salt okunur açılır. sap-adt ile bağlanan müşteride izin süresizdir; siz kapatana kadar açık kalır.
- **Değişiklikler:** Claude'un bu müşteride yaptığı değişiklik çağrıları (nesne, taşıma isteği, sonuç); Çalışma'daki listenin aynısıdır ve oradaki gibi silinebilir. Kesin durum için SAP sürüm yönetimine bakın.
- **ADT'siz sistem:** Bağlantı SOAP-RFC ile yalnızca okur: program, fonksiyon ve sınıf kaynağı, tablo yapısı ve içeriği. Yazmaya açılamaz; Claude değişikliği "nesne + satır aralığı + yeni kod" olarak verir, SAP'ye siz yapıştırırsınız. **SAP'den al**, **Sistemden indir**, **Paylaş** ve **sap-adt'ye geç** bu sistemlerde yoktur. Bir müşterinin sistemleri ya hep ADT'li ya hep ADT'siz olur.
- **Paylaş:** Ayarları kullanıcı adı ve şifre olmadan bir dosyaya yazar; ekip arkadaşınız **Sistem ekle → Dosyadan al** ile ekler. Bağlantılar salt okunur gelir. sap-adt'ye geçmiş müşteri paylaşılamaz.
- **Public Cloud:** Port, destination ve paketler düzenlenir; sunucu yeniden başlatılır, token kaydı denetlenir.

## Canlı sistemler
Adında canlı, prod, prd veya live geçen sisteme onaysız bağlanılmaz. Claude bağlanmak istediğinde ekrana bir Windows penceresi gelir; **Evet** denmezse veya 25 saniye yanıt verilmezse bağlantı açılmaz. Onay yalnızca o oturum içindir, saklanmaz. Kokpit de canlı sistemi kendiliğinden kontrol etmez; listeleme, indirme, bağlantı denemesi ve adres arama ayrıca onay ister.

## Belgeler
Müşteri klasöründeki doküman arşivi. Ellediğiniz nesnenin kodunu, hangi işte değiştiğini ve önceki hâlini SAP'ye bağlanmadan görürsünüz.

![Belgeler sekmesi: paket, tip ve nesne ağacı ile renkli ABAP kodu](docs/goruntuler/belge.png)

- **Düzen:** Nesneler ağaçta SE80'deki gibi durur: **Paket > Programlar > Program > Include'lar**, **Fonksiyon grupları > Grup > Fonksiyon modülleri**, **Sınıf kütüphanesi**, **Sözlük nesneleri**. Yalnızca arşivdeki nesneler görünür. Bir programın `INCLUDE` ettiği nesne, kaydın başlığı ne derse desin include sayılır; programı arşivde olmayanlar paketin "Include'lar" klasöründe kalır. Paket, iş dosyasındaki "Nesneler" tablosundan veya nesnenin arşiv sayfasından okunur; bulunamazsa nesne "Paketi bilinmeyenler" altında görünür. `docs\kod` altındaki iş dosyaları, notlar, `docs` altındaki diğer konular ve uygulama kartları bunların altındadır.
- **Nesne sayfası:** Nesnenin geçtiği bütün işleri yeniden eskiye toplar. Sınıfın her metodu ayrı açılır, ABAP kodu renkli gösterilir. Arama kodun içine de bakar.
- **Kendiliğinden kayıt:** sap-adt ile bağlanan müşteride Claude'un aktive ettiği her nesne `docs\nesne` altına kaydedilir (Kurallar'da kapatılabilir). Başka bir işte değişen nesnenin önceki hâli saklanır.
- **SAP'den al:** Var olan nesneleri ada, pakete veya request numarasına göre arşive kaydeder. Include ana programıyla, program include'larıyla, fonksiyon grubu modülleriyle birlikte gelir; include birden çok programda kullanılıyorsa hangilerinin alınacağı sorulur. Paketin alt paketleri alınmaz. SAP'de bir şey değiştirmez, Node.js 22.19 gerektirir.
- **Not ekle:** Notlar `docs\notlar` altında md dosyası olur. Kokpit diğer belgeleri değiştirmez.
- **Yenile:** Belgeleri klasörden yeniden okur. Sekme açılınca ve Kokpit penceresine dönünce de kendiliğinden yapılır.

## Fiori uygulamaları
Müşteri sayfasındaki **Uygulamalar** sekmesi o müşterinin klasöründeki Fiori uygulamalarını gösterir.

![Uygulamalar sekmesi: müşteri klasöründeki Fiori uygulamaları](docs/goruntuler/uygulama.png)

- **Sistemden indir:** SAP'deki Z ve Y ile başlayan BSP uygulamalarını listeler. Seçilenler `<müşteri>\<uygulama>\webapp` altına iner; `package.json`, `ui5*.yaml` ve `.gitignore` eklenir. SAP'den yalnızca okunur. `test` ve `localService` klasörleri deploy sırasında dışarıda bırakıldıysa sistemden de gelmez.
- **Klasörden ekle:** Bilgisayardaki uygulamayı müşteri klasörüne kopyalar. `node_modules`, `dist` ve şifre içerebilen `.env` kopyalanmaz.

VS Code ve Claude müşteri düzeyinde açılır; SAP bağlantısı ve kurallar müşteri klasöründedir.

Var olan klasörün üzerine yazılmaz. Uygulama eklenince `AGENTS.md` (yoksa `CLAUDE.md`) içindeki uygulama tablosu yenilenir.

## Kurallar
Claude'un SAP'de neyi yapıp yapamayacağı **Ayarlar > Kurallar** sekmesinde açıklamasıyla listelenir. Her kural tüm müşteriler veya tek bir müşteri için açılıp kapatılır.

![Kurallar sekmesi: request açıklaması kalıbı ve kural grupları](docs/goruntuler/kurallar.png)

- **Request açıklaması kalıbı:** Sekmenin en üstünde girilir (varsayılan `<XX>:<GELİŞTİRİCİ>:<GG.AA.YYYY>:<AÇIKLAMA>`). Yeni request bu kalıpla açılır; adınızın kalıptaki yerinde geçmediği request'e yazılmaz.
- **Yapay zekâ nereden okur:** Müşteri klasöründeki `AGENTS.md` dosyasından. Oradaki tablo hangi işte hangi kural dosyasının okunacağını gösterir. Claude, Copilot, Codex veya Gemini oradan başlar ve yalnızca işine uyan dosyaları okur. Dosyalar müşteri eklenince, kural değişince ve Kokpit açılınca yenilenir; içerikleri **Talimatlar** sekmesinde görünür. Oradaki **Kuralları sıfırla**, müşteriye özel kural seçimlerini siler, ortak kuralı ezen dosyaları (`.ai-rules\local\Overrides`) ve elle değiştirilmiş ajanları yedekleyip ortak hâline döndürür; neyin değişeceğini önce gösterir.
- **Sistem bilgileri güncel kalır:** Sunucu, client, SID, dil veya bağlantı adı değişince `AGENTS.md` ve `CLAUDE.md` içindeki bilgiler de değişir. Müşteri sayfasındaki **Yeniden kur**, eskimiş bilgileri bugünkü bağlantıya göre düzeltir ve değişenleri listeler. Elle yazdığınız metin kalır, önceki hâl **Yedekler** sekmesindedir.
- **sap-adt ile bağlanan müşteri** ajan kitiyle kurulur. Ortak kurallar, ajanlar ve skill'ler ana klasöre bir kez konur (`.ai-rules`, `.claude\agents`, `.claude\skills`); müşteri klasörleri oraya klasör bağlantısıyla bakar. Müşteriye özel kurallar `.ai-rules\local`, uygulama ayrıntıları `.ai-state\apps` altındadır. Ortak bir dosyayı elle değiştirirseniz Kokpit üzerine yazmaz, yeni sürümü yanına `.yeni` uzantısıyla koyar.
- **vsp ile bağlanan müşteri** (ör. ECC) de aynı dört ajanı, ortak kuralları (`.ai-rules-vsp`) ve skill'leri alır; Kokpit bağlantısına `--mode focused` ekler. Her yazma çağrısında Claude izin sorar. Klasörde kendi ajanlarınız varsa veya `vsp.exe` eskiyse dokunulmaz: kurallar `.ai-rules\kokpit` altında kalır ve müşteri kartında nedeni yazar.
- **ADT'siz müşteri** konu dosyalarını, bu bağlantıyla nasıl çalışılacağını anlatan `rfc.md` dosyasını ve kitteki `sap-reviewer` ajanını alır; diğer ajanlar yazma aracı istediği için kurulmaz.
- **Kural durumu:** **Ayarlar > Kural durumu** kuralların, ajanların, skill'lerin ve müşteri bilgisinin her müşteride gerçekten devrede olup olmadığını tek tabloda, eksikleri nedeniyle gösterir. **Hepsini düzelt**, onayınızla düzeltilebilen müşterileri yeniden kurar.
- **Eklenti ve skill seçimi:** Dışarıdan gelen Claude plugin'leri ve skill'leri bütün müşterilerde **varsayılan olarak kapalıdır**; böylece Kokpit'in kurallarının ve ajanlarının önüne geçmezler. **Ayarlar > Plugin ve skiller** bütün müşterilerde, müşteri sayfasındaki sekme yalnızca o müşteride açıp kapatır. Kokpit'in skill'leriyle aynı adlı kişisel bir skill varsa Claude onu çalıştırır; Kokpit bunu iki sayfada ve **Kural durumu**'nda bildirir.
- **Paketler ve renk:** Müşteri ayarlarında **tüm paketler** seçilebilir. Müşteri renginin VS Code'a yansıması Ayarlar'dan kapatılabilir.
- **Yeni müşteri:** Geliştirme sistemi şifresiyle eklenirse Kokpit sistemi okur, sap-adt'ye geçirir ve kiti kurar. SAP'ye ulaşılamazsa müşteri vsp ile eklenir; sonradan **sap-adt'ye geç** ile tamamlanır.
- **Denetim:** **sap-adt** ile bağlanan müşteride kuralları sunucu da denetler; uymayan yazma reddedilir. **vsp** ile bağlanan müşteride kurallar yalnızca yazılı talimattır.
- **Arşivin yeri:** Claude'un dosya araçları `.abap` dosyası ve `arşiv` klasörü oluşturamaz; yasak `.claude\settings.local.json` dosyasına yazılır. Kod `docs\nesne` altına kaydedilir.
- **sap-adt'ye geç:** Müşteriyi vsp'den geçiren buton. Bir şey sorulmaz: adres, client, kullanıcı, paketler ve şifre bugünkü bağlantılardan, SID SAP'den okunan bilgiden gelir; sunucunun sertifikası alınıp `.sap-adt` klasöründe saklanır ve sonraki bağlantılarda yalnızca o kabul edilir. Sertifika yenilenirse sistem kartındaki **Sertifika > Değiştir > Sunucudan al** kullanılır. Geçiş için VPN'in açık olması ve [Node.js](https://nodejs.org/) 22.19 veya üstü gerekir. Geri dönmek için Yedekler sayfasından eski `.mcp.json` geri yüklenir.

## Ayarlar
![Genel sekmesi: tema, dil, ekran renkleri, geliştirici adı ve güncelleme](docs/goruntuler/genel.png)

- **Tema:** Windows ile aynı, açık veya koyu.
- **Ekran rengi müşteriye göre değişsin:** Kapatılırsa Kokpit her müşteride aynı mavi görünür.
- **Sistem tepsisi:** **Kapatınca sistem tepsisine küçült** açıksa pencereyi kapatmak Kokpit'i kapatmaz; çıkmak için saatin yanındaki simgeye sağ tıklayıp **Çıkış**'ı seçin.
- **Dil:** Türkçe (TR) veya İngilizce (EN) seçilir. Seçim yapılana kadar Windows'un dili geçerlidir: Türkçeyse Türkçe, değilse İngilizce. Claude'a verilen kurallar, MCP sunucusunun mesajları ve belgeler Türkçe kalır.
- **SAP geliştirici adı:** Request açıklamalarında aranır ve revizyon notlarına yazılır.

Seçimler `_kokpit\ayarlar.json` dosyasında durur.

### Proje klasörü
**Ayarlar > Genel > Proje klasörü > Değiştir…** ile bütün müşterilerin durduğu klasör değiştirilir. Seçtiğiniz klasör, dolu da olsa, proje klasörünün kendisi olur; içinde alt klasör açılmaz. Seçilen yer taranır ve uygun seçenekler sunulur:
- **Buradaki klasöre bağlan:** Eski klasörü kendiniz taşıdıysanız Kokpit onu bulur, eksik müşterileri söyler ve içindeki yolları yeni yere göre düzeltir.
- **Şu anki müşterileri buraya taşı:** Önce VS Code pencerelerini ve Claude oturumlarını kapatın. Bir klasör açıksa veya yeni yerde aynı adlı bir müşteri varsa taşıma yapılmaz, her şey eski yerinde kalır. Eski klasör, siz Ayarlar'dan silene kadar durur.
- **Burada sıfırdan başla / Bu klasörü proje klasörü yap:** Yeni kurulum yapar; klasördeki Kokpit müşterileri (içinde `.mcp.json` veya `.code-workspace` olan klasörler) görünür, diğer klasörler listelenmez. İçlerine ve eski klasöre dokunulmaz.

Claude Code eski sohbetleri klasör yoluna göre sakladığı için taşınan müşteride önceki sohbetler `--resume` listesinde görünmez ve araç izinleri bir kez yeniden sorulur.

### Ayarların yedeği
**Ayarlar > Genel > Ayarların yedeği > Yedek al** müşteri bağlantılarını, kuralları, Kokpit ayarlarını ve geçmişi İndirilenler klasöründe tek dosyaya yazar. Yeni bilgisayarda **Geri yükle…** ile açılır. Şifreler, uygulama kodları ve `docs` belgeleri girmez; sistem adresleri ve SAP kullanıcı adları girer. Geri yüklerken var olan müşteriye dokunulmaz, bağlantılar salt okunur gelir ve şifreler yeniden girilir.

### Kullanım
Claude ve Codex için kalan hakkı (oturum, haftalık) ve hangi müşteri klasöründe ne kadar kullanıldığını gösterir. Bilgiler bu programların bilgisayarınıza yazdığı kayıtlardan okunur; sohbet metinleri okunmaz, kod yalnızca siz bir değişikliği açınca okunur. Günlük toplamlar ve değişiklik listesi (müşteri, bağlantı, işlem, nesne ve taşıma isteği adı) `_kokpit\veri\kullanim-gecmisi.json` dosyasında saklanır.

Kalan hak kutusundaki **Ana sayfaya ekle** işaretliyse o bilgi Çalışma sayfasının üstünde küçük kart olarak görünür.

- **Müşteri payı:** haftalık hakkın yaklaşık yüzde kaçının hangi müşteriye gittiği. Aynı hesap başka bir bilgisayarda da kullanılıyorsa o kullanım da buradaki müşterilere dağılır.
- **Tahmin ve uyarı:** hakkın bu hızla ne zaman biteceği; %75 ve %90'da Windows bildirimi. Müşteriye haftalık uyarı sınırı konabilir (kullanımı durdurmaz). Uyarılar Kokpit açıkken gelir.
- **Aylar:** günlük toplamlar saklanır, her ay Excel'e aktarılabilir.

## Güncelleme
Kokpit her açılışta ve saatte bir yeni sürüm arar; **Ayarlar > Genel > Güncellemeleri denetle** ile elle de bakılır. Yeni sürüm çıkınca kurma penceresi açılır (her sürüm için bir kez); ana sayfadaki şerit ve sol menüdeki **Güncelle** butonu güncellenene kadar durur. Kokpit arkada veya tepsideyken Windows bildirimi gelir. Yalnızca yayıncının imzası doğrulanan sürüm kurulur. Windows izin isteyince **Evet** deyin; Kokpit kapanıp yeni sürümle açılır. Müşteri klasörlerine, ayarlara ve şifrelere dokunulmaz.

## Gizlilik
Müşteri bilgileri, ayarlar ve şifreler yalnızca sizin bilgisayarınızda durur. Şifreler Windows kasasında saklanır, dosyaya yazılmaz.

## Geliştirme
Rust (rustup), Microsoft C++ Build Tools ve Inno Setup 6 (`winget install JRSoftware.InnoSetup`) gerekir. Komutlar deponun ana klasöründe çalıştırılır.

| Klasör | İçerik |
|---|---|
| `crates/kokpit` | Ana uygulama (Tauri): komutlar, simgeler, müşteri klasörü şablonları |
| `crates/vsp-baslat` | vsp.exe'yi veya sap-adt sunucusunu Windows kasasındaki şifreyle başlatan küçük program; ADT'siz sistemin MCP sunucusu da bunun içindedir |
| `crates/rfc` | ADT'siz sistemler için SOAP-RFC istemcisi, okuma araçları ve MCP sunucusu |
| `crates/kasa` | Windows kasasına erişim; diğer ikisi kullanır |
| `ui` | Arayüz (HTML, CSS, JavaScript) |
| `betikler` | Derleme, yayın ve simge üretme betikleri; kurulum sihirbazı (`kurulum.iss`) |

- Derleme: `powershell -ExecutionPolicy Bypass -File betikler\derle.ps1`
  Kurulum dosyasını `%LOCALAPPDATA%\SAP-Kokpit\kurulum` klasörüne koyar.
- Yeni sürüm, GitHub'dan:
  1. `Cargo.toml` içindeki sürümü yükseltin, `cargo check` çalıştırın (`Cargo.lock` yenilenir) ve `docs/surum-notlari.md` dosyasına o sürümün bölümünü yazın; PR ile `main` dalına alın.
  2. **Actions > Yayın > Run workflow**. GitHub test eder ve paketi derler.
  3. Onaylayanlardan biri (başlatan da olabilir) **Review deployments** ile kabul edince paket imzalanır ve yayınlanır.

  Yazma yetkisi olan herkes başlatabilir; imza anahtarı onaydan önce hiçbir adıma verilmez. sap-adt sunucusu `betikler/sunucu.json` içindeki depo ve commit'ten alınır.
- Yayın düzeninin bir kerelik kurulumu (depo sahibi): `powershell -ExecutionPolicy Bypass -File betikler\yayin-anahtari.ps1`
- Elle yayın, yedek yol: `powershell -ExecutionPolicy Bypass -File betikler\yayinla.ps1 -Surum 1.2.0`
  Yalnızca ilk imza anahtarının olduğu bilgisayarda çalışır; 6 dosyayı hazırlar, `gh` kuruluysa taslak sürüme yükler. sap-adt sunucusunu yandaki `sap-adt-mcp-tp` klasöründen alır.
- Testler: `cargo test --release --locked`. Her PR'da GitHub'da da çalışır (`.github/workflows/test.yml`).
- Ekran denemesi: `node betikler/ekran-dene.mjs` bütün sayfaları uydurma veriyle görünmeyen bir Edge penceresinde açıp düğmelere basar; hata, taşma veya çevrilmemiş metin varsa söyler. Her sürümden önce kendiliğinden çalışır. Yeni bir Rust komutu eklenince uydurma karşılığı `betikler/ekran-veri.js` dosyasına yazılır.
- Dil: Yeni bir metin eklenince İngilizcesi `crates/kokpit/sablon/en.json` dosyasına yazılır; `node betikler/dil-denetle.mjs` eksikleri listeler.

SAP bağlantısını [vsp](https://github.com/oisee/vibing-steampunk) (MIT) veya sap-adt sunucusu sağlar; ikisi de kurulum dosyasının içindedir. ADT'siz sistemlerde bağlantıyı `vsp-baslat.exe` kendisi kurar.
