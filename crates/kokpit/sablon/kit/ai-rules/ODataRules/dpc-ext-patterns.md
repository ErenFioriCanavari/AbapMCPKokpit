---
description: SEGW DPC_EXT desenleri — ince katman, deep insert, get_stream, create_stream, function import
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
min_release: 7.40
---

# DPC_EXT Desenleri

## Kurallar

1. **Katman ayrımı:** DPC_EXT'te iş mantığı olmaz. Yalnızca okuma, eşleme, giriş fonksiyonu çağrısı (`Z<XX>F_<PROJE>_<NESNE>_<İŞLEM>`), log ve dönüş (`AbapRules/bapi-usage.md`).
2. **Dallanma:** CRUD ve deep metodlarda `io_tech_request_context->get_entity_set_name( )`; stream metodlarında `get_entity_type_name( )`; function import'ta `iv_action_name`.
3. **Eşleme:** OData tipinden `Z<XX>_S_<AD>` / `Z<XX>_TT_<AD>` tiplerine `MOVE-CORRESPONDING`. Fonksiyonlar MPC tiplerini görmez.
4. **Mesaj birikimi:** fonksiyonun `et_return`'ü her zaman geçici tabloya alınır ve `APPEND LINES OF` ile ana tabloya eklenir.
5. **Hata bildirimi:** `rfc_save_log` + `iv_entity_type = iv_entity_name`. Sabit metin verilmez. E/A mesajı varsa istek hatayla sonlanır.
6. **Kendi mesajlarımız:** mesaj sınıfı (`MESSAGE e001(z<xx>) INTO`); koda gömülü metin yok.
7. **Teknik hata:** fonksiyon `EXCEPTIONS` ile dönerse `/iwbep/cx_mgw_tech_exception`.
8. **Anahtar okuma:** `it_key_tab` dış (OData) adlarla gelir (`'Qmnum'`); `io_tech_request_context->get_keys( )` / `get_source_keys( )` iç (ABAP) adlarla gelir (`'QMNUM'`). Bir metodda ikisi karıştırılmaz.
9. **Deep tipler** MPC_EXT'in PUBLIC SECTION'ında tanımlanır (`mpc-ext-patterns.md`). DPC_EXT'te yerel `TYPES` yeni kodda kullanılmaz; mevcut kod olduğu gibi kalır.
10. **Değişken adları** dallar arasında çakışmasın diye entity adıyla ayrıştırılır (`ls_<ent>_...`); `DATA` tanımları metod kapsamındadır. 4–5'ten fazla dal varsa her dal `create_deep_<ent>` gibi private metoda alınabilir (önerilir, zorunlu değil).
11. **Çok satırlı kayıt:** önce tüm satırlar `iv_test = abap_true` ile denenir, hata yoksa gerçek kayıt (`AbapTemplates/bapi-call.md`).
12. **Atomik çoklu kayıt** tek deep entity olarak tasarlanır (`segw-limits.md` §4).
13. Başarı/uyarı mesajı UI5'e taşınacaksa `error-messages.md` §5.

## Şablon — create_deep_entity dalı

```abap
      WHEN '<EntitySet>'.

        DATA: ls_<ent>_deep TYPE zcl_<proje>_mpc_ext=>ts_<ent>_deep,
              ls_<ent>      TYPE z<xx>_s_<ent>,
              lt_<alt>      TYPE z<xx>_tt_<alt>,
              lt_<ent>_ret  TYPE bapirettab.

        io_data_provider->read_entry_data( IMPORTING es_data = ls_<ent>_deep ).

        MOVE-CORRESPONDING ls_<ent>_deep       TO ls_<ent>.
        MOVE-CORRESPONDING ls_<ent>_deep-<nav> TO lt_<alt>.

        IF lt_<alt> IS INITIAL.
          MESSAGE e001(z<xx>) INTO DATA(lv_<ent>_msg).
          APPEND VALUE #( type       = sy-msgty
                          id         = sy-msgid
                          number     = sy-msgno
                          message    = lv_<ent>_msg ) TO lt_return.
        ELSE.
          CALL FUNCTION 'Z<XX>F_<PROJE>_<ENT>_SAVE'
            EXPORTING
              is_data      = ls_<ent>
              it_<alt>     = lt_<alt>
            IMPORTING
              et_return    = lt_<ent>_ret
              ev_<anahtar> = ls_<ent>-<anahtar>.

          APPEND LINES OF lt_<ent>_ret TO lt_return.
        ENDIF.

        IF lt_return IS NOT INITIAL.
          me->/iwbep/if_sb_dpc_comm_services~rfc_save_log(
            EXPORTING
              iv_entity_type = iv_entity_name
              it_return      = lt_return
              it_key_tab     = it_key_tab ).
        ENDIF.

        MOVE-CORRESPONDING ls_<ent> TO ls_<ent>_deep.
        MOVE-CORRESPONDING lt_<alt> TO ls_<ent>_deep-<nav>.
        copy_data_to_ref( EXPORTING is_data = ls_<ent>_deep CHANGING cr_data = er_deep_entity ).
```

Metodun başında `DATA lt_return TYPE bapirettab.` bir kez tanımlanır.

## Şablon — get_stream dalı

