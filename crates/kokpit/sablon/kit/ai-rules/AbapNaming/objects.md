---
description: Repository nesne isimlendirmesi (şirket ABAP Development Guide + kararlaştırılan sapmalar)
roles: [abap-geliştirme, mimari, inceleme]
applies_to: [ecc, s4]
enforced_by: [OBJECT_NAMING, DESCRIPTION_LEN]
---

# Nesne İsimlendirmesi

`<XX>` = modül kısaltması: AM, CO, CRM, FI, MM, EWM, WM, HR, PP, PM, QM, PS, SD, BC, XX (modüller arası). Modül müşteriye değil işe göre PLAN'da belirlenir (`AbapRules/transport-package.md` → Modül).

## Kararlaştırılan biçimler (Excel'den farklı olanlar dahil — bunlar geçerlidir)

| Nesne | Biçim | Örnek | Not |
|---|---|---|---|
| Rapor | `Z<XX>_R_<AD>` | `ZPP_R_TEYIT` | Program: `_P_`, module pool: `_M_` |
| Rapor include | `<PROG>_TOP`, `_SEL`, `_CLD`, `_CLI`, `_MDL` | `ZPP_R_TEYIT_TOP` | Rapor standardı Excel'deki `Z<XX>_I_<NUM>_<BBB>` biçiminin yerine geçer |
| İş mantığı sınıfı | `Z<XX>_CL_<AD>` | `ZPP_CL_TEYIT` | |
| Exception sınıfı | `Z<XX>_CX_<AD>` | `ZPP_CX_TEYIT` | |
| Interface | `Z<XX>_IF_<AD>` | `ZPP_IF_TEYIT` | |
| Fonksiyon grubu | `Z<XX>_FG_<AÇIKLAMA>` | `ZPP_FG_TEYIT` | Excel'deki `_G_` yerine |
| OData giriş fonksiyonu | `Z<XX>F_<PROJE>_<NESNE>_<İŞLEM>` | `ZPMF_BKM_NOTIF_SAVE` | İşlem: SAVE, DETAIL, LIST, DELETE |
| Diğer fonksiyonlar | `Z<XX>_F_<AD>` | `ZFI_F_CALC_PROCESS` | |
| SEGW projesi | `Z<XX>_<AD>` | `ZPM_BKM` | Servis: `Z<XX>_<AD>_SRV` |
| MPC / DPC | `ZCL_<PROJE>_MPC(_EXT)`, `ZCL_<PROJE>_DPC(_EXT)` | `ZCL_ZPM_BKM_DPC_EXT` | SEGW üretir; kurala tabi değil |
| CDS (temel) | `Z<XX>_I_<AD>` | `ZPP_I_TEYIT` | |
| CDS (tüketim) | `Z<XX>_C_<AD>` | `ZPP_C_TEYIT` | |
| Mesaj sınıfı | `Z<XX>` | `ZPM` | 30'dan fazla mesajlı projede `Z<XX>_<PROJE>` |

## Excel standardı (değişmeden geçerli)

| Nesne | Biçim | Örnek |
|---|---|---|
| Development ID | `Z<XX>_<AD>` | `ZSD_ABC` |
| Domain | `Z<XX>_D_<AD>` | `ZFI_D_ACCTYPE` |
| Data element | `Z<XX>_E_<AD>` | `ZFI_E_ACCTYPE` |
| Yapı | `Z<XX>_S_<AÇIKLAMA>` | `ZFI_S_ABC` |
| View | `Z<XX>_V_<AÇIKLAMA>` | `ZCO_V_ABC` |
| Tablo | `Z<XX>_T_<AÇIKLAMA>` | `ZCO_T_ABC` |
| Tablo tipi | `Z<XX>_TT_<AÇIKLAMA>` | `ZCO_TT_ABC` |
| Module pool | `SAPMZ<XX>_M_<NUM4>` | `SAPMZFI_M_0001` |
| İşlem kodu | `Z<XX><NUM3>` | `ZFI001` |
| SAP sınıfındaki metod (enhancement) | `Z<AD>` | `ZFI_CHECK_DATA` |
| Area menu | `Z<XX>_<AD>` | `ZFI_GENERALLEDGER` |
| Standart program kopyası | `ZSAP<XX>_<StandartProgramAdı>` | `ZSAPFI_TRIVAT` |
| Layout | `Z<XX>_<LY>_<AD>` (SS SAPscript, SF Smartforms, AF Adobe) | `ZSD_SF_TEKLIF` |
| Enhancement | `Z<XX>_ENH_<AD>` | `ZFI_ENH_CUSTOMER` |
| Search help | `Z<XX>_SH_<AD>` | `ZSD_SH_CUSTOMER` |
| Lock object | `Z<XX>_LO_<AD>` (SAP kuralı gereği `EZ...` önekiyle) | `EZSD_LO_CUSTOMER` |
| Smartstyle | `Z<XX>_SS_<AD>` | `ZSD_SS_TEKLIF` |
| Adobe form / interface | `Z<XX>_AF_<AD>` / `Z<XX>_AI_<AD>` | `ZSD_AF_TEKLIF` |
| Paket | `Z<XX>` | `ZPM` |
| Rol | `Z<XX>_ROLE_<AD>` | `ZPM_ROLE_BAKIM` |

## Kurallar

1. Ad uzunluk sınırları: tablo 16 (mantıksal ad için 14 önerilir), data element/domain 30, sınıf 30, fonksiyon 30, program 40, CDS 30.
2. Ad İngilizce veya Türkçe karakter içermeyen Türkçe olabilir; aynı projede tek dil kullanılır.
3. Yeni nesne adı PLAN'da önerilir, onayla kesinleşir; var olan nesnenin adı değiştirilmez.
4. Müşteride farklı bir yerleşik desen varsa (`.ai-rules/local/Overrides`) o geçerlidir.
