---
description: ABAP geliştirme çalışma şekli — PLAN/UYGULA modları, plan içeriği, gruplama, kendi kendini düzeltme
roles: [abap-geliştirme, orkestrasyon, mimari]
applies_to: [ecc, s4, cloud]
---

# ABAP Çalışma Şekli

## 1. İki mod

| Mod | Ne yapılır | Sisteme yazma |
|---|---|---|
| **PLAN** | Mevcut nesneler okunur, değişiklik tasarlanır, plan çıkarılır | Yok |
| **UYGULA** | Onaylanan plan `adt-write-flow.md` akışıyla uygulanır | Var |

sap-developer her işe PLAN modunda başlar: planı sunar, `set_work_plan` çağırır ve kullanıcı izin penceresinde onaylayana kadar SAP'ye yazmaz. UYGULA modu yalnızca kullanıcı onayından sonra çalışır. Onay, planda adı geçen nesneler ve davranış için geçerlidir.

## 2. PLAN modunda yapılanlar

1. Sistem doğrulama (`AgentRules/common.md` §2).
2. Değişecek her nesnenin **tamamı** okunur (`abapfs_get_object_source`, uzun nesnelerde `firstLine`/`lastLine` ile parça parça, sınıflarda gerekirse `onlyMethod`).
3. Kullanılacak tablo, alan, BAPI, sınıf sistemde doğrulanır.
4. Var olan nesnenin transport durumu okunur (`abapfs_get_object_transport_status`).
5. Plan aşağıdaki formatta kullanıcıya sunulur; ardından `set_work_plan` çağrılır ve onay izin penceresinde alınır.

### Plan formatı

```
## Plan: <iş özeti>

### Modül ve paket
- Modül: <XX> (gerekçe: <iş konusu>)
- Paket: <paket> (kaynak: <ilgili nesnenin paketi / aynı modüldeki paket / kullanıcıya soruldu>)

### Nesneler
| # | Nesne | Tür | İşlem | Paket | Not |
|---|---|---|---|---|---|
| 1 | ZPM_CL_BILDIRIM | CLAS/OC | yeni | ZPM | save metodu |
| 2 | ZPMF_BKM_NOTIF_SAVE | FUGR/FF | değişiklik | — | sınıfı çağıracak |

### Değişiklik özeti
- <nesne>: <ne değişiyor, neden> (değişiklikte: eski/yeni kısa karşılaştırma)

### Text symbol / mesajlar
| Nesne | Id | Metin |

### SEGW değişiklik listesi (OData işlerinde, ODataRules/segw-limits.md formatında)

### Transport
- Kullanılacak: <.ai-state/transport.json'daki request | kilitli olduğu request | SEÇİLMEDİ>
- Request modülü iş modülünden farklı mı: <evet/hayır>

### Manuel adımlar
1. <SE51 / SE41 / SEGW ...>

### Varsayımlar ve kontrol edilmesi gerekenler
- <alan adı, append alanı, tablo ...>
```

## 3. Sorulması gereken bilgiler

Eksikse plan **tek seferde** kullanıcıya sorulur (her eksik için ayrı soru turu açılmaz):

- Rapor işlerinde `AbapRules/report-standard.md` §1 tablosundaki bilgiler. ALV kolonları tablo halinde gösterilir ve onay alınır.
- Paket — yalnızca `transport-package.md`'deki sırayla bulunamazsa.
- Modül — iş birden fazla modüle eşit uyuyorsa (ör. PM bakım siparişinde MM malzeme tüketimi).
- Rapor dışı yeni programda Object ID (`<XX>_<NUM4>`).

## 4. Büyük işlerde bölme

Plan 5'ten fazla nesne içeriyorsa gruplara bölünür ve gruplar sırayla uygulanır; her grup sonunda aktivasyon ve kısa rapor:

1. DDIC ve CDS (domain, data element, yapı, tablo tipi, tablo, CDS)
2. Sınıflar, exception sınıfları, fonksiyon grupları ve fonksiyonlar
3. OData (MPC_EXT, DPC_EXT) ve raporlar

Bir grup başarısız olursa sonraki gruba geçilmez.

## 5. Kendi kendini düzeltme

- Syntax veya aktivasyon hatası: en fazla **2 deneme** (`AgentRules/common.md` §8).
- Düzeltme yalnızca onaylanmış nesneler içinde yapılır ve yeniden onay gerektirmez.
- Düzeltme yeni nesne gerektiriyorsa (ör. eksik data element) durulur ve kullanıcıdan onay alınır.

## 6. Test

- ABAP Unit test include'u yalnızca iki durumda yazılır: kullanıcı istediğinde veya **yeni bir iş mantığı sınıfı** (`Z<XX>_CL_*`) oluşturulduğunda.
- Test include'u `abapfs_create_test_include` ile açılır, `abapfs_run_unit_tests` ile çalıştırılır.

## 7. Bitiş

UYGULA modunun sonunda dönüş bloğunda (`AgentRules/common.md` §9):

- Aktive edilen nesneler ve request
- `review-gerekli` bayrağı (ABAP işi tamamlandığında her zaman)
- OData metadata'sı değiştiyse `metadata-değişti`
- Manuel adımlar
- Kod yazıldı ve geliştirme tamamlandıysa `dokümantasyon-gerekli`
