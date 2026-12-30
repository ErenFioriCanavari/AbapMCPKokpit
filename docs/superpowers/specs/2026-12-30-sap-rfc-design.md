# ADT'siz sistemler için SAP-RFC bağlantısı (1.20.1)

## Amaç

Kokpit bugün yalnızca ADT sunan sistemlere bağlanabiliyor (`vsp`, `sap-adt`).
ADT'si olmayan sistemlerde (ör. NetWeaver 7.00 / 7.01) Claude koda ulaşamıyor.
Bu sürüm üçüncü bir bağlantı türü ekler: SOAP-RFC (`/sap/bc/soap/rfc`) üzerinden
**salt okunur** erişim. SAP tarafına kurulum gerekmez.

## Hedefler

- "Sistem ekle" ekranından ADT'siz bir sistem eklenebilir.
- Şifre diğer bağlantılar gibi Windows kasasında durur.
- Müşteri klasörü `.mcp.json` ve salt okunur kurallarla kendiliğinden kurulur.
- Claude program, include, fonksiyon, sınıf, tablo yapısı ve tablo içeriği okuyabilir.
- Sürüm `1.20.1` olur.

## Hedef olmayanlar

- SAP'ye yazma, aktivasyon, transport işlemleri.
- ADT'siz sistemde reviewer dışındaki ajanlar, belge arşivinin "SAP'den al" özelliği, Fiori indirme.
- Kurulum dosyası çıkarmak ve sürüm yayımlamak (imza anahtarı yayıncıdadır).

## Kötü sonuç sayılacaklar

- Mevcut `vsp` veya `sap-adt` müşterisinin davranışının değişmesi.
- Şifrenin dosyaya, komut satırına veya hata iletisine yazılması.
- Yanlış şifreyle yinelenen denemeler yüzünden SAP kullanıcısının kilitlenmesi.

## Yaklaşımlar

| Yaklaşım | Artı | Eksi |
|---|---|---|
| Var olan Node sunucusunu pakete koymak | Kod hazır ve 7.01'de denenmiş | Ayrı npm paketleme adımı, iki dil |
| **Rust'ta yeniden yazmak (seçilen)** | Repo tek dil kalır, Node gerekmez | SOAP ve MCP kısmı yeniden yazılır, gerçek sistemde yeniden denenir |
| `sap-adt` sunucusuna eklemek | Tek sunucu | O depoya erişim yok |

## Tasarım

### Sunucu

- `vsp-baslat.exe` içine yeni bir mod: `--sap-rfc <kasa kaydı> --url <adres> --client <mandt> --language <dil>`.
  Yeni exe olmadığı için kurulum ve güncelleme adımları değişmez.
- MCP stdio (JSON-RPC): `initialize`, `ping`, `tools/list`, `tools/call`.
- HTTP için Windows'un `curl.exe`'si (Kokpit zaten kullanıyor). Şifre ve gövde komut
  satırına değil, curl'ün standart girişine yazılır. Yönlendirme izlenmez.
- XML okuma için `quick-xml`.
- Kasa okuma ve canlı sistem onayı bugünkü `vsp-baslat` akışıyla aynıdır.
- SAP bir kez 401 dönerse sunucu o oturumda yeni istek göndermez (kullanıcı kilitlenmesin).
- İstek zaman aşımı 60 saniye.

### Araçlar

Her sistem ayrı bir MCP sunucusudur, bu yüzden `system` parametresi ve `list_systems` yoktur.

| Araç | SAP fonksiyonu |
|---|---|
| `read_source` | `RPY_PROGRAM_READ` (`RFC_READ_REPORT` 7.01'de boş dönüyor) |
| `read_function` | `RFC_READ_TABLE` (TFDIR) + `RPY_PROGRAM_READ` |
| `read_class` | `RFC_READ_TABLE` (TRDIR, TMDIR) |
| `find_objects` | `RFC_READ_TABLE` (TADIR), en fazla 200 satır |
| `table_structure` | `DDIF_FIELDINFO_GET` |
| `read_table` | `RFC_READ_TABLE`, en fazla 1000 satır, satır 512 karakter |

Davranış, `sap-soap-rfc-mcp` (Node) ile aynıdır: `WHERE` satırları 72 karakteri
geçmeyecek şekilde yalnızca boşluklardan bölünür, tırnak içi bölünmez.

### Kokpit

- Yeni başlatıcı türü `rfc`: `musteri.rs` `.mcp.json` kaydını tanır, sistem her zaman
  salt okunurdur ve salt okunur ayarı kilitlidir.
- "Sistem ekle" ekranına "Bağlantı türü: ADT / ADT'siz (SOAP-RFC)" seçimi.
  ADT'sizde paket ve adres arama gösterilmez, `vsp.exe` kopyalanmaz.
- "Bağlantıyı dene" ve "Sistem bilgileri" ADT yerine SOAP-RFC ile çalışır
  (`RFC_SYSTEM_INFO`, sürüm için `CVERS`).
- `kit::is_vsp` `rfc` müşterisini kapsamaz; vsp ajan kiti kurulmaz.
- Arayüz metinleri TR ve EN (`en.json`), ekran denemesi verisi (`ekran-veri.js`), README.

### Müşteri kuralları

`CLAUDE.md` içine:

- Bağlantı salt okunurdur; değişiklik "nesne + satır aralığı + yeni kod" olarak verilir,
  kullanıcı SE38 / SE37 / SE24'te yapıştırır.
- Kod sistemin ABAP sürümüne göre yazılır (7.40 öncesinde satır içi tanım yok).
- LOOP içinde SELECT yazılmaz.

## Benim verdiğim kararlar

Onaylarken bunlara bakın; yanlış olan varsa değiştirilir.

1. Bir müşteride ya yalnızca `rfc` sistemleri olur ya da hiç olmaz. Karışık eklemede açık bir hata verilir.
2. ADT'siz müşteriye kurallar ve kitteki `sap-reviewer` kurulur; reviewer'ın araçları SAP-RFC okuma
   araçlarıdır (ATC ve birim testi çalıştıramaz). Diğer ajanlar ilk sürümde kurulmaz.
3. `https` adreslerinde sertifika denetimi, `vsp` bağlantılarındaki gibi kapalıdır (`--insecure`).
   `http` adresinde şifre ağda şifrelenmeden gider; VPN içinde kullanılmalıdır.
4. "Paylaş" `rfc` sistemlerini ilk sürümde desteklemez ve bunu söyler.

## Kurucuya bırakılanlar

Rust modül ayrımı, ekran yerleşimi, hata iletilerinin metni.

## Doğrulama

- `cargo test --release --locked` (yeni testler: zarf kurma, yanıt ayrıştırma, `WHERE` bölme,
  `.mcp.json` tanıma, mevcut bağlantıların değişmemesi).
- `node betikler/dil-denetle.mjs`, `node betikler/ekran-dene.mjs`.
- ADT'siz gerçek bir geliştirme sisteminde altı aracın elle denenmesi.
- Sonda tüm değişiklik bağımsız bir Opus 5.6 incelemesinden geçer.
