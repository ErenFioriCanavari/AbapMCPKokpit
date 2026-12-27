---
description: Yeni ABAP raporu için boş iskelet kodu (ana program, TOP, SEL, CLD, CLI, MDL include'ları, lcl_main, cl_gui_alv_grid). Yalnızca yeni rapor yazarken okunur.
roles: [abap-geliştirme]
applies_to: [ecc, s4]
min_release: 7.40
---

# Rapor İskeleti

Kurallar ve ön bilgi toplama `AbapRules/report-standard.md` dosyasındadır; bu dosya yalnızca kod iskeletidir. Var olan raporu düzeltirken bu dosyayı okuma.

## 3. İskelet (boş şablon)

`<PROG>` yer tutucusunu program adıyla değiştir. `" TODO` olan yerleri rapora göre doldur.

### 3.1 Ana program — `<PROG>`

```abap
*&---------------------------------------------------------------------*
*& Report <PROG>
*&---------------------------------------------------------------------*
*& Açıklama  : <Rapor açıklaması>
*& Geliştirici: <GELİŞTİRİCİ>
*& Tarih     : <GG.AA.YYYY>
*&---------------------------------------------------------------------*
REPORT <prog>.

INCLUDE <prog>_top.
INCLUDE <prog>_sel.
INCLUDE <prog>_cld.
INCLUDE <prog>_cli.
INCLUDE <prog>_mdl.

INITIALIZATION.
  go_main = NEW lcl_main( ).
  go_main->initialization( ).

AT SELECTION-SCREEN.
  go_main->at_selection_screen( ).

START-OF-SELECTION.
  go_main->start_of_selection( ).
```

### 3.2 `<PROG>_TOP`

```abap
*&---------------------------------------------------------------------*
*& Include <PROG>_TOP
*&---------------------------------------------------------------------*
TABLES: sscrfields.
" TODO: SELECT-OPTIONS FOR ile kullanılan tablolar (örn. vbak, mara)
" TABLES: vbak.

* Çıktı yapısı (rapora göre: lokal tip / DDIC yapı / tablo)
TYPES: BEGIN OF ty_out,
         " TODO: alanlar
         " vbeln TYPE vbak-vbeln,
         " erdat TYPE vbak-erdat,
         " netwr TYPE vbak-netwr,
         " waerk TYPE vbak-waerk,
         cellstyle TYPE lvc_t_styl,   " editable raporda hücre bazlı stil için (gerekmezse sil)
       END OF ty_out,
       tt_out TYPE STANDARD TABLE OF ty_out WITH DEFAULT KEY.

CLASS lcl_main DEFINITION DEFERRED.
CLASS lcl_event_receiver DEFINITION DEFERRED.

DATA: go_main   TYPE REF TO lcl_main,
      gv_okcode TYPE sy-ucomm.
```

### 3.3 `<PROG>_SEL`

```abap
*&---------------------------------------------------------------------*
*& Include <PROG>_SEL
*&---------------------------------------------------------------------*
* Metinler INITIALIZATION'da text symbol'den atanır
SELECTION-SCREEN BEGIN OF BLOCK b1 WITH FRAME TITLE TEXT-b01.
  " TODO: seçim alanları
  " SELECT-OPTIONS: s_vbeln FOR vbak-vbeln,
  "                 s_erdat FOR vbak-erdat OBLIGATORY.
  " PARAMETERS:     p_vkorg TYPE vbak-vkorg OBLIGATORY.
SELECTION-SCREEN END OF BLOCK b1.
```

### 3.4 `<PROG>_CLD`

```abap
*&---------------------------------------------------------------------*
*& Include <PROG>_CLD
*&---------------------------------------------------------------------*
* ALV event'lerini yakalar, işi lcl_main'e devreder
CLASS lcl_event_receiver DEFINITION.
  PUBLIC SECTION.
    METHODS:
      handle_toolbar_set
        FOR EVENT toolbar OF cl_gui_alv_grid
        IMPORTING e_object e_interactive,
      handle_user_command
        FOR EVENT user_command OF cl_gui_alv_grid
        IMPORTING e_ucomm,
      handle_hotspot_click
        FOR EVENT hotspot_click OF cl_gui_alv_grid
        IMPORTING e_row_id e_column_id,
      handle_data_changed
        FOR EVENT data_changed OF cl_gui_alv_grid
        IMPORTING er_data_changed e_onf4 e_onf4_before e_onf4_after e_ucomm.
ENDCLASS.

* Raporun tüm iş mantığı
CLASS lcl_main DEFINITION.
  PUBLIC SECTION.
    CONSTANTS:
      mc_editable TYPE abap_bool VALUE abap_false.   " editable raporda abap_true
      " TODO: buton fonksiyon kodları
      " mc_fc_kaydet TYPE sy-ucomm VALUE 'ZKAYDET'.

    METHODS:
      initialization,
      at_selection_screen,
      start_of_selection,
      pbo_0100,
      pai_0100,
      on_toolbar
        IMPORTING io_toolbar TYPE REF TO cl_alv_event_toolbar_set,
      on_user_command
        IMPORTING iv_ucomm TYPE sy-ucomm,
      on_hotspot_click
        IMPORTING is_row    TYPE lvc_s_row
                  is_column TYPE lvc_s_col,
      on_data_changed
        IMPORTING io_changed TYPE REF TO cl_alv_changed_data_protocol.

  PRIVATE SECTION.
    DATA: mt_data   TYPE tt_out,
          mo_dock   TYPE REF TO cl_gui_docking_container,
          mo_grid   TYPE REF TO cl_gui_alv_grid,
          mo_events TYPE REF TO lcl_event_receiver.

    METHODS:
      set_selection_texts,
      check_authority
        RETURNING VALUE(rv_ok) TYPE abap_bool,
      get_data,
      show_alv,
      refresh_alv,
      set_fieldcatalog
        RETURNING VALUE(rt_fcat) TYPE lvc_t_fcat,
      set_layout
        RETURNING VALUE(rs_layout) TYPE lvc_s_layo,
      set_sort
        RETURNING VALUE(rt_sort) TYPE lvc_t_sort,
      set_exclude
        RETURNING VALUE(rt_exclude) TYPE ui_functions,
      get_selected
        RETURNING VALUE(rt_selected) TYPE tt_out,
      confirm
        IMPORTING iv_text       TYPE csequence
        RETURNING VALUE(rv_yes) TYPE abap_bool.
ENDCLASS.
```

### 3.5 `<PROG>_CLI`

```abap
*&---------------------------------------------------------------------*
*& Include <PROG>_CLI
*&---------------------------------------------------------------------*
CLASS lcl_event_receiver IMPLEMENTATION.

  METHOD handle_toolbar_set.
    go_main->on_toolbar( e_object ).
  ENDMETHOD.

  METHOD handle_user_command.
    go_main->on_user_command( e_ucomm ).
  ENDMETHOD.

  METHOD handle_hotspot_click.
    go_main->on_hotspot_click( is_row    = e_row_id
                               is_column = e_column_id ).
  ENDMETHOD.

  METHOD handle_data_changed.
    go_main->on_data_changed( er_data_changed ).
  ENDMETHOD.

ENDCLASS.


CLASS lcl_main IMPLEMENTATION.

*----------------------------------------------------------------------*
* Başlangıç
*----------------------------------------------------------------------*
  METHOD initialization.
    set_selection_texts( ).
    " TODO: varsayılan değerler
  ENDMETHOD.

  METHOD set_selection_texts.
    " TODO: her seçim alanı için
    " %_s_vbeln_%_app_%-text = TEXT-s01.
    " %_p_vkorg_%_app_%-text = TEXT-s02.
  ENDMETHOD.

  METHOD at_selection_screen.
    " TODO: seçim ekranı doğrulamaları (gerekmezse boş kalır)
  ENDMETHOD.

*----------------------------------------------------------------------*
* Ana akış: yetki -> veri -> ALV
*----------------------------------------------------------------------*
  METHOD start_of_selection.
    IF check_authority( ) = abap_false.
      MESSAGE TEXT-m02 TYPE 'S' DISPLAY LIKE 'E'.
      RETURN.
    ENDIF.

    get_data( ).

    " Salt okunur: veri yoksa ALV açılmaz. Editable: her zaman açılır.
    IF mt_data IS INITIAL AND mc_editable = abap_false.
      MESSAGE TEXT-m01 TYPE 'S' DISPLAY LIKE 'E'.
      RETURN.
    ENDIF.

    CALL SCREEN 0100.
  ENDMETHOD.

  METHOD check_authority.
    rv_ok = abap_true.
    " TODO: AUTHORITY-CHECK OBJECT '<NESNE>' ID '<ALAN>' FIELD ... ID 'ACTVT' FIELD '03'.
  ENDMETHOD.

*----------------------------------------------------------------------*
* Veri
*----------------------------------------------------------------------*
  METHOD get_data.
    CLEAR mt_data.
    " TODO: veri çekme
    "  - SELECT * yok, alanlar tek tek
    "  - LOOP içinde SELECT yok
    "  - FOR ALL ENTRIES öncesi IS NOT INITIAL
    "  - lookup için HASHED / SORTED tablo
  ENDMETHOD.

*----------------------------------------------------------------------*
* Ekran 0100
*----------------------------------------------------------------------*
  METHOD pbo_0100.
    SET PF-STATUS 'STATUS_0100'.
    SET TITLEBAR 'TITLE_0100'.
    show_alv( ).
  ENDMETHOD.

  METHOD pai_0100.
    CASE gv_okcode.
      WHEN 'BACK' OR 'EXIT' OR 'CANCEL'.
        LEAVE TO SCREEN 0.
    ENDCASE.
    CLEAR gv_okcode.
  ENDMETHOD.

*----------------------------------------------------------------------*
* ALV
*----------------------------------------------------------------------*
  METHOD show_alv.
    IF mo_grid IS BOUND.
      refresh_alv( ).
      RETURN.
    ENDIF.

    mo_dock = NEW #( repid     = sy-repid
                     dynnr     = '0100'
                     extension = cl_gui_docking_container=>ws_maximizebox ).

    mo_grid   = NEW #( i_parent = mo_dock ).
    mo_events = NEW #( ).

    SET HANDLER mo_events->handle_toolbar_set   FOR mo_grid.
    SET HANDLER mo_events->handle_user_command  FOR mo_grid.
    SET HANDLER mo_events->handle_hotspot_click FOR mo_grid.
    SET HANDLER mo_events->handle_data_changed  FOR mo_grid.

    DATA(lt_fcat)    = set_fieldcatalog( ).
    DATA(ls_layout)  = set_layout( ).
    DATA(lt_sort)    = set_sort( ).
    DATA(lt_exclude) = set_exclude( ).
    DATA(ls_variant) = VALUE disvariant( report = sy-repid ).

    mo_grid->set_table_for_first_display(
      EXPORTING
        is_layout            = ls_layout
        is_variant           = ls_variant
        i_save               = 'A'
        it_toolbar_excluding = lt_exclude
      CHANGING
        it_outtab            = mt_data
        it_fieldcatalog      = lt_fcat
        it_sort              = lt_sort
      EXCEPTIONS
        OTHERS               = 1 ).
    IF sy-subrc <> 0.
      MESSAGE ID sy-msgid TYPE 'S' NUMBER sy-msgno
        WITH sy-msgv1 sy-msgv2 sy-msgv3 sy-msgv4 DISPLAY LIKE 'E'.
      RETURN.
    ENDIF.

    IF mc_editable = abap_true.
      mo_grid->register_edit_event( cl_gui_alv_grid=>mc_evt_modified ).
      mo_grid->register_edit_event( cl_gui_alv_grid=>mc_evt_enter ).
      mo_grid->set_ready_for_input( 1 ).
    ENDIF.
  ENDMETHOD.

  METHOD refresh_alv.
    mo_grid->refresh_table_display(
      is_stable      = VALUE lvc_s_stbl( row = abap_true col = abap_true )
      i_soft_refresh = abap_true ).
  ENDMETHOD.

  METHOD set_fieldcatalog.
    CALL FUNCTION 'LVC_FIELDCATALOG_MERGE'
      EXPORTING
        i_structure_name = '<DDIC_YAPI>'   " TODO: DDIC yapı yoksa fcat'i VALUE #( ) ile elle kur
      CHANGING
        ct_fieldcat      = rt_fcat
      EXCEPTIONS
        OTHERS           = 1.

    LOOP AT rt_fcat ASSIGNING FIELD-SYMBOL(<ls_fcat>).
      CASE <ls_fcat>-fieldname.
        " TODO: alan bazlı ayarlar — WHEN OTHERS no_out YASAK
        " WHEN 'VBELN'.
        "   <ls_fcat>-hotspot = abap_true.
        " WHEN 'NETWR'.
        "   <ls_fcat>-do_sum     = abap_true.
        "   <ls_fcat>-cfieldname = 'WAERK'.
        " WHEN 'MANDT'.
        "   <ls_fcat>-no_out = abap_true.
        WHEN 'CELLSTYLE'.
          <ls_fcat>-tech = abap_true.
      ENDCASE.

      " Başlık override (text symbol)
      " <ls_fcat>-scrtext_s = <ls_fcat>-scrtext_m = <ls_fcat>-scrtext_l
      "   = <ls_fcat>-reptext = TEXT-c01.
    ENDLOOP.
  ENDMETHOD.

  METHOD set_layout.
    rs_layout = VALUE #( cwidth_opt = abap_true
                         zebra      = abap_true
                         sel_mode   = 'A'
                         grid_title = TEXT-t01
                         stylefname = 'CELLSTYLE' ).
  ENDMETHOD.

  METHOD set_sort.
    " TODO: sıralama / ara toplam
    " rt_sort = VALUE #( ( spos = 1 fieldname = 'VBELN' up = abap_true subtot = abap_true ) ).
  ENDMETHOD.

  METHOD set_exclude.
    " Salt okunur raporda satır düzenleme butonlarını kaldır
    IF mc_editable = abap_false.
      rt_exclude = VALUE #( ( cl_gui_alv_grid=>mc_fc_loc_append_row )
                            ( cl_gui_alv_grid=>mc_fc_loc_insert_row )
                            ( cl_gui_alv_grid=>mc_fc_loc_delete_row )
                            ( cl_gui_alv_grid=>mc_fc_loc_copy_row )
                            ( cl_gui_alv_grid=>mc_fc_loc_copy )
                            ( cl_gui_alv_grid=>mc_fc_loc_cut )
                            ( cl_gui_alv_grid=>mc_fc_loc_paste )
                            ( cl_gui_alv_grid=>mc_fc_loc_paste_new_row )
                            ( cl_gui_alv_grid=>mc_fc_loc_undo ) ).
    ENDIF.
  ENDMETHOD.

*----------------------------------------------------------------------*
* ALV event işlemleri
*----------------------------------------------------------------------*
  METHOD on_toolbar.
    " TODO: özel butonlar
    " APPEND VALUE #( butn_type = 3 ) TO io_toolbar->mt_toolbar.   " ayraç
    " APPEND VALUE #( function  = mc_fc_kaydet
    "                 icon      = icon_system_save
    "                 quickinfo = TEXT-b02
    "                 text      = TEXT-b02 ) TO io_toolbar->mt_toolbar.
  ENDMETHOD.

  METHOD on_user_command.
    CASE iv_ucomm.
      " TODO: buton işlemleri
      " WHEN mc_fc_kaydet.
      "   DATA(lt_selected) = get_selected( ).
      "   IF lt_selected IS INITIAL.
      "     MESSAGE TEXT-m03 TYPE 'S' DISPLAY LIKE 'W'.
      "     RETURN.
      "   ENDIF.
      "   IF confirm( TEXT-q01 ) = abap_false.
      "     RETURN.
      "   ENDIF.
      "   save_data( lt_selected ).
    ENDCASE.
    refresh_alv( ).
  ENDMETHOD.

  METHOD on_hotspot_click.
    READ TABLE mt_data ASSIGNING FIELD-SYMBOL(<ls_data>) INDEX is_row-index.
    IF sy-subrc <> 0.
      RETURN.
    ENDIF.

    CASE is_column-fieldname.
      " TODO: hotspot alanları
      " WHEN 'VBELN'.
      "   SET PARAMETER ID 'AUN' FIELD <ls_data>-vbeln.
      "   CALL TRANSACTION 'VA03' AND SKIP FIRST SCREEN.
    ENDCASE.
  ENDMETHOD.

  METHOD on_data_changed.
    " TODO: editable raporda hücre doğrulama
    " LOOP AT io_changed->mt_good_cells INTO DATA(ls_cell).
    "   io_changed->add_protocol_entry( ... ).
    " ENDLOOP.
  ENDMETHOD.

*----------------------------------------------------------------------*
* Yardımcılar
*----------------------------------------------------------------------*
  METHOD get_selected.
    mo_grid->check_changed_data( ).
    mo_grid->get_selected_rows( IMPORTING et_index_rows = DATA(lt_rows) ).

    rt_selected = VALUE #( FOR ls_row IN lt_rows
                           ( mt_data[ ls_row-index ] ) ).
  ENDMETHOD.

  METHOD confirm.
    DATA lv_answer TYPE c LENGTH 1.

    CALL FUNCTION 'POPUP_TO_CONFIRM'
      EXPORTING
        titlebar              = TEXT-q00
        text_question         = iv_text
        text_button_1         = TEXT-q98   " Evet
        text_button_2         = TEXT-q99   " Hayır
        display_cancel_button = abap_false
      IMPORTING
        answer                = lv_answer
      EXCEPTIONS
        OTHERS                = 1.

    rv_yes = xsdbool( sy-subrc = 0 AND lv_answer = '1' ).
  ENDMETHOD.

ENDCLASS.
```

### 3.6 `<PROG>_MDL`

```abap
*&---------------------------------------------------------------------*
*& Include <PROG>_MDL
*&---------------------------------------------------------------------*
* Sadece go_main çağrısı — iş mantığı yok
MODULE status_0100 OUTPUT.
  go_main->pbo_0100( ).
ENDMODULE.

MODULE user_command_0100 INPUT.
  go_main->pai_0100( ).
ENDMODULE.

MODULE exit_command_0100 INPUT.
  LEAVE TO SCREEN 0.
ENDMODULE.
```
