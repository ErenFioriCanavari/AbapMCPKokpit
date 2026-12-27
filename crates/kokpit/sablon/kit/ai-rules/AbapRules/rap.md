---
description: RAP (ABAP RESTful Application Programming Model) kuralları — managed/unmanaged seçimi, BDEF iskeleti, handler/saver, EML, draft, projection, servis sunumu. S/4HANA on-premise (≥1909) ve cloud'da yeni uygulama/servis geliştirmede uygulanır.
roles: [mimari, abap-geliştirme, inceleme]
applies_to: [s4, cloud]
min_release: 7.54
---

# RAP

**Kapsam:** RAP, S/4HANA on-premise'de 1909'dan (SAP_BASIS 7.54) itibaren kullanılabilir; ECC'de yoktur (ECC'de SEGW kuralları geçerli). Cloud'da RAP zorunlu geliştirme modelidir; on-premise'de **seçimlidir** — mevcut `Z` tabloları, FM/BAPI ve klasik kodla çalışan yeni bir servis için SEGW (`ODataRules`) veya RAP'tan hangisinin seçileceği PLAN'da gerekçesiyle kullanıcıya sorulur. Özellik düzeyi release'e bağlıdır (1909'da managed/unmanaged temel; draft, `strict(2)`, V4 servis ve bazı EML özellikleri sonraki release'lerde gelir) — kullanılacak her sözdizimi sistemde doğrulanır, sürüm tahmin edilmez.

**On-premise farkları:** ABAP Cloud modeli on-prem'de zorunlu değildir (≥2022'de seçilebilir). Klasik modelde behavior pool içinde SAP tablolarından doğrudan okuma, FM/BAPI çağrısı ve klasik API kullanımı serbesttir; `abap-cloud.md` kısıtları yalnızca ABAP Cloud modeli seçildiyse uygulanır. Transport/paket kuralları `transport-package.md` ile aynıdır.

Cloud müşterilerinde SEGW/DPC_EXT yerine RAP kullanılır. Varsayılan arayüz protokolü **OData V4**'tür (Fiori Elements); OData V2 yalnızca mevcut bir UI5 uygulaması V2 gerektiriyorsa ve service binding'de V2 seçilebiliyorsa kullanılır. Bu, kullanıcının ECC'deki "varsayılan OData V2" tercihinin cloud'da farklı olduğu tek noktadır; kullanıcıya PLAN'da belirtilir.

## 1. Katmanlar (hepsi PLAN'da listelenir)

| Katman | Nesne |
|---|---|
| Veri modeli | Veritabanı tablosu → CDS root/child view entity (`cds.md`) |
| Davranış | Behavior definition (BDEF) |
| Davranış gerçekleştirme | Behavior pool (`ZBP_*`) |
| Projeksiyon | CDS projection view + projection BDEF |
| Sunum | Service definition + service binding |

## 2. Managed mı, unmanaged mı

| Durum | Seçim |
|---|---|
| Sıfırdan yeni uygulama | **managed** (varsayılan) |
| Var olan iş mantığı/FM/tablolarla çalışmak | unmanaged (veya managed + `with unmanaged save`); kullanıcıya sor |

Yeni BDEF'te `strict ( 2 );` kullanılır. Kullanıcı hareket etmediyse draft'sız başla; Fiori Elements'te düzenleme akışı istenirse `with draft;` PLAN'a açıkça yazılır (draft tablosu ve `total etag` gerektirir).

## 3. BDEF iskeleti (managed)

```
managed implementation in class zbp_zpp_r_teyit unique;
strict ( 2 );
with draft;

define behavior for ZPP_R_Teyit alias Teyit
persistent table zpp_teyit
draft table zpp_teyit_d
etag master LocalLastChangedAt
lock master
total etag LastChangedAt
authorization master ( global )
{
  field ( readonly ) TeyitUUID, CreatedBy, CreatedAt, LastChangedBy, LastChangedAt, LocalLastChangedAt;
  field ( numbering : managed ) TeyitUUID;
  field ( mandatory ) AufnrValue;

  create;
  update;
  delete;

  validation validateAufnr on save { create; field AufnrValue; }
  determination setDefaults on modify { create; }

  draft action Edit;
  draft action Activate optimized;
  draft action Discard;
  draft action Resume;
  draft determine action Prepare { validation validateAufnr; }

  mapping for zpp_teyit corresponding
  {
    TeyitUUID = teyit_uuid;
    AufnrValue = aufnr;
  }
}
```
Örnek adlar yer tutucudur; gerçek ad, alan ve tablo sistemden doğrulanır.

