---
description: ECC/S4 on-prem genişletme kuralları — BAdI (klasik/yeni), CMOD/SMOD, user exit (VOFM, MV45AFZZ), enhancement point. Standart davranışı değiştirme işlerinde teknoloji seçimi ve yazım kalıbı.
roles: [mimari, abap-geliştirme, inceleme]
applies_to: [ecc, s4]
---

# Enhancement / BAdI

## 1. Teknoloji seçim sırası

Standart davranışı değiştirirken aşağıdan yukarıya değil, **soldan sağa** ilk uygun olan seçilir. Modification (standart kodu değiştirme) en son çare; kullanıcı onayı olmadan önerilmez.

| Sıra | Teknoloji | Ne zaman |
|---|---|---|
| 1 | Yeni BAdI (`GET BADI` / `CALL BADI`) | SE18'de enhancement spot'ta BAdI varsa |
| 2 | Klasik BAdI (`CL_EXITHANDLER`, SE18 eski tip) | Yalnızca yeni BAdI yoksa |
| 3 | Customer exit (SMOD/CMOD, `CUSTOMER-FUNCTION`) | BAdI yok, exit var |
| 4 | Kullanıcı exit'i (VOFM, `MV45AFZZ`, `MV45AFZB`, `RV60AFZZ`, `ZXxxxU01`) | SD gibi modüllerde standart yöntem bu |
| 5 | Explicit enhancement point / section (SE80 → Enhancement) | SAP kodu bu noktayı sunuyorsa |
| 6 | Implicit enhancement | Başka yol yoksa; kullanıcıya sorulur |
| 7 | Modification | Kullanılmaz; SSCR anahtarı ve upgrade riski gerekçesiyle kullanıcıya sorulur |

Her enhancement için PLAN'da şu satırlar yazılır: kullanılan teknoloji, nesnenin adı (BAdI/exit/spot), neden bu seçildi, devre dışı bırakma yolu.

## 2. Mevcut BAdI/exit bulma

Kod yazmadan önce:
1. Standart programda `CALL BADI`, `CL_EXITHANDLER=>GET_INSTANCE`, `CALL CUSTOMER-FUNCTION`, `ENHANCEMENT-POINT` aranır.
2. Paket/uygulama bileşeni için SE18 / SE19 / SMOD listesine bakılır.
3. Müşteri sisteminde aynı exit'te **mevcut implementasyon** var mı kontrol edilir. Yeni BAdI için çoğunlukla çoklu kullanım açıktır; klasik BAdI ve CMOD'da tek implementasyon sınırı olabilir.
4. Bulunamıyorsa tahmin edilmez; bulunanlar kullanıcıya listelenir.

## 3. Yeni BAdI — çağrı ve implementasyon

