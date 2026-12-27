---
description: Katman yapısı (DPC_EXT → fonksiyon → iş sınıfı), BAPI kullanımı ve commit kuralları
roles: [abap-geliştirme, mimari, inceleme]
applies_to: [ecc, s4]
enforced_by: [FM_EXCEPTIONS]
---

# Katmanlar, BAPI ve Commit

## 1. Katman yapısı

```
UI5 ──OData──▶ DPC_EXT ──▶ Z<XX>F_<PROJE>_<NESNE>_<İŞLEM> ──▶ Z<XX>_CL_<NESNE>
               (eşleme,     (giriş noktası: sınıfı çağırır,     (doğrulama, eşleme,
                log)         hatayı et_return'e çevirir,         BAPI; commit YOK)
                             commit/rollback yapar)

Rapor ────────────────────────────────────────────────────▶ Z<XX>_CL_<NESNE>  (commit'i rapor yapar)
Exit/BAdI ────────────────────────────────────────────────▶ Z<XX>_CL_<NESNE>  (commit yok)
```

1. **İş mantığı sınıftadır** (`Z<XX>_CL_<NESNE>`): her iş nesnesi için bir sınıf, her işlem için bir metod (`save`, `get_detail`, ...). İşlem başına sınıf açılmaz.
2. **OData çağrıları fonksiyondan geçer** (`Z<XX>F_<PROJE>_<NESNE>_<İŞLEM>`). Fonksiyon yalnızca aktarım yapar: sınıf çağrısı, exception → `et_return`, commit/rollback. Fonksiyonda `IF` ile iş kuralı yazılmaz.
3. **DPC_EXT incedir**: okuma, eşleme, fonksiyon çağrısı, `rfc_save_log`, dönüş (`ODataRules/dpc-ext-patterns.md`).
4. Sınıf instance metodlarla yazılır, `CREATE PUBLIC`, global durum tutmaz.
5. Birden çok fonksiyonun paylaştığı karmaşık hesaplama veya birim testi gereken kritik iş varsa bu ayrım zorunludur; çok basit okuma fonksiyonlarında (tek SELECT, `_DETAIL`) sınıf atlanabilir — PLAN'da belirtilir.
6. Mevcut fonksiyonlar (`ZPMF_BKM_*` gibi) bu yapıya **otomatik taşınmaz**; yalnızca o fonksiyona dokunan bir işte ve kullanıcı isterse taşınır.

## 2. Commit kuralları

| Çağıran | Commit / rollback |
|---|---|
| İş sınıfı (`Z<XX>_CL_*`) | **Asla** |
| OData giriş fonksiyonu | Kendisi yapar (`BAPI_TRANSACTION_COMMIT`, `wait = abap_true`) |
| Rapor (`lcl_main`) | Rapor yapar |
| User exit / BAdI / enhancement | **Asla** (çağıran standart işlem commit eder) |
| Arka plan işi / mail | Çağıranın commit'ine bırakılır; tek başına çalışıyorsa kendisi yapar |

- `COMMIT WORK` yerine `BAPI_TRANSACTION_COMMIT` (`wait = abap_true`); dönüşü kontrol edilir.
- Aynı mantıksal iş tek commit ile kapatılır; her BAPI'den sonra ayrı commit yapılmaz.
- Commit'ten sonra veritabanı işlemi yapılmaz; ek güncellemeler commit'ten önce yapılır.
- Atomik çoklu kayıt ("ya hepsi ya hiçbiri") tek deep entity olarak tasarlanır; `$batch` changeset'te birden fazla işlem birlikte geri alınamaz (fonksiyonlar kendi commit'ini yapar).

## 3. BAPI kuralları

1. Her BAPI'nin `RETURN`'ü ayrı tabloya alınır ve sonuç tablosuna `APPEND LINES OF` ile eklenir; önceki mesajlar ezilmez.
2. Hata kontrolü `E` **ve** `A` için yapılır: `line_exists( lt_return[ type = 'E' ] ) OR line_exists( lt_return[ type = 'A' ] )`.
3. Hata varsa sınıf exception fırlatır (`mt_return` ile); fonksiyon rollback yapar.
4. Test modu: BAPI'nin testrun parametresi varsa `iv_test` ona verilir; yoksa çağıran rollback yapar.
5. Çok satırlı kayıtta önce tüm satırlar test modunda denenir, hata yoksa gerçek kayda geçilir.
6. İki adımlı BAPI'lerde (ör. `BAPI_ALM_NOTIF_CREATE` + `BAPI_ALM_NOTIF_SAVE`) her adımın return'ü ayrı ayrı eklenir ve her adımdan sonra kontrol edilir.
7. BAPI parametreleri ve tabloları kullanılmadan önce sistemde doğrulanır (`abapfs_get_object_info` / kaynak okuma).

## 4. Şablonlar

- İş sınıfı: `AbapTemplates/business-class.md`
- OData giriş fonksiyonu: `AbapTemplates/function-module.md`
- BAPI çağrı bloğu: `AbapTemplates/bapi-call.md`
- Exception sınıfı: `AbapTemplates/exception-class.md`
