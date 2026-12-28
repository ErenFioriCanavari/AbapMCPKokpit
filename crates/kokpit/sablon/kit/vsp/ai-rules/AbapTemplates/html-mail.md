---
description: HTML mail gönderen program/metod şablonu (cl_bcs, dağıtım listesi, uzun metin, GOS ekleri)
roles: [abap-geliştirme]
applies_to: [ecc, s4]
min_release: 7.40
---

# HTML Mail Programı Şablonu

> `<...>` ile işaretli yerleri doldurun. Kullanılmayan bölümleri silin.

---

## 1. Genel Bilgiler

| Alan | Değer |
|------|-------|
| Program / FM / Metod | `<NESNE_ADI>` |
| Modül | `<PM / PP / QM / SD / MM>` |
| Tetikleyici | `<user-exit / BAdI / event / rapor>` |
| Ana nesne | `<VIQMEL / AUFK / VBAK ...>` |
| Anahtar alan | `<QMNUM / AUFNR / VBELN ...>` |
| Açıklama | `<Mailin amacı>` |

---

## 2. Alıcılar

| Alan | Değer |
|------|-------|
| Customizing tablosu | `<ZXX_T_MAIL_...>` |
| Anahtar alan | `<QMART / AUART ...>` |
| Dağıtım listesi alanı | `<OBJNAM>` |
| Sabit alıcı (varsa) | `<mail@firma.com.tr>` |
| Gönderen | `<sy-uname / noreply@firma.com.tr>` |

---

## 3. Mail Konusu

```
<FORMAT>   örn: { anahtar } - <Başlık metni> - { kullanıcı }
```

| Alan | Değer |
|------|-------|
| Önem | `<1 Yüksek / 5 Normal / 9 Düşük>` |

---

## 4. Mail Gövdesi

| Sıra | Etiket | Değer (alan) | Kaynak tablo | Koşul |
|------|--------|--------------|--------------|-------|
| 1 | `<Etiket>` | `<ALAN>` | `<TABLO>` | `<WHERE>` |
| 2 | `<Etiket>` | `<ALAN>` | `<TABLO>` | `<WHERE>` |
| 3 | `<Etiket>` | `<ALAN>` | `<TABLO>` | `<WHERE>` |
| 4 | `<Etiket>` | `<ALAN>` | `<TABLO>` | `<WHERE>` |
| 5 | `<Etiket>` | `<ALAN>` | `<TABLO>` | `<WHERE>` |

### Uzun Metin (varsa)

| Alan | Değer |
|------|-------|
| TDID | `<LTQM>` |
| TDOBJECT | `<QMEL>` |
| TDNAME | `<anahtar>` |

---

## 5. Ekler (varsa)

| Alan | Değer |
|------|-------|
| BOR nesnesi (TYPEID_A) | `<BUS2078 / BUS2007 ...>` |
| Ek adı formatı | `<OBJ_DESCR><sayaç>.<OBJ_TYPE>` |

---

## 6. ABAP Şablonu

