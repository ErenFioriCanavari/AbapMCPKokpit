---
description: ABAP kod inceleme kontrol listesi (seviyeli) ve rapor formatı
roles: [inceleme]
applies_to: [ecc, s4]
enforced_by: [ATC_AFTER_CHANGE]
---

# ABAP İnceleme

**Seviyeler:** Kritik → otomatik düzeltilir · Orta → kullanıcıya sorulur (düzelt/bırak) · Düşük → yalnızca raporlanır.

**Kapsam:** Yalnızca bu işte yazılan/değişen kod. Eski koddaki bulgular "Eski kod (bilgi)" bölümüne gider ve düzeltilmez. Değişen blokları bulmak için `abapfs_get_version_history` (`compare_versions`) kullanılır.

Bu listeyle birlikte `security-review.md` de çalıştırılır.

| Seviye | Kontrol |
|---|---|
| Kritik | SELECT LOOP içinde veya iç içe SELECT |
| Kritik | `FOR ALL ENTRIES` öncesinde tablo boşluk kontrolü yok |
| Kritik | Standart SAP nesnesi değiştirilmiş (Z/Y dışı) veya SEGW'nin ürettiği MPC/DPC düzenlenmiş |
| Kritik | Sınıfta, exit'te veya BAdI'de `COMMIT`/`ROLLBACK` |
| Kritik | BAPI sonrasında E/A kontrolü yok veya hata varken commit |
| Kritik | OData akışında `MESSAGE ... TYPE 'E'` (INTO olmadan) |
| Kritik | Deep tip bileşen adı navigation property ABAP adıyla eşleşmiyor |
| Kritik | Kalmış `BREAK-POINT` / `BREAK <kullanıcı>` |
| Kritik | Onaysız standart tablo `UPDATE`/`MODIFY`/`DELETE` |
| Kritik | Oluşturma atlandığında kaydetme BAPI'si boş anahtarla çağrılıyor (güncelleme dalı yok) |
| Kritik | Kaynakta 72 karakteri aşan satır (yorum dahil) — `REUSE_ALV_FIELDCATALOG_MERGE` çalışma anında `READ_REPORT_LINE_TOO_LONG` verir; satır bölünür (`modern-abap.md`) |
| Orta | `SELECT *` |
| Orta | `SELECT SINGLE` / `READ TABLE` / `CALL FUNCTION ... EXCEPTIONS` / `AUTHORITY-CHECK` sonrası `sy-subrc` kontrol edilmemiş |
| Orta | `CALL FUNCTION` `EXCEPTIONS OTHERS` olmadan |
| Orta | Mesajlar eziliyor (`et_return = ...`, `TABLES return = et_return` ardışık çağrılarda) |
| Orta | Kullanıcı metni koda gömülü (text symbol / mesaj sınıfı yok) |
| Orta | Sihirli değer (`CONSTANTS` yok) |
| Orta | İş mantığı DPC_EXT'te veya giriş fonksiyonunda (sınıfta olmalı) |
| Orta | Sınıfta static durum veya fonksiyon grubu global verisi kullanımı |
| Orta | Commit'ten sonra veritabanı işlemi (ayrı LUW) |
| Orta | İsimlendirme ihlali (`AbapNaming/*`) |
| Orta | Rapor standardından sapma (include yapısı, `cl_gui_alv_grid`, `lcl_main`, MDL'de iş mantığı, `WHEN OTHERS. no_out`) |
| Orta | Yeni kodda eski sözdizimi: `OCCURS`, header line, `FORM`, `MOVE`, `CONCATENATE` |
| Orta | Tablo ifadesi bulunamama ihtimali varken `OPTIONAL`/`line_exists` yok |
| Orta | MPC_EXT'te bound kontrolsüz zincirleme çağrı |
| Orta | Media entity Mimetype alanı `set_media_content_type` ile işaretlenmemiş |
| Orta | Var olan nesnede değişiklik var, revizyon notu yok |
| Orta | Yeni iş mantığı sınıfında (`Z<XX>_CL_*`) ABAP Unit testi yok (`unit-testing.md`) |
| Orta | Test gerçek veritabanından okuyor/yazıyor veya `test1` gibi anlamsız metot adı kullanıyor (`unit-testing.md`) |
| Orta | Exit/BAdI/enhancement içinde iş mantığı var (sınıfa delege edilmeli) veya teknoloji seçimi `enhancement.md` §1 sırasına uymuyor |
| Orta | CMOD projesi aktif değil veya aynı SMOD uzantısı başka projede kullanılıyor (`enhancement.md` §5) |
| Orta | Implicit enhancement veya enhancement section gerekçesiz / onaysız kullanılmış |
| Düşük | Pretty printer uygulanmamış (büyük harf anahtar kelime, girinti) |
| Düşük | Kullanılmayan değişken, yorum satırına alınmış ölü kod |
| Düşük | Tablo tanımında `DEFAULT KEY` (açık anahtar veya `EMPTY KEY` verilmeli) |
| Düşük | `LOOP AT ... EXIT` (`READ TABLE`/`line_exists` yeterli) veya LOOP içinde `WHERE` yerine iç içe `IF` |
| Düşük | İç içe `IF` derinliği 3'ten fazla (metoda çıkarılmalı) |
| Düşük | Program/sınıf başlığında eksik alan |

## ATC

- `abapfs_run_atc_analysis` (`objects` veya `transport`), sistemin **varsayılan varyantı** ile.
- Sonuç yalnızca **özet** olarak raporlanır (hata/uyarı/bilgi sayısı + başlıklar). ATC önceliklerinin bu seviyelere eşlenmesi ertelendi; ATC bulguları ayrı bölümde listelenir, otomatik düzeltilmez.

## Rapor formatı

```
## İnceleme: <iş özeti>
Kapsam: <nesne listesi>

### Bulgular
| # | Seviye | Nesne | Satır | Kural | Açıklama | Öneri |

### Eski kod (bilgi)
| Nesne | Satır | Kural | Açıklama |

### ATC özeti
Hata: N · Uyarı: N · Bilgi: N  (varyant: varsayılan)

### Sonuç
Kritik: N (otomatik düzeltilecek) · Orta: N (onayını bekliyor) · Düşük: N
```
