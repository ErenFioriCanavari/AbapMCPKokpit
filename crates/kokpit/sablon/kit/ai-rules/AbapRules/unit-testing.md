---
description: ABAP Unit kuralları — test sınıfı iskeleti, test double, TEST-SEAM, release'e bağlı özellikler. Yeni/değişen Z sınıf, FM sarmalayıcı ve iş mantığı yazarken uygulanır.
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [UNIT_AFTER_CHANGE]
---

# ABAP Unit

## 1. Ne zaman test yazılır

Test yazma kararı `working-mode.md` §6'dadır: yalnızca kullanıcı istediğinde veya yeni bir iş mantığı sınıfı (`Z<XX>_CL_*`) oluşturulduğunda. Bu dosya, test yazılacağı zaman **nasıl** yazılacağını belirler.

| Durum | Karar |
|---|---|
| Yeni global sınıf içinde iş mantığı (hesap, karar, dönüşüm) | Test yazılır (working-mode §6) |
| Mevcut sınıfa mantık ekleme / bug fix | Kullanıcı istemedikçe yazılmaz; istenirse yalnızca değişen mantığa |
| Rapor (lcl_main), ALV event, ekran akışı | Test zorunlu değil; mantık ayrı sınıfa çıkarılabiliyorsa o sınıf test edilir |
| DPC_EXT metodu | Mantık `ZCL_..._SERVICE` gibi ayrı sınıftaysa onu test et, DPC_EXT'i değil |
| Salt veri okuma / tek SELECT | Test yazılmaz |

Yeni iş mantığı sınıfı için PLAN'a test maddesi eklenir.

## 2. Release kontrolü (zorunlu ilk adım)

Test yazmadan önce müşteri sisteminin release'i `abapfs_get_sap_system_info` ile doğrulanır. Aşağıdaki özellikler release'e bağlıdır; desteklenmiyorsa kullanılmaz.

| Özellik | Gereken |
|---|---|
| `FOR TESTING`, `setup`, `teardown`, `class_setup`, `cl_abap_unit_assert` | Tüm ECC 6.0 (7.0x+) |
| `TEST-SEAM` / `TEST-INJECTION` | NW 7.50+ (EHP8 dahil değil olabilir — doğrula) |
| `cl_osql_test_environment` | NW 7.51+ |
| `cl_cds_test_environment` | NW 7.51+ ve CDS kullanılıyorsa |
| Inline declaration, `NEW`, `VALUE` | NW 7.40 SP08+ |

Release doğrulanamıyorsa 7.40 öncesi söz dizimi (DATA bildirimi, CREATE OBJECT) kullanılır ve kullanıcıya bildirilir.

## 3. İskelet

```abap
CLASS ltc_hesap DEFINITION FINAL FOR TESTING
  DURATION SHORT RISK LEVEL HARMLESS.

  PRIVATE SECTION.
    DATA mo_cut TYPE REF TO zcl_hesap.

    METHODS setup.
    METHODS toplam_pozitif   FOR TESTING.
    METHODS toplam_bos_liste FOR TESTING.
ENDCLASS.

CLASS ltc_hesap IMPLEMENTATION.
  METHOD setup.
    mo_cut = NEW #( ).
  ENDMETHOD.

  METHOD toplam_pozitif.
    DATA(lv_act) = mo_cut->toplam( VALUE #( ( 10 ) ( 5 ) ) ).
    cl_abap_unit_assert=>assert_equals(
      act = lv_act
      exp = 15
      msg = 'Toplam yanlış' ).
  ENDMETHOD.

  METHOD toplam_bos_liste.
    cl_abap_unit_assert=>assert_equals(
      act = mo_cut->toplam( VALUE #( ) )
      exp = 0
      msg = 'Boş listede 0 beklenir' ).
  ENDMETHOD.
ENDCLASS.
```

