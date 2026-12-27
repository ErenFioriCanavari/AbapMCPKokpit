---
description: Release'e göre modern ABAP sözdizimi, yasak eski yapılar, pretty printer
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [LINE_LENGTH, OCCURS, MOVE_TO, COMPUTE, DESCRIBE_LINES]
min_release: 7.40
---

# Modern ABAP

Hangi sözdiziminin kullanılacağı AGENTS.md → "Müşteri profili" → **ABAP release (SAP_BASIS)** değerine göre seçilir. Profil boşsa `abapfs_get_sap_system_info` sonucuna bakılır; emin olunamazsa sistemdeki mevcut bir Z programının sözdizimine uyulur.

## Release tablosu

| Özellik | En düşük |
|---|---|
| Inline `DATA( )`, `FIELD-SYMBOL( )`, `VALUE #( )`, `NEW #( )`, `CONV`, `COND`, `SWITCH`, string template `\|...\|`, tablo ifadesi `itab[ ... ]`, `line_exists( )` | 7.40 SP02 |
| Open SQL `@` host değişkenleri, virgüllü alan listesi, `INTO @DATA( )` | 7.40 SP05 |
| `FOR ... IN`, `REDUCE`, `FILTER`, `CORRESPONDING` | 7.40 SP08 |
| `RAISE EXCEPTION ... MESSAGE`, `if_t100_dyn_msg`, `xsdbool` güvenli kullanım | 7.50 |
| SQL'de `CASE`, string fonksiyonları, `INTO TABLE @DATA` içinde ifadeler | 7.50 |
| `ENUM` tipleri | 7.51 |
| `GROUP BY` / `LOOP AT GROUP` | 7.40 SP08 |

Release bu tablodaki değerin altındaysa o özellik kullanılmaz; klasik karşılığı yazılır.

## Kurallar

1. `'X'` / `' '` yerine `abap_true` / `abap_false`.
2. Yeni kodda yasak: `OCCURS`, header line'lı tablo (`TABLES` parametresi dışında), `MOVE ... TO`, `COMPUTE`, `FORM` / `PERFORM` (yeni programda), `CALL METHOD` (statik çağrı dışında), `DESCRIBE TABLE ... LINES` (`lines( )` kullanılır), `CONCATENATE` (string template kullanılır), `READ TABLE ... WITH KEY` yerine mümkünse tablo ifadesi.
3. Var olan bir programda değişiklik yapılıyorsa: yeni eklenen kod modern yazılır; mevcut kod yalnızca değişikliğin parçasıysa modernleştirilir. `FORM` tabanlı eski programa yeni `FORM` eklemek gerekirse programın mevcut stiline uyulur ve bu planda belirtilir.
4. Tablo ifadesi (`itab[ ... ]`) satır bulunamazsa `CX_SY_ITAB_LINE_NOT_FOUND` fırlatır. Bulunamama ihtimali varsa `VALUE #( itab[ ... ] OPTIONAL )`, `line_exists( )` veya `ASSIGN itab[ ... ] TO <fs>` + `sy-subrc` kullanılır.
5. Anahtar okuma için `HASHED TABLE`, aralık/`WHERE` için `SORTED TABLE`.
6. Değişken adları `AbapNaming/variables.md`'ye uyar.
7. Sabit değerler `CONSTANTS` ile tanımlanır; kod içinde sihirli değer (`'ZB'`, `'100'`) bırakılmaz.
8. Ölü kod (yorum satırına alınmış eski kod) yeni değişiklikte bırakılmaz; eski kodun geçmişi sürüm geçmişinde durur.

## Satır uzunluğu (yorum dahil)

Kaynak satırı **en fazla 72 karakter** olur; yorum satırları (`*` ve `"`) dahil, girinti dahil. Gerekçe: `REUSE_ALV_FIELDCATALOG_MERGE` (`K_KKB_FIELDCAT_MERGE`) program kaynağını 72 karakterlik tabloya okur; programda (veya include'larında) 73+ karakterlik tek satır varsa çalışma anında `READ_REPORT_LINE_TOO_LONG` dump'ı verir. ADT 255'e kadar satıra izin verdiği için hata derleme/aktivasyonda çıkmaz, kullanıcıda patlar.

1. Uzun yorum alt satıra bölünür; her satır kendi `*` / `"` işaretiyle başlar. Satır sonu yorumu (`" ...`) sığmıyorsa üst satıra ayrı yorum olarak taşınır.
2. Uzun kod satırı ifade sınırından bölünür (parametre/`WHERE` koşulu/string template parçası başına bir satır); string literal bölünmesi gerekiyorsa `&&` ile birleştirilir.
3. Yazarken satırlar 72'yi aşmayacak biçimde kurulur. `sap-adt` sunucusu yeni veya değişen satırlarda 72 aşımını bulursa yazmayı reddeder (`LINE_LENGTH`) ve satır numaralarını bildirir; satırı bölüp çağrıyı yenile. Denetim yalnızca klasik platformda (`gui`) ve program/sınıf/FM kaynağında çalışır; tablo/CDS/diğer nesnelerde çalışmaz.
4. Var olan programda değişiklik yaparken mevcut 72+ satırlar **dokunulmadıysa** düzeltilmez ama PLAN/sonuçta bildirilir; programda `REUSE_ALV_FIELDCATALOG_MERGE` çağrısı varsa (veya eklenecekse) bu satırlar düzeltmenin parçası olur (kullanıcıya sorulur).
5. Kural programın tüm include'larını kapsar (TOP, SEL, CLS, F01 ...).

## Pretty printer

- Anahtar kelimeler **büyük harf**, girinti açık (şirket standardı).
- Yazılan kod bu biçimde üretilir; ADT pretty printer ayarına güvenilmez.

## Rapor ALV

Tüm raporlarda `cl_gui_alv_grid` + `cl_gui_docking_container` kullanılır (`report-standard.md`). `CL_SALV_TABLE` yeni raporda kullanılmaz.
