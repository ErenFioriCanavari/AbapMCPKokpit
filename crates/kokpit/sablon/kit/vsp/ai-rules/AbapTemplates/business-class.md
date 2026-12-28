---
description: İş mantığı sınıfı şablonu (Z<XX>_CL_<NESNE>) — doğrulama, BAPI, commit yok
roles: [abap-geliştirme]
applies_to: [ecc, s4]
min_release: 7.40
---

# İş Mantığı Sınıfı

Katman kuralları `AbapRules/bapi-usage.md`'dedir. Özet: sınıf commit/rollback yapmaz, instance metodlarla yazılır, global durum tutmaz, hatayı `Z<XX>_CX_<NESNE>` ile taşır.

```abap
*------------------------------------------------------------------------*
* Z<XX>_CL_<NESNE> — <tek cümle amaç>
* Programmer : <GELİŞTİRİCİ>
* Date       : <GG.AA.YYYY>
*------------------------------------------------------------------------*
CLASS z<xx>_cl_<nesne> DEFINITION
  PUBLIC
  FINAL
  CREATE PUBLIC.

  PUBLIC SECTION.
    METHODS save
      IMPORTING
        is_data      TYPE z<xx>_s_<nesne>
        iv_test      TYPE abap_bool DEFAULT abap_false
      EXPORTING
        ev_<anahtar> TYPE <anahtar_tipi>
        et_return    TYPE bapirettab
      RAISING
        z<xx>_cx_<nesne>.

  PRIVATE SECTION.
    CONSTANTS gc_<sabit> TYPE <tip> VALUE '<deger>'.

    METHODS validate
      IMPORTING
        is_data TYPE z<xx>_s_<nesne>
      RAISING
        z<xx>_cx_<nesne>.

    METHODS add_sy_message
      CHANGING
        ct_return TYPE bapirettab.
ENDCLASS.


CLASS z<xx>_cl_<nesne> IMPLEMENTATION.

  METHOD save.
    DATA lt_bapi_return TYPE bapirettab.

    CLEAR: ev_<anahtar>, et_return.

    validate( is_data ).

    DATA(ls_bapi_header) = VALUE <bapi_baslik_tipi>(
      <bapi_alan1> = is_data-<alan1>
      <bapi_alan2> = is_data-<alan2> ).

    CALL FUNCTION '<BAPI_ADI>'
      EXPORTING
        <parametre> = ls_bapi_header
        <testrun>   = iv_test            " BAPI'de testrun yoksa bu satır silinir
      IMPORTING
        <cikti>     = DATA(ls_bapi_export)
      TABLES
        return      = lt_bapi_return.

    IF line_exists( lt_bapi_return[ type = 'E' ] ) OR line_exists( lt_bapi_return[ type = 'A' ] ).
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = lt_bapi_return.
    ENDIF.

    et_return    = lt_bapi_return.
    ev_<anahtar> = ls_bapi_export-<anahtar_alani>.
  ENDMETHOD.


  METHOD validate.
    DATA lt_return TYPE bapirettab.

    IF is_data-<alan1> IS INITIAL.
      MESSAGE e001(z<xx>) INTO DATA(lv_dummy).
      add_sy_message( CHANGING ct_return = lt_return ).
    ENDIF.

    IF is_data-<alan2> IS INITIAL.
      MESSAGE e002(z<xx>) INTO lv_dummy.
      add_sy_message( CHANGING ct_return = lt_return ).
    ENDIF.

    IF lt_return IS NOT INITIAL.
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = lt_return.
    ENDIF.
  ENDMETHOD.


  METHOD add_sy_message.
    APPEND VALUE #( type       = sy-msgty
                    id         = sy-msgid
                    number     = sy-msgno
                    message_v1 = sy-msgv1
                    message_v2 = sy-msgv2
                    message_v3 = sy-msgv3
                    message_v4 = sy-msgv4 ) TO ct_return ASSIGNING FIELD-SYMBOL(<ls_return>).
    MESSAGE ID sy-msgid TYPE sy-msgty NUMBER sy-msgno
      WITH sy-msgv1 sy-msgv2 sy-msgv3 sy-msgv4 INTO <ls_return>-message.
  ENDMETHOD.

ENDCLASS.
```

## Kurallar

1. Her iş nesnesi için tek sınıf; işlemler metod (`save`, `get_detail`, `delete` ...).
2. Doğrulama tüm hataları toplar ve tek exception ile döner; ilk hatada durmaz.
3. Uyarı ve bilgi mesajları `et_return` ile döner; hata exception ile.
4. Commit/rollback yok (`AbapRules/bapi-usage.md` §2).
5. Sabitler `CONSTANTS` ile; sihirli değer yok.
6. Yeni iş sınıfı oluşturulduğunda ABAP Unit test include'u yazılır (`AbapRules/working-mode.md` §6).
7. İki adımlı BAPI'lerde her adımın return'ü ayrı kontrol edilir; bkz. `bapi-call.md`.