Kurallar:
- Test sınıfı, test edilen global sınıfın **Local Test Classes** include'unda (`CCAU`) durur. Ayrı Z sınıfı açılmaz.
- Sınıf adı `ltc_`, test double adı `ltd_`.
- Metot adı davranışı anlatır (`toplam_bos_liste`), `test1` gibi isim yasak.
- Her test tek davranışı doğrular. Aynı testte birden çok senaryo yok.
- `msg` her assert'te doldurulur.
- `RISK LEVEL HARMLESS`: test veritabanına yazmıyorsa. Yazıyorsa test double'a geçilir; gerçek tabloya yazan test yazılmaz.

## 4. Bağımlılık izolasyonu

Veritabanı, FM çağrısı, BAPI ve `sy-uname` gibi sistem bağımlılıkları test içinde gerçek çalışmaz.

**Önce tasarım** — yeni kodda bağımlılık interface üzerinden constructor ile verilir:

```abap
INTERFACE zif_malzeme_okuyucu PUBLIC.
  METHODS oku IMPORTING iv_matnr TYPE matnr
              RETURNING VALUE(rs_mara) TYPE mara.
ENDINTERFACE.

CLASS zcl_hesap DEFINITION PUBLIC FINAL CREATE PUBLIC.
  PUBLIC SECTION.
    METHODS constructor IMPORTING io_okuyucu TYPE REF TO zif_malzeme_okuyucu.
  PRIVATE SECTION.
    DATA mo_okuyucu TYPE REF TO zif_malzeme_okuyucu.
ENDCLASS.
```

Testte:

```abap
CLASS ltd_okuyucu DEFINITION FINAL FOR TESTING.
  PUBLIC SECTION.
    INTERFACES zif_malzeme_okuyucu.
ENDCLASS.

CLASS ltd_okuyucu IMPLEMENTATION.
  METHOD zif_malzeme_okuyucu~oku.
    rs_mara = VALUE #( matnr = iv_matnr meins = 'ADT' ).
  ENDMETHOD.
ENDCLASS.
```

**Mevcut (legacy) kod** — yapıyı değiştirmek istenmiyorsa `TEST-SEAM` (7.50+):

```abap
TEST-SEAM veri_oku.
  SELECT SINGLE * FROM mara INTO @DATA(ls_mara) WHERE matnr = @iv_matnr.
END-TEST-SEAM.
```
```abap
" test sınıfında
TEST-INJECTION veri_oku.
  ls_mara = VALUE #( matnr = '000000000000000001' meins = 'ADT' ).
END-TEST-INJECTION.
```
`TEST-SEAM` üretim kodunu kirletir; yeni kodda tercih edilmez, yalnızca refactor yapılamayan yerde kullanılır.

## 5. Test verisi

- Sabit test verisi `VALUE #( )` ile test içinde kurulur; gerçek müşteri/malzeme numarasına bağımlı olunmaz.
- `SELECT` ile gerçek tablodan veri çeken test yazılmaz (sistemler arası taşındığında kırılır).
- Zaman bağımlı mantıkta tarih parametre olarak verilir (`sy-datum` testin içinde okunmaz).

## 6. Çalıştırma ve kanıt

- Test include'u `abapfs_create_test_include` ile açılır; sınıf aktive edildikten sonra `abapfs_run_unit_tests` ile çalıştırılır.
- Sonuç raporda "X test, Y geçti, Z kaldı" olarak verilir. Çalıştırılamadıysa nedeni yazılır; "test edildi" denmez.

## 7. İnceleme maddeleri

- [ ] Yeni iş mantığı sınıfında (`Z<XX>_CL_*`) test var mı
- [ ] Test adları davranış anlatıyor mu
- [ ] Testler gerçek DB'ye yazıyor veya okuyor mu (olmamalı)
- [ ] Release'e bağlı özellik (TEST-SEAM, OSQL env.) hedef sistemde var mı
- [ ] Assert'lerde `msg` dolu mu
