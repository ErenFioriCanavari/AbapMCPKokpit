# vsp müşterilerine ajan kiti

## Amaç
Ajan sistemi ve `sap-ajan-kit` kuralları projenin birinci önceliği. Bugün yalnızca sap-adt müşterilerine kuruluyor;
vsp ile bağlanan müşterilerde ajan yok. vsp müşterilerine de kit kurulur.

## Yaklaşımlar
- **A (seçildi):** aynı kaynaktan ikinci bir vsp sürümü üretilir. Her müşteri kendi sunucusuna uygun metni görür.
- B: tek kit, iki sunucunun araç adları bir arada. Claude'un karıştırma riski yüksek.

## Kurallar
- Kaynak tek: `betikler/sap-ajan-kit` → sap-adt sürümü → `betikler/kit-vsp.mjs` → `sablon/kit/vsp/`.
  Beklenen satır bulunamazsa veya sap-adt'ye özgü bir ad kalırsa hiçbir şey yazılmaz.
- Ana klasör: `.ai-rules-vsp`, `.claude\skills-vsp`; müşteri klasörü bağlantıyla bakar. sap-adt kurulumuna ve
  kullanıcının elle kurduğu `.ai-rules` / `.claude\agents` klasörlerine dokunulmaz.
- Ajanlar müşteri klasörüne kopyalanır (sunucu adları müşteriye göre değişir). Elle değiştirilen ezilmez.
- vsp sunucularına `--mode focused` eklenir (yedek alınır). Tek araçlı `SAP` yasaklanır.
- `sap-explorer`, `sap-reviewer`, `sap-documenter` SAP'ye yazma aracı almaz.
- Yazma, aktivasyon, rapor çalıştırma ve debug araçları her çağrıda izin ister. RFC çağrısı, zip deploy,
  ZADT_VSP kurulumu ve nesne taşıma yasaktır.
- Üç bağlantıdan biri kurulamıyorsa (klasör dolu, başka yere bağlı) müşteri bugünkü konu dosyalarıyla kalır.
- `CLAUDE.md` içinde Kokpit'in yazdığı bağlantı ve paket satırları ayarla birlikte yenilenir.
- sap-adt'ye geçişte vsp bağlantıları ve kopyalanan ajanlar sap-adt kitiyle değişir.

## Sınırlar
- Kod kurallarını vsp denetlemez; Claude ve `sap-reviewer` uyar.
- İş başında tek onay yerine sohbette plan onayı ve her yazmada izin penceresi vardır.
- Mesaj sınıfına yazma aracı yoktur; manuel adımdır (SE91).

## Kapsam dışı
Public Cloud ve yalnızca VS Code eklentisiyle bağlanan müşteriler.