```abap
  DATA: lo_mime_helper TYPE REF TO cl_gbt_multirelated_service,
        lo_bcs         TYPE REF TO cl_bcs,
        lo_doc_bcs     TYPE REF TO cl_document_bcs,
        lo_recipient   TYPE REF TO if_recipient_bcs,
        lt_soli        TYPE TABLE OF soli,
        ls_soli        TYPE soli,
        lt_receivers   TYPE TABLE OF sodlienti1,
        lv_dlname      TYPE soobjinfi1-obj_name,
        lv_subject     TYPE so_obj_des.

  DATA: BEGIN OF ls_mail_address,
          smtp_addr TYPE adr6-smtp_addr,
        END OF ls_mail_address,
        lt_mail_address LIKE TABLE OF ls_mail_address.

*&---------------------------------------------------------------------*
*& 1. Ana veri
*&---------------------------------------------------------------------*
  SELECT SINGLE <ANAHTAR>, <ALAN1>, <ALAN2> FROM <TABLO>
    INTO @DATA(ls_main)
    WHERE <ANAHTAR> EQ @<iv_anahtar>.
  CHECK sy-subrc EQ 0.

*&---------------------------------------------------------------------*
*& 2. Alıcılar (dağıtım listesi)
*&---------------------------------------------------------------------*
  SELECT objnam FROM <ZXX_T_MAIL_TABLO> INTO TABLE @DATA(lt_mail_cust)
    WHERE <ALAN> EQ @ls_main-<ALAN>.

  LOOP AT lt_mail_cust INTO DATA(ls_mail_cust).
    CLEAR lt_receivers.
    lv_dlname = ls_mail_cust-objnam.

    CALL FUNCTION 'SO_DLI_READ_API1'
      EXPORTING
        dli_name    = lv_dlname
        shared_dli  = abap_true
      TABLES
        dli_entries = lt_receivers
      EXCEPTIONS
        OTHERS      = 1.
    CHECK sy-subrc EQ 0.

    LOOP AT lt_receivers INTO DATA(ls_receiver) WHERE member_adr IS NOT INITIAL.
      ls_mail_address-smtp_addr = to_lower( ls_receiver-member_adr ).
      APPEND ls_mail_address TO lt_mail_address.
    ENDLOOP.
  ENDLOOP.

  SORT lt_mail_address BY smtp_addr.
  DELETE ADJACENT DUPLICATES FROM lt_mail_address COMPARING smtp_addr.
  CHECK lt_mail_address IS NOT INITIAL.

*&---------------------------------------------------------------------*
*& 3. Gövde verileri
*&---------------------------------------------------------------------*
  SELECT SINGLE <ALAN> FROM <TABLO> INTO @DATA(lv_deger1)
    WHERE <KOSUL>.

  SELECT SINGLE <ALAN> FROM <TABLO> INTO @DATA(lv_deger2)
    WHERE <KOSUL>.

*&---------------------------------------------------------------------*
*& 4. HTML gövde
*&---------------------------------------------------------------------*
  DEFINE add_html_field.
    ls_soli-line = |<p><b>{ &1 }</b>: { escape( val = CONV string( &2 ) format = cl_abap_format=>e_html_text ) }</p>|.
    APPEND ls_soli TO lt_soli.
  END-OF-DEFINITION.

  ls_soli-line = '<!DOCTYPE html>'.
  APPEND ls_soli TO lt_soli.
  ls_soli-line = '<HTML><head><meta charset="utf-8"></head><BODY>'.
  APPEND ls_soli TO lt_soli.

  add_html_field '<Etiket 1>' lv_deger1.
  add_html_field '<Etiket 2>' lv_deger2.

*--- Uzun metin (varsa) ---------------------------------------------*
  DATA lt_lines TYPE TABLE OF tline.

  CALL FUNCTION 'READ_TEXT'
    EXPORTING
      id       = '<TDID>'
      language = sy-langu
      name     = CONV tdobname( <iv_anahtar> )
      object   = '<TDOBJECT>'
    TABLES
      lines    = lt_lines
    EXCEPTIONS
      OTHERS   = 1.

  IF sy-subrc EQ 0.
    ls_soli-line = '<p><b><Uzun Metin Etiketi></b>:</p>'.
    APPEND ls_soli TO lt_soli.
    LOOP AT lt_lines INTO DATA(ls_line).
      ls_soli-line = |{ escape( val = CONV string( ls_line-tdline ) format = cl_abap_format=>e_html_text ) }<br>|.
      APPEND ls_soli TO lt_soli.
    ENDLOOP.
  ENDIF.

  ls_soli-line = '</BODY></HTML>'.
  APPEND ls_soli TO lt_soli.

*&---------------------------------------------------------------------*
*& 5. Doküman
*&---------------------------------------------------------------------*
  lv_subject = |<KONU FORMATI>|.

  CREATE OBJECT lo_mime_helper.
  lo_mime_helper->set_main_html( content     = lt_soli
                                 description = lv_subject ).

  lo_doc_bcs = cl_document_bcs=>create_from_multirelated(
                 i_subject          = lv_subject
                 i_importance       = '<5>'
                 i_multirel_service = lo_mime_helper ).

*&---------------------------------------------------------------------*
*& 6. GOS ekleri (varsa)
*&---------------------------------------------------------------------*
  DATA: lt_contents_hex TYPE TABLE OF solix,
        lv_document_id  TYPE sofolenti1-doc_id,
        lv_contents_bin TYPE xstring,
        ls_doc_data     TYPE sofolenti1,
        lv_sayac        TYPE i.

  SELECT instid_b FROM srgbtbrel
    INTO TABLE @DATA(lt_srgbtbrel)
    WHERE reltype  EQ 'ATTA'
      AND typeid_a EQ '<BOR_NESNESI>'
      AND catid_a  EQ 'BO'
      AND instid_a EQ @<iv_anahtar>.          " sıfırlı (internal) format

  LOOP AT lt_srgbtbrel INTO DATA(ls_srgbtbrel).
    CLEAR lt_contents_hex.
    lv_document_id = ls_srgbtbrel-instid_b.

    CALL FUNCTION 'SO_DOCUMENT_READ_API1'
      EXPORTING
        document_id   = lv_document_id
      IMPORTING
        document_data = ls_doc_data
      TABLES
        contents_hex  = lt_contents_hex
      EXCEPTIONS
        OTHERS        = 1.
    CHECK sy-subrc EQ 0.

    CALL FUNCTION 'SCMS_BINARY_TO_XSTRING'
      EXPORTING
        input_length = CONV i( ls_doc_data-doc_size )
      IMPORTING
        buffer       = lv_contents_bin
      TABLES
        binary_tab   = lt_contents_hex
      EXCEPTIONS
        OTHERS       = 1.
    CHECK sy-subrc EQ 0.

    lv_sayac += 1.
    DATA(lv_att_name) = |{ ls_doc_data-obj_descr }{ lv_sayac }.{ ls_doc_data-obj_type }|.

    lo_doc_bcs->add_attachment(
      i_attachment_type    = ls_doc_data-obj_type
      i_attachment_size    = CONV #( xstrlen( lv_contents_bin ) )
      i_attachment_subject = CONV #( lv_att_name )
      i_attachment_header  = VALUE #( ( line = lv_att_name ) )
      i_att_content_hex    = cl_bcs_convert=>xstring_to_solix( lv_contents_bin ) ).
  ENDLOOP.

*&---------------------------------------------------------------------*
*& 7. Gönderim
*&---------------------------------------------------------------------*
  TRY.
      lo_bcs = cl_bcs=>create_persistent( ).
      lo_bcs->set_document( lo_doc_bcs ).

*      lo_bcs->set_sender( cl_cam_address_bcs=>create_internet_address( '<noreply@firma.com.tr>' ) ).

      LOOP AT lt_mail_address INTO ls_mail_address.
        lo_recipient = cl_cam_address_bcs=>create_internet_address( ls_mail_address-smtp_addr ).
        lo_bcs->add_recipient( lo_recipient ).
      ENDLOOP.

      lo_bcs->set_status_attributes( i_requested_status = 'N' ).
      lo_bcs->send( ).
      COMMIT WORK.

    CATCH cx_bcs INTO DATA(lx_bcs).
      ROLLBACK WORK.
      MESSAGE lx_bcs->get_text( ) TYPE 'S' DISPLAY LIKE 'E'.
  ENDTRY.
```

---

## 7. Notlar

- **User exit / BAdI / enhancement içinden tetikleniyorsa** 6. bölümün 7. adımındaki `COMMIT WORK` ve `ROLLBACK WORK` satırları **silinir**; commit'i çağıran standart işlem yapar (`AbapRules/bapi-usage.md` §2). sap-developer bunu tetikleyici tipine göre otomatik uygular ve planda belirtir.
- Rapor veya bağımsız program içinden gönderiliyorsa `COMMIT WORK` kalır.
- Alıcı adresleri dağıtım listesinden gelir; kullanıcı girdisinden adres alınıyorsa doğrulanır (`AbapRules/security.md` §11).
- HTML'e giren her değer `escape( ... format = cl_abap_format=>e_html_text )` ile kaçışlanır (makro bunu yapar).
- `ls_mail_address` yapısı ve `add_html_field` makrosu şablonun bilinçli parçasıdır; modernleştirilmez.
- `<Notlar / özel durumlar>`