## 4. Behavior pool

- Handler: `lhc_<varlık>` (`INHERITING FROM cl_abap_behavior_handler`), saver: `lsc_<varlık>` (`cl_abap_behavior_saver`).
- Handler içinde **ince** kal: veriyi `READ ENTITIES ... IN LOCAL MODE` ile oku, iş mantığını yardımcı sınıfa (`Z<modül>_CL_*`) çıkar, sonucu `MODIFY ENTITIES ... IN LOCAL MODE` ile yaz.
- Anahtar olarak `%tky` kullan (`%key` değil); `%cid` her create'te doldurulur.
- Hata: `failed-<varlık>` doldur **ve** `reported-<varlık>` içine mesaj yaz; `MESSAGE ... TYPE 'E'` kullanılmaz.
- Validation = tutarlılık kontrolü (kaydetme anında), determination = hesaplanan alan. İkisi karıştırılmaz.
- `COMMIT WORK`, `ROLLBACK WORK` yazılmaz; commit RAP çerçevesindedir.

```abap
METHOD validateAufnr.
  READ ENTITIES OF zpp_r_teyit IN LOCAL MODE
    ENTITY Teyit FIELDS ( AufnrValue ) WITH CORRESPONDING #( keys )
    RESULT DATA(lt_teyit).

  LOOP AT lt_teyit INTO DATA(ls_teyit).
    IF ls_teyit-AufnrValue IS INITIAL.
      APPEND VALUE #( %tky = ls_teyit-%tky ) TO failed-teyit.
      APPEND VALUE #(
        %tky = ls_teyit-%tky
        %msg = new_message_with_text(
                 severity = if_abap_behv_message=>severity-error
                 text     = 'Sipariş numarası boş olamaz' )
        %element-AufnrValue = if_abap_behv=>mk-on ) TO reported-teyit.
    ENDIF.
  ENDLOOP.
ENDMETHOD.
```
Kullanıcıya dönen metinler kural olarak mesaj sınıfı/text symbol ile yazılır; yukarıdaki sabit metin kısalık içindir.

## 5. EML (programatik tüketim)

`READ ENTITIES`, `MODIFY ENTITIES`, `COMMIT ENTITIES` kullanılır; standart SAP iş nesnesine yalnızca **released BO interface** üzerinden erişilir (`abap-cloud.md` §2). Released olmayan BO'ya EML yazılmaz.

## 6. Servis sunumu

1. Projection BDEF: `use create; use update; use delete;` ile gerekenler dışarı açılır.
2. Service definition: hangi projeksiyon varlıkları açılacak.
3. Service binding: protokol seçilir (varsayılan **OData V4 – UI**) ve yayınlanır.
Servis binding'in yayınlanması ve UI uygulamasının bağlanması **manuel adım**dır; PLAN'a "manuel adımlar" olarak yazılır.

## 7. Yazma sırası (PLAN → UYGULA)

Tablo → CDS root/child → (draft tablosu) → BDEF → behavior pool → projection view → projection BDEF → service definition → service binding. Bağımlılık sırası bozulursa aktivasyon hatası alınır; her adımdan sonra `get_abap_diagnostics` ile kontrol edilir.

## 8. İnceleme maddeleri

- [ ] `strict ( 2 )` var, `%tky` kullanılmış, create'te `%cid` dolu
- [ ] Handler ince; iş mantığı yardımcı sınıfta
- [ ] Hata `failed` + `reported` ile döndürülmüş; `MESSAGE E`, `COMMIT`/`ROLLBACK` yok
- [ ] Validation ve determination doğru yerde
- [ ] Draft kullanılıyorsa draft tablosu ve `total etag` tanımlı
- [ ] Servis binding protokolü bilinçli seçilmiş (V4 varsayılan)
- [ ] Yalnızca released nesne/BO kullanılmış
