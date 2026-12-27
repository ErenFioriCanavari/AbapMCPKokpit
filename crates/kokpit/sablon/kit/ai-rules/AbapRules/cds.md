---
description: CDS kuralları (tüm platformlar) — view türü seçimi (release'e göre), isimlendirme, annotation, access control, karmaşık sorguyu CDS'e taşıma (code pushdown), ABAP/OData'dan çağırma; cloud'a özgü kısıtlar ayrı bölümde.
roles: [mimari, abap-geliştirme, inceleme]
applies_to: [ecc, s4, cloud]
min_release: 7.40
---

# CDS

## 1. İsimlendirme (taslak — onay bekliyor)

Kullanıcının mevcut standardı: temel view `Z<modül>_I_<ad>`, tüketim view `Z<modül>_C_<ad>`. RAP için ek olarak:

| Tür | Önerilen ad |
|---|---|
| Temel / yeniden kullanım | `Z<modül>_I_<ad>` |
| RAP root/child (BO) view | `Z<modül>_R_<ad>` |
| Projeksiyon (tüketim) | `Z<modül>_C_<ad>` |
| Metadata extension | `Z<modül>_C_<ad>` ile aynı ad |

`R` öneki kullanıcının onayına tabidir.

## 2. View türü (release'e göre)

| Sistem | Kullanılacak tür |
|---|---|
| SAP_BASIS ≥ 7.55 (S/4HANA ≥ 2020) ve cloud | `define view entity` — eski `define view` yeni kodda yazılmaz |
| 7.40 SP05 ≤ SAP_BASIS < 7.55 (ECC on HANA, S/4 1909 ve öncesi) | DDIC tabanlı `define view` (`@AbapCatalog.sqlViewName` gerekir); view entity yoktur |
| SAP_BASIS < 7.40 SP05 veya HANA'sız | CDS kullanılamaz/kısıtlıdır; PLAN'da belirtilip kullanıcıya sorulur |

Release `AGENTS.md` profilinden / `abapfs_get_sap_system_info`'dan okunur, tahmin edilmez. Aşağıdaki örnekler view entity sözdizimidir; DDIC tabanlı view'da `define view <ad>` ve `sqlViewName` farkı dışında yapı aynıdır.

```cds
@AccessControl.authorizationCheck: #CHECK
@EndUserText.label: 'Teyit'
define root view entity ZPP_R_Teyit
  as select from zpp_teyit
  composition [0..*] of ZPP_R_TeyitKalem as _Kalem
{
  key teyit_uuid        as TeyitUUID,
      aufnr             as AufnrValue,

      @Semantics.user.createdBy: true
      created_by        as CreatedBy,
      @Semantics.systemDateTime.createdAt: true
      created_at        as CreatedAt,
      @Semantics.user.localInstanceLastChangedBy: true
      last_changed_by   as LastChangedBy,
      @Semantics.systemDateTime.localInstanceLastChangedAt: true
      local_last_changed_at as LocalLastChangedAt,
      @Semantics.systemDateTime.lastChangedAt: true
      last_changed_at   as LastChangedAt,

      _Kalem
}
```
Örnek adlar yer tutucudur; gerçek tablo/alan sistemden doğrulanır.

Child view'da `association to parent <Root> as _Root on ...` kullanılır; projeksiyonda `redirected to composition child` ile yönlendirilir.

## 3. Veri kaynağı

Ortak: kendi (Z) tablolarından seçim serbesttir; standart view değiştirilmez, genişletme `extend view` / `extend view entity` ve metadata extension ile yapılır.

- **ECC / S/4 on-premise (klasik model):** SAP tablosundan (MARA, AUFK, QALS ...) doğrudan seçim serbesttir. Standart `I_*` view'ı varsa ve release'te mevcutsa (sistemden doğrulanır) tablo yerine tercih edilir.
- **Cloud (ABAP Cloud modeli) — on-prem'de de ABAP Cloud modeli seçildiyse:** SAP verisi **yalnızca released CDS view**'lerden (`I_*`) okunur; doğrudan SAP tablosundan seçim yapılmaz (`abap-cloud.md` §2).

## 4. Annotation

- Her view: `@AccessControl.authorizationCheck`, `@EndUserText.label`.
- Para/miktar alanları: `@Semantics.amount.currencyCode` / `@Semantics.quantity.unitOfMeasure` ile birim/para alanına bağlanır.
- UI ayrıntıları (`@UI.lineItem`, `@UI.selectionField`, `@UI.facet`) mümkünse view'ın içinde değil **metadata extension**'da (`@Metadata.allowExtensions: true`) tutulur.
- Değer yardımı: `@Consumption.valueHelpDefinition`.

## 5. Erişim kontrolü

`#CHECK` kullanılan view için DCL (access control) yazılır. Yetkisiz bırakılan (`#NOT_REQUIRED`) view PLAN'da gerekçesiyle belirtilir; yetki gerektiren veri için asla kapatılmaz.

## 6. Performans ve sadelik

- Join yerine association tercih edilir; çok seviyeli aggregate/case'i tek view'a yığma, katmanlı view yaz.
- Kullanılmayan ilişki ve alan dışarı açılmaz.
- Test: CDS mantığı `cl_cds_test_environment` ile birim testi alabilir (`unit-testing.md`).

## 7. Karmaşık sorgu → CDS (code pushdown)

Çok tablolu join, toplama (`sum/count/group by`), `case`, hesaplanan alan, yıl/dönem kırılımı gibi karmaşık veri okuma ABAP döngüsünde değil CDS'te yazılır ve ABAP'tan çağrılır. Bu **platformdan bağımsızdır** (ECC on HANA 7.40 SP05+, S/4 on-prem, cloud).

| Karar | Seçim |
|---|---|
| Join/aggregate/filtre veritabanında çözülebilir | CDS view (parametreli gerekirse `with parameters`) |
| SQL ile ifade edilemeyen mantık (HANA'ya özgü) | CDS table function + AMDP (yalnızca HANA; PLAN'da gerekçe) |
| Sonuç Fiori/OData'ya da gidecek | Aynı CDS, `@OData.publish: true` (7.40+; yalnızca DDIC tabanlı) veya RAP/V4 service (`rap.md`) |

ABAP'tan çağırma: `SELECT ... FROM <cds_view>` (view entity ise entity adı, DDIC tabanlı ise CDS adı; `sqlViewName` ile değil) — parametreli view'da `FROM zxx_i_ad( p_ay = @lv_ay )`. Sonuç iç tabloya tek `SELECT` ile alınır; CDS'e taşınabilecek sorgu için ABAP'ta `LOOP` + iç `SELECT` yazılmaz (`sql-performance.md`). Yetki gerektiren veri için DCL (§5) unutulmaz. Yeni CDS bir müşteri sisteminde transport/paket kuralına tabidir (`transport-package.md`, ecc/s4).

## 8. İnceleme maddeleri

- [ ] View türü §2'ye uygun (≥7.55'te view entity; altında DDIC tabanlı + sqlViewName)
- [ ] Cloud/ABAP Cloud modelinde SAP verisi released `I_*` view'dan okunuyor (klasik modelde tablo serbest)
- [ ] `@AccessControl.authorizationCheck` ve DCL tutarlı
- [ ] Semantics annotation'ları (created/changed, tutar/para birimi) tam
- [ ] UI annotation'ları metadata extension'da
- [ ] İsimlendirme §1 ile uyumlu
- [ ] Karmaşık okuma ABAP döngüsünde değil CDS'te (§7)