Çağrı (kendi BAdI'nı tanımlıyorsan):

```abap
DATA lo_badi TYPE REF TO zbadi_siparis_kontrol.

GET BADI lo_badi.
CALL BADI lo_badi->kontrol_et
  EXPORTING is_siparis = ls_siparis
  CHANGING  ct_mesaj   = lt_mesaj.
```

Filtreli:

```abap
GET BADI lo_badi FILTERS bukrs = lv_bukrs.
```

Implementasyon sınıfı:

```abap
CLASS zcl_im_siparis_kontrol DEFINITION PUBLIC FINAL CREATE PUBLIC.
  PUBLIC SECTION.
    INTERFACES zif_ex_siparis_kontrol.
ENDCLASS.

CLASS zcl_im_siparis_kontrol IMPLEMENTATION.
  METHOD zif_ex_siparis_kontrol~kontrol_et.
    " iş mantığı ayrı sınıfta; burada yalnızca çağrı
    NEW zcl_siparis_kontrol_service( )->calistir(
      EXPORTING is_siparis = is_siparis
      CHANGING  ct_mesaj   = ct_mesaj ).
  ENDMETHOD.
ENDCLASS.
```

Kurallar:
- Implementasyon içi **ince** tutulur: mantık ayrı sınıfa gider (test edilebilir).
- Kendi BAdI'nı tanımlıyorsan **fallback class** ver; implementasyon yokken varsayılan davranış net olsun.
- Implementasyonda `COMMIT WORK`, `MESSAGE ... TYPE 'E'` ile akışı kesme, `LEAVE PROGRAM` yasak; standart BAdI sözleşmesi neyi izin veriyorsa o kullanılır (EXPORT parametreleri, `RAISING`).
- Aktif/pasif durumu implementasyon düzeyinde yönetilir; kodun içine "çalışma anahtarı" yazılmaz.

## 4. Klasik BAdI

```abap
DATA lo_badi TYPE REF TO zif_ex_eski_badi.
CALL METHOD cl_exithandler=>get_instance
  CHANGING instance = lo_badi.
CALL METHOD lo_badi->metot
  EXPORTING ...
```
Yeni kodda çağrı yazmayız; mevcut bir klasik BAdI'ya **implementasyon** yazarız (SE19 klasik). İmplementasyon sınıfı `ZCL_IM_<ad>` adlandırması BAdI tanımından otomatik gelir; değiştirilmez.

## 5. Customer exit (CMOD/SMOD)

- Proje `Z...` adıyla CMOD'da oluşturulur, SMOD uzantısı atanır, **projenin aktif olması** gerekir (pasif proje çalışmaz — sık hata).
- Kod `ZXxxxU01` include'unda yazılır. Include içinde büyük mantık yazılmaz; `PERFORM` yerine sınıf çağrısı kullanılır.
- Ekran exit'leri (subscreen) ayrıca kontrol edilir; özel alanın kaydı için append + ekran alanı + exit üçlüsü birlikte planlanır.
- Aynı SMOD uzantısı başka bir CMOD projesine atanmışsa ikinci proje çalışmaz; önce mevcut proje araştırılır.

## 6. SD kullanıcı exit'leri (MV45AFZZ vb.)

- `MV45AFZZ`, `MV45AFZB`, `RV60AFZZ` standart programın kendi include'larıdır; SAP'nin **izin verdiği** modification noktalarıdır. Değişiklik için SSCR gerekmez ama upgrade/SPAU'da çakışabilir.
- Bu include'larda mantık yazılmaz. `FORM userexit_*` içinden **tek satır** sınıf çağrısı yapılır:

```abap
FORM userexit_save_document_prepare.
  zcl_sd_blk05=>kaydet_oncesi( ).
ENDFORM.
```
- Aynı exit'e birden çok iş eklenecekse tek bir yönlendirici sınıf (`ZCL_SD_<modül>_EXIT`) kullanılır; include'a üçüncü çağrı eklemek yerine yönlendiriciye metot eklenir.
- Değişiklik transport'u aynı include'u kullanan başka işlerle çakışabilir; eklemeden önce include'un mevcut transport kayıtları kontrol edilir (`transport-package.md`).

## 7. Enhancement point / section

- Explicit enhancement point: SE80'den enhancement implementasyonu oluşturulur; çalışma kodu yine sınıfa delege edilir.
- Implicit enhancement (prosedür başı/sonu): yalnızca BAdI/exit yoksa. Kullanıcıya bildirilir, PLAN'da gerekçesi yazılır.
- Enhancement section **replace** eder; standart davranışı kaldırır. Kullanılmadan önce kullanıcı onayı alınır.

## 8. Yapılmayacaklar

- Standart nesneyi (program, FM, sınıf) doğrudan değiştirmek.
- Enhancement içinde `COMMIT WORK`, `ROLLBACK WORK`, `CALL TRANSACTION` ile akışı kesmek (standart bunu açıkça sunmuyorsa).
- Bir enhancement içinde yeni bir custom veritabanı yazma mantığı kurmak; veritabanı işi servis sınıfında, `UPDATE TASK` / ayrı LUW ihtiyacı varsa kullanıcıya sorulur.
- Hangi exit'in çağrıldığını doğrulamadan implementasyon yazmak (debug/where-used ile kanıt gerekir).

## 9. İnceleme maddeleri

- [ ] Seçilen teknoloji §1 sırasına uygun mu, gerekçe yazılı mı
- [ ] CMOD projesi aktif mi, başka projede aynı uzantı var mı
- [ ] Include/implementasyon içinde mantık yok, yalnızca delegasyon var mı
- [ ] Fallback class (kendi BAdI'nda) tanımlı mı
- [ ] COMMIT/ROLLBACK/akış kesen komut yok mu
- [ ] Çağrı noktası kanıtlandı mı (standart kodda gerçekten çağrılıyor)
