---
description: Rapor dışı programlar, fonksiyonlar ve sınıflar için başlık yorumu
roles: [abap-geliştirme]
applies_to: [ecc, s4]
---

# Program Başlığı

Raporlar için başlık `AbapTemplates/report-skeleton.md` §3.1'dedir (Açıklama / Geliştirici / Tarih, Object ID yok). Bu şablon rapor **dışındaki** yeni programlar (`Z<XX>_P_*`, module pool) içindir.

```abap
*------------------------------------------------------------------------*
*& Report    : <PROGRAM_ADI>
*------------------------------------------------------------------------*
* Title      : <Başlık>
* Object ID  : <XX>_<NUM4>
*------------------------------------------------------------------------*
* Programmer : <GELİŞTİRİCİ>
*------------------------------------------------------------------------*
* Description: <Açıklama>
*------------------------------------------------------------------------*
**************************************************************************
```

## Sınıf ve fonksiyon

Yeni global sınıfın ve yeni fonksiyonun kaynağının başına kısa bir yorum bloğu eklenir:

```abap
*------------------------------------------------------------------------*
* <Sınıf/fonksiyon adı> — <tek cümle amaç>
* Programmer : <GELİŞTİRİCİ>
* Date       : <GG.AA.YYYY>
*------------------------------------------------------------------------*
```

## Kurallar

- Object ID PLAN aşamasında sorulur; kullanıcı vermezse `<XX>_<NUM4>` yer tutucusu bırakılmaz, satır `-` ile doldurulur ve "kontrol etmen gerekenler" listesine eklenir.
- Programmer alanı sabittir.
