---
description: SEGW MPC_EXT desenleri — define, annotation yardımcıları, media entity, deep tipler
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [GENERATED_CLASS]
min_release: 7.40
---

# MPC_EXT Desenleri

## Kurallar

1. `super->define( )` her zaman `define` metodunun ilk satırıdır.
2. Annotation'lar yardımcı metodla eklenir; `define` içinde elle `create_annotation` yazılmaz:

   | Metod | Annotation | Ne zaman |
   |---|---|---|
   | `set_display_format_date` | `sap:display-format="Date"` | Saat bilgisi olmayan `Edm.DateTime` alanları |
   | `set_interval` | `sap:filter-restriction="interval"` | Smart filter'da aralıkla filtrelenen tarih/sayı |
   | `set_text` | `sap:text="<TextAlanı>"` | Kod alanının metin karşılığı |
   | `set_media_content_type` | `set_as_content_type` | Media entity'nin Mimetype alanı |

3. **Media entity:** SEGW'de "Media" işaretli her entity'nin Mimetype alanı `set_media_content_type` ile işaretlenir. DPC_EXT'te `get_stream`/`create_stream` dalı olan her entity bu listede bulunur.
4. **Zincirleme çağrı yok:** `model->get_entity_type( )->get_property( )` biçimi kullanılmaz; entity/alan adı değişirse `define` dump verir ve servisin metadata'sı hiç yüklenmez. `get_property_safe` kullanılır.
5. **Deep tipler** PUBLIC SECTION'da tanımlanır. Tablo bileşenlerinin adı SEGW'deki **navigation property'nin ABAP adıyla birebir aynıdır**; aksi halde `read_entry_data` alt tabloları sessizce boş doldurur.
6. MPC_EXT değiştikten sonra manuel adımlar: DEV'de `/IWFND/CACHE_CLEANUP` ve `/IWBEP/CACHE_CLEANUP`; `metadata-değişti` bayrağı (`metadata-sync.md`).
7. Mevcut yardımcıların imzasındaki `OPTIONAL` (ör. `co_property ... OPTIONAL`) yeni yazılan yardımcılarda kullanılmaz; parametre gelmezse metod dump verir, yani parametre zorunludur.

## Şablon — define

```abap
  METHOD define.

    super->define( ).

    "*--------------------------------------------------------------------*
    "* Media entity'ler
    "*--------------------------------------------------------------------*
    set_media_content_type( iv_entity = 'NotifDoc' ).
    set_media_content_type( iv_entity = 'OrderDoc' ).

    "*--------------------------------------------------------------------*
    "* Alan annotation'ları
    "*--------------------------------------------------------------------*
    DATA(lo_property) = get_property_safe( iv_entity = 'Notif' iv_property = 'Qmdat' ).
    IF lo_property IS BOUND.
      set_display_format_date( CHANGING co_property = lo_property ).
      set_interval( CHANGING co_property = lo_property ).
    ENDIF.

    lo_property = get_property_safe( iv_entity = 'Notif' iv_property = 'Arbpl' ).
    IF lo_property IS BOUND.
      set_text( EXPORTING iv_value = 'ArbplText' CHANGING co_property = lo_property ).
    ENDIF.

  ENDMETHOD.
```

## Şablon — PUBLIC SECTION (deep tipler)

```abap
  PUBLIC SECTION.
    TYPES:
      BEGIN OF ts_<ent>_deep.
        INCLUDE TYPE ts_<ent>.
    TYPES:
        <nav1> TYPE STANDARD TABLE OF ts_<alt1> WITH DEFAULT KEY,
        <nav2> TYPE STANDARD TABLE OF ts_<alt2> WITH DEFAULT KEY,
      END OF ts_<ent>_deep.

    METHODS define REDEFINITION.
```

`ts_<ent>` ve `ts_<alt>` tipleri SEGW'nin ürettiği MPC sınıfından miras gelir.

## Şablon — yardımcı metodlar (PRIVATE SECTION)

```abap
  PRIVATE SECTION.
    METHODS get_property_safe
      IMPORTING
        iv_entity          TYPE string
        iv_property        TYPE string
      RETURNING
        VALUE(ro_property) TYPE REF TO /iwbep/if_mgw_odata_property
      RAISING
        /iwbep/cx_mgw_med_exception.

    METHODS set_media_content_type
      IMPORTING
        iv_entity   TYPE string
        iv_property TYPE string DEFAULT 'Mimetype'
      RAISING
        /iwbep/cx_mgw_med_exception.

    METHODS set_display_format_date
      CHANGING
        co_property TYPE REF TO /iwbep/if_mgw_odata_property.

    METHODS set_interval
      CHANGING
        co_property TYPE REF TO /iwbep/if_mgw_odata_property.

    METHODS set_text
      IMPORTING
        iv_value    TYPE string
      CHANGING
        co_property TYPE REF TO /iwbep/if_mgw_odata_property.
```

```abap
  METHOD get_property_safe.
    DATA(lo_entity) = model->get_entity_type( iv_entity_name = CONV #( iv_entity ) ).
    IF lo_entity IS BOUND.
      ro_property = lo_entity->get_property( iv_property_name = CONV #( iv_property ) ).
    ENDIF.
  ENDMETHOD.

  METHOD set_media_content_type.
    DATA(lo_property) = get_property_safe( iv_entity = iv_entity iv_property = iv_property ).
    IF lo_property IS BOUND.
      lo_property->set_as_content_type( ).
    ENDIF.
  ENDMETHOD.

  METHOD set_display_format_date.
    DATA(lo_annotation) = co_property->/iwbep/if_mgw_odata_annotatabl~create_annotation(
                            /iwbep/if_mgw_med_odata_types=>gc_sap_namespace ).
    lo_annotation->add( iv_key = 'display-format' iv_value = 'Date' ).
  ENDMETHOD.

  METHOD set_interval.
    DATA(lo_annotation) = co_property->/iwbep/if_mgw_odata_annotatabl~create_annotation(
                            /iwbep/if_mgw_med_odata_types=>gc_sap_namespace ).
    lo_annotation->add( iv_key = 'filter-restriction' iv_value = 'interval' ).
  ENDMETHOD.

  METHOD set_text.
    DATA(lo_annotation) = co_property->/iwbep/if_mgw_odata_annotatabl~create_annotation(
                            /iwbep/if_mgw_med_odata_types=>gc_sap_namespace ).
    lo_annotation->add( iv_key = 'text' iv_value = iv_value ).
  ENDMETHOD.
```

Bu yardımcılar MPC_EXT'te zaten varsa (farklı imzayla) mevcut olanlar kullanılır; yalnızca eksik olan eklenir.
