---
description: OData giriş fonksiyonu şablonu — iş sınıfını çağırır, exception'ı et_return'e çevirir, commit/rollback yapar
roles: [abap-geliştirme]
applies_to: [ecc, s4]
min_release: 7.40
---

# OData Giriş Fonksiyonu

- Fonksiyon grubu: `Z<XX>_FG_<AÇIKLAMA>` (ör. `ZPM_FG_BKM`)
- Fonksiyon: `Z<XX>F_<PROJE>_<NESNE>_<İŞLEM>` (ör. `ZPMF_BKM_NOTIF_SAVE`)

## Kurallar

1. Tüm parametreler `VALUE( )` (RFC'ye açılabilirlik).
2. İmza: girdi `is_data` / `it_data` / `iv_<anahtar>`, `iv_test`; çıktı `et_return TYPE bapirettab`, `ev_<anahtar>` veya `es_data`.
3. Fonksiyon yalnızca aktarım yapar: sınıf çağrısı → exception'ı `et_return`'e çevirme → commit/rollback. İş kuralı yazılmaz.
4. Commit fonksiyonun içinde yapılır (`BAPI_TRANSACTION_COMMIT`, `wait = abap_true`).
5. Fonksiyon grubunun global verisi kullanılmaz.
6. Yeni fonksiyon için önce grup (`FUGR/F`), sonra fonksiyon (`FUGR/FF`, `parentName`) oluşturulur.

## Şablon — kayıt (SAVE)

```abap
FUNCTION z<xx>f_<proje>_<nesne>_save
  IMPORTING
    VALUE(is_data)      TYPE z<xx>_s_<nesne>
    VALUE(iv_test)      TYPE abap_bool DEFAULT abap_false
  EXPORTING
    VALUE(et_return)    TYPE bapirettab
    VALUE(ev_<anahtar>) TYPE <anahtar_tipi>.

  DATA ls_commit_return TYPE bapiret2.

  TRY.
      NEW z<xx>_cl_<nesne>( )->save(
        EXPORTING
          is_data      = is_data
          iv_test      = iv_test
        IMPORTING
          ev_<anahtar> = ev_<anahtar>
          et_return    = et_return ).

    CATCH z<xx>_cx_<nesne> INTO DATA(lx_error).
      IF lx_error->mt_return IS NOT INITIAL.
        APPEND LINES OF lx_error->mt_return TO et_return.
      ELSE.
        APPEND VALUE #( type    = 'E'
                        message = lx_error->get_text( ) ) TO et_return.
      ENDIF.
      CALL FUNCTION 'BAPI_TRANSACTION_ROLLBACK'.
      CLEAR ev_<anahtar>.
      RETURN.
  ENDTRY.

  IF iv_test = abap_true.
    CALL FUNCTION 'BAPI_TRANSACTION_ROLLBACK'.
    RETURN.
  ENDIF.

  CALL FUNCTION 'BAPI_TRANSACTION_COMMIT'
    EXPORTING
      wait   = abap_true
    IMPORTING
      return = ls_commit_return.
  IF ls_commit_return-type CA 'EA'.
    APPEND ls_commit_return TO et_return.
    CLEAR ev_<anahtar>.
  ENDIF.

ENDFUNCTION.
```

## Şablon — okuma (DETAIL)

```abap
FUNCTION z<xx>f_<proje>_<nesne>_detail
  IMPORTING
    VALUE(iv_<anahtar>) TYPE <anahtar_tipi>
  EXPORTING
    VALUE(es_data)      TYPE z<xx>_s_<nesne>
    VALUE(et_return)    TYPE bapirettab.

  TRY.
      es_data = NEW z<xx>_cl_<nesne>( )->get_detail( iv_<anahtar> ).
    CATCH z<xx>_cx_<nesne> INTO DATA(lx_error).
      IF lx_error->mt_return IS NOT INITIAL.
        APPEND LINES OF lx_error->mt_return TO et_return.
      ELSE.
        APPEND VALUE #( type    = 'E'
                        message = lx_error->get_text( ) ) TO et_return.
      ENDIF.
  ENDTRY.

ENDFUNCTION.
```

## Not

ADT fonksiyon imzasını `FUNCTION ... IMPORTING ...` satırında kaynak olarak gösterir; SE37'deki `*"Local Interface:` yorum bloğu ADT'de yazılmaz.