```abap
      WHEN '<Ent>Doc'.

        DATA ls_<ent>_doc TYPE z<xx>_s_<ent>_doc.

        CALL FUNCTION 'Z<XX>F_<PROJE>_<ENT>_DOC_DETAIL'
          EXPORTING
            iv_<anahtar> = CONV <tip>( it_key_tab[ name = '<Anahtar>' ]-value )
            iv_doc_id    = CONV so_entryid( it_key_tab[ name = 'DocId' ]-value )
          IMPORTING
            es_data      = ls_<ent>_doc
            et_return    = lt_return
          EXCEPTIONS
            OTHERS       = 1.
        IF sy-subrc <> 0.
          RAISE EXCEPTION TYPE /iwbep/cx_mgw_tech_exception.
        ENDIF.

        IF lt_return IS NOT INITIAL.
          me->/iwbep/if_sb_dpc_comm_services~rfc_save_log(
            EXPORTING
              iv_entity_type = iv_entity_name
              it_return      = lt_return
              it_key_tab     = it_key_tab ).
        ENDIF.

        me->set_header( VALUE #( name  = 'Content-Disposition'
                                 value = |inline; filename="{ escape( val = ls_<ent>_doc-filename format = cl_abap_format=>e_url ) }"| ) ).
        me->copy_data_to_ref(
          EXPORTING is_data = VALUE ty_s_media_resource( mime_type = ls_<ent>_doc-mimetype value = ls_<ent>_doc-objbin )
          CHANGING  cr_data = er_stream ).
```

## Şablon — create_stream dalı

```abap
      WHEN '<Ent>Doc'.

        DATA(ls_<ent>_doc) = VALUE z<xx>_s_<ent>_doc(
          <anahtar> = VALUE #( lt_keys[ name = '<ANAHTAR>' ]-value OPTIONAL ) ).

        ls_<ent>_doc-mimetype = is_media_resource-mime_type.
        ls_<ent>_doc-objbin   = is_media_resource-value.
        ls_<ent>_doc-filename = cl_http_utility=>unescape_url( iv_slug ).

        CALL FUNCTION 'Z<XX>F_<PROJE>_<ENT>_DOC_SAVE'
          EXPORTING
            is_data   = ls_<ent>_doc
          IMPORTING
            es_data   = ls_<ent>_doc
            et_return = lt_return
          EXCEPTIONS
            OTHERS    = 1.
        IF sy-subrc <> 0.
          RAISE EXCEPTION TYPE /iwbep/cx_mgw_tech_exception.
        ENDIF.

        IF lt_return IS NOT INITIAL.
          me->/iwbep/if_sb_dpc_comm_services~rfc_save_log(
            EXPORTING
              iv_entity_type = iv_entity_name
              it_return      = lt_return
              it_key_tab     = it_key_tab ).
        ENDIF.

        me->copy_data_to_ref( EXPORTING is_data = ls_<ent>_doc CHANGING cr_data = er_entity ).
```

Metodun başında:

```abap
    DATA lt_return TYPE bapirettab.
    DATA(lt_keys) = io_tech_request_context->get_source_keys( ).
```

UI5 `slug` header'ını `encodeURIComponent(dosyaAdı)` ile gönderir; `unescape_url` Türkçe karakterli dosya adlarını çözer. Mime tipi ve boyut kontrolü kayıt fonksiyonunda/iş sınıfında yapılır (`AbapRules/security.md` §10).

## Şablon — execute_action (function import)

```abap
  METHOD /iwbep/if_mgw_appl_srv_runtime~execute_action.

    DATA: lt_return TYPE bapirettab,
          lt_fi_ret TYPE bapirettab.

    CASE iv_action_name.
      WHEN '<FunctionImport>'.
        DATA(lv_<param>) = VALUE <tip>( it_parameter[ name = '<Param>' ]-value OPTIONAL ).

        CALL FUNCTION 'Z<XX>F_<PROJE>_<NESNE>_<İŞLEM>'
          EXPORTING
            iv_<param> = lv_<param>
          IMPORTING
            et_return  = lt_fi_ret
            es_data    = DATA(ls_<sonuc>).
        APPEND LINES OF lt_fi_ret TO lt_return.

        IF lt_return IS NOT INITIAL.
          me->/iwbep/if_sb_dpc_comm_services~rfc_save_log(
            EXPORTING
              iv_entity_type = iv_action_name
              it_return      = lt_return
              it_key_tab     = VALUE #( ) ).
        ENDIF.

        copy_data_to_ref( EXPORTING is_data = ls_<sonuc> CHANGING cr_data = er_data ).
    ENDCASE.

  ENDMETHOD.
```

## Okuma: get_entityset

- Filtre: `io_tech_request_context->get_filter( )->get_filter_select_options( )` → range'lere çevrilip fonksiyona verilir.
- Sayfalama: `/iwbep/cl_mgw_data_util=>paging( EXPORTING is_paging = is_paging CHANGING ct_data = et_entityset )`.
- `$inlinecount`: `es_response_context-inlinecount = lines( ... )` (sayfalamadan önce).
- Sıralama: `/iwbep/cl_mgw_data_util=>orderby( EXPORTING it_order = it_order CHANGING ct_data = et_entityset )`.
