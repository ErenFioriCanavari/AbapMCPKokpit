---
description: İş sınıfı exception şablonu (tek mesaj ve çoklu mesaj taşıyan)
roles: [abap-geliştirme]
applies_to: [ecc, s4]
---

# Exception Sınıfı

Ad: `Z<XX>_CX_<NESNE>` (ör. `ZPM_CX_BILDIRIM`). Hangi şablonun kullanılacağı AGENTS.md → ABAP release değerine göre seçilir.

## 7.50 ve üzeri

```abap
CLASS z<xx>_cx_<nesne> DEFINITION
  PUBLIC
  INHERITING FROM cx_static_check
  FINAL
  CREATE PUBLIC.

  PUBLIC SECTION.
    INTERFACES if_t100_message.
    INTERFACES if_t100_dyn_msg.

    DATA mt_return TYPE bapirettab READ-ONLY.

    METHODS constructor
      IMPORTING
        !textid    LIKE if_t100_message=>t100key OPTIONAL
        !previous  LIKE previous OPTIONAL
        !it_return TYPE bapirettab OPTIONAL.
ENDCLASS.


CLASS z<xx>_cx_<nesne> IMPLEMENTATION.

  METHOD constructor ##ADT_SUPPRESS_GENERATION.
    super->constructor( previous = previous ).
    mt_return = it_return.
    CLEAR me->textid.
    IF textid IS INITIAL.
      if_t100_message~t100key = if_t100_message=>default_textid.
    ELSE.
      if_t100_message~t100key = textid.
    ENDIF.
  ENDMETHOD.

ENDCLASS.
```

Kullanım:

```abap
" Tek mesaj (mt_return boş kalır, metin get_text( ) ile okunur)
RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
  MESSAGE e001(z<xx>) WITH lv_aufnr.

" Çoklu mesaj (doğrulama veya BAPI return)
RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
  EXPORTING
    it_return = lt_return.

" Yakalama — raporda
TRY.
    lo_bildirim->save( EXPORTING is_data = ls_data IMPORTING ev_qmnum = lv_qmnum ).
  CATCH z<xx>_cx_<nesne> INTO DATA(lx_error).
    IF lx_error->mt_return IS NOT INITIAL.
      MESSAGE lx_error->mt_return[ 1 ]-message TYPE 'S' DISPLAY LIKE 'E'.
    ELSE.
      MESSAGE lx_error TYPE 'S' DISPLAY LIKE 'E'.
    ENDIF.
ENDTRY.
```

Fonksiyonda yakalama `function-module.md`'dedir.

## 7.50 altı (ECC)

`if_t100_dyn_msg` ve `RAISE ... MESSAGE` yoktur. Mesajlar textid sabitleri ve `msgv1`–`msgv4` öznitelikleriyle taşınır:

```abap
CLASS z<xx>_cx_<nesne> DEFINITION
  PUBLIC
  INHERITING FROM cx_static_check
  FINAL
  CREATE PUBLIC.

  PUBLIC SECTION.
    INTERFACES if_t100_message.

    CONSTANTS:
      BEGIN OF gc_genel,
        msgid TYPE symsgid VALUE 'Z<XX>',
        msgno TYPE symsgno VALUE '001',
        attr1 TYPE scx_attrname VALUE 'MSGV1',
        attr2 TYPE scx_attrname VALUE 'MSGV2',
        attr3 TYPE scx_attrname VALUE 'MSGV3',
        attr4 TYPE scx_attrname VALUE 'MSGV4',
      END OF gc_genel.

    DATA: msgv1     TYPE symsgv READ-ONLY,
          msgv2     TYPE symsgv READ-ONLY,
          msgv3     TYPE symsgv READ-ONLY,
          msgv4     TYPE symsgv READ-ONLY,
          mt_return TYPE bapirettab READ-ONLY.

    METHODS constructor
      IMPORTING
        !textid    LIKE if_t100_message=>t100key OPTIONAL
        !previous  LIKE previous OPTIONAL
        !msgv1     TYPE symsgv OPTIONAL
        !msgv2     TYPE symsgv OPTIONAL
        !msgv3     TYPE symsgv OPTIONAL
        !msgv4     TYPE symsgv OPTIONAL
        !it_return TYPE bapirettab OPTIONAL.
ENDCLASS.


CLASS z<xx>_cx_<nesne> IMPLEMENTATION.

  METHOD constructor ##ADT_SUPPRESS_GENERATION.
    super->constructor( previous = previous ).
    me->msgv1 = msgv1.
    me->msgv2 = msgv2.
    me->msgv3 = msgv3.
    me->msgv4 = msgv4.
    mt_return = it_return.
    CLEAR me->textid.
    IF textid IS INITIAL.
      if_t100_message~t100key = gc_genel.
    ELSE.
      if_t100_message~t100key = textid.
    ENDIF.
  ENDMETHOD.

ENDCLASS.
```

Kullanım:

```abap
RAISE EXCEPTION TYPE z<xx>_cx_<nesne>
  EXPORTING
    textid = z<xx>_cx_<nesne>=>gc_genel
    msgv1  = CONV #( lv_aufnr ).
```

Her ayrı mesaj için `gc_genel` gibi ayrı bir textid sabiti eklenir.

## Not

`textid` ve `previous` SAP'nin standart imzasıdır; isimlendirme kuralına (`iv_`/`io_`) uymasalar da bulgu sayılmaz.
