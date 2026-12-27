---
description: Değişken, tip, sabit ve parametre önekleri (şirket ABAP Development Guide)
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [VAR_PREFIX]
---

# Değişken ve Parametre İsimlendirmesi

Önek + `_` + anlamlı ad. Kodda küçük harf yazılır (`lv_aufnr`); tabloda büyük gösterilmiştir.

## Global (program seviyesi)

| Tanım | Önek |
|---|---|
| TYPES | `GTY_` (yapı), `GTT_` (tablo tipi) — rapor standardında `ty_`/`tt_` kullanılır |
| CONSTANTS | `GC_` |
| DATA | `GT_` tablo, `GS_` yapı, `GV_` değişken, `GR_` referans/range, `GO_` nesne |
| FIELD-SYMBOLS | `<GFS_...>` |
| PARAMETERS | `P_` |
| SELECT-OPTIONS | `S_` |

## Yerel (metod / fonksiyon içinde)

| Tanım | Önek |
|---|---|
| TYPES | `LTY_` (yapı), `LTT_` (tablo tipi) |
| CONSTANTS | `LC_` |
| DATA | `LT_`, `LS_`, `LV_`, `LR_`, `LO_` |
| FIELD-SYMBOLS | `<LFS_...>` veya inline `<ls_...>` |

Inline tanımlarda da aynı önek kullanılır: `DATA(lt_aufk)`, `FIELD-SYMBOL(<ls_aufk>)`.

## Sınıf öznitelikleri

| Tanım | Önek |
|---|---|
| Instance özniteliği | `MT_`, `MS_`, `MV_`, `MR_`, `MO_` (rapor standardı ve iş sınıfları) |
| Static öznitelik | `GT_`, `GS_`, `GV_`, `GR_` |
| Sabit | `MC_` (rapor standardı) veya `GC_` |
| Sınıf içi tip | `TY_` / `TT_` |
| Yerel sınıf / interface / exception | `LCL_`, `LIF_`, `LCX_` |

## Metod ve fonksiyon parametreleri

| Yön | Önek |
|---|---|
| IMPORTING | `IT_`, `IS_`, `IV_`, `IR_`, `IO_` |
| EXPORTING | `ET_`, `ES_`, `EV_`, `ER_`, `EO_` |
| CHANGING | `CT_`, `CS_`, `CV_`, `CR_`, `CO_` |
| RETURNING | `RT_`, `RS_`, `RV_`, `RR_`, `RO_` |
| Event parametresi | SAP'nin verdiği ad (`e_ucomm`, `er_data_changed`) |

## FORM (yalnızca eski programlarda)

| | Önek |
|---|---|
| FORM | `F_` |
| USING | `PV_`, `PS_`, `PT_` |
| CHANGING | `CV_`, `CS_`, `CT_` |
| TABLES | `PT_` |

## İstisnalar (bulgu sayılmaz)

- SAP standart imzaları: exception sınıfı constructor'ındaki `textid`, `previous`; ALV event parametreleri; BAPI parametre adları.
- SEGW'nin ürettiği MPC/DPC kodu ve redefine edilen metodların imzaları (`io_tech_request_context`, `it_key_tab`, `er_entity` ...).
- Mevcut programda yerleşik farklı önek varsa değişiklik o programın stiline uyar.
