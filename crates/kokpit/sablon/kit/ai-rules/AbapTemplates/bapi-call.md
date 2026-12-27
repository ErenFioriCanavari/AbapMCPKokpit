---
description: İş sınıfı içinde BAPI çağrı blokları (tek adımlı, iki adımlı, test modu)
roles: [abap-geliştirme]
applies_to: [ecc, s4]
min_release: 7.40
---

# BAPI Çağrısı

BAPI çağrısı **iş sınıfı metodunda** yapılır; commit/rollback çağıranındır (`AbapRules/bapi-usage.md` §2).

## Tek adımlı BAPI

```abap
    DATA lt_bapi_return TYPE bapirettab.

    CALL FUNCTION '<BAPI_ADI>'
      EXPORTING
        <parametre> = ls_bapi_header
        <testrun>   = iv_test            " BAPI'de testrun yoksa bu satır silinir
      IMPORTING
        <cikti>     = DATA(ls_bapi_export)
      TABLES
        return      = lt_bapi_return.    " BAPI'ye göre TABLES veya EXPORTING; tek yapı dönüyorsa APPEND ile tabloya alınır

    IF line_exists( lt_bapi_return[ type = 'E' ] ) OR line_exists( lt_bapi_return[ type = 'A' ] ).
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = lt_bapi_return.
    ENDIF.

    APPEND LINES OF lt_bapi_return TO et_return.
```

### RETURN tek yapı olarak dönüyorsa

```abap
    DATA ls_bapi_return TYPE bapiret2.

    CALL FUNCTION '<BAPI_ADI>'
      EXPORTING
        <parametre> = ls_bapi_header
      IMPORTING
        return      = ls_bapi_return.

    IF ls_bapi_return-type CA 'EA'.
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = VALUE #( ( ls_bapi_return ) ).
    ENDIF.

    IF ls_bapi_return IS NOT INITIAL.
      APPEND ls_bapi_return TO et_return.
    ENDIF.
```

## İki adımlı BAPI (ör. bildirim: CREATE + SAVE)

```abap
    DATA: lt_create_return TYPE bapirettab,
          lt_save_return   TYPE bapirettab,
          ls_header_export TYPE bapi2080_nothdre.

    CALL FUNCTION 'BAPI_ALM_NOTIF_CREATE'
      EXPORTING
        notif_type         = is_data-qmart
        notifheader        = ls_header
      IMPORTING
        notifheader_export = ls_header_export
      TABLES
        notitem            = lt_items
        longtexts          = lt_longtexts
        return             = lt_create_return.

    IF line_exists( lt_create_return[ type = 'E' ] ) OR line_exists( lt_create_return[ type = 'A' ] ).
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = lt_create_return.
    ENDIF.
    APPEND LINES OF lt_create_return TO et_return.

    IF iv_test = abap_true.
      RETURN.                              " çağıran (fonksiyon) rollback yapar
    ENDIF.

    CALL FUNCTION 'BAPI_ALM_NOTIF_SAVE'
      EXPORTING
        number      = ls_header_export-notif_no
      IMPORTING
        notifheader = ls_header_export
      TABLES
        return      = lt_save_return.

    IF line_exists( lt_save_return[ type = 'E' ] ) OR line_exists( lt_save_return[ type = 'A' ] ).
      RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
        EXPORTING
          it_return = VALUE #( BASE lt_create_return ( LINES OF lt_save_return ) ).
    ENDIF.
    APPEND LINES OF lt_save_return TO et_return.

    ev_qmnum = ls_header_export-notif_no.
```

## Güncelleme dalı

Aynı metod hem oluşturma hem güncelleme yapıyorsa anahtar alanına göre **ayrı dallar** yazılır; oluşturma atlanıp kaydetme BAPI'si boş numarayla çağrılmaz.

```abap
    IF is_data-<anahtar> IS INITIAL.
      " oluşturma dalı
    ELSE.
      " güncelleme dalı (ör. BAPI_ALM_NOTIF_DATA_MODIFY + BAPI_ALM_NOTIF_SAVE)
    ENDIF.
```

## Çok satırlı kayıt (önce test, sonra kayıt)

Fonksiyon/rapor tarafında:

```abap
    " 1. Tüm satırları test modunda dene
    LOOP AT it_data INTO DATA(ls_row).
      TRY.
          lo_nesne->save( EXPORTING is_data = ls_row iv_test = abap_true
                          IMPORTING et_return = lt_row_return ).
        CATCH z<xx>_cx_<nesne> INTO DATA(lx_test).
          APPEND LINES OF lx_test->mt_return TO et_return.
      ENDTRY.
    ENDLOOP.
    CALL FUNCTION 'BAPI_TRANSACTION_ROLLBACK'.

    IF line_exists( et_return[ type = 'E' ] ) OR line_exists( et_return[ type = 'A' ] ).
      RETURN.
    ENDIF.

    " 2. Gerçek kayıt
    LOOP AT it_data INTO ls_row.
      TRY.
          lo_nesne->save( EXPORTING is_data = ls_row
                          IMPORTING et_return = lt_row_return ).
          APPEND LINES OF lt_row_return TO et_return.
        CATCH z<xx>_cx_<nesne> INTO DATA(lx_save).
          APPEND LINES OF lx_save->mt_return TO et_return.
          CALL FUNCTION 'BAPI_TRANSACTION_ROLLBACK'.
          RETURN.
      ENDTRY.
    ENDLOOP.
    " commit: fonksiyon şablonundaki gibi tek seferde
```
