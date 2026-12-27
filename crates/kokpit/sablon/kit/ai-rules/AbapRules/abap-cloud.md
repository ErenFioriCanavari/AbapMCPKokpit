---
description: GUI'siz S/4HANA Public Cloud (ABAP Cloud) geliştirme kuralları — izinli API'ler, yasak ifadeler, klasikten karşılıklar, wrapper kalıbı, released API doğrulama. Platform kodu cloud olan müşterilerde her ABAP işinde uygulanır.
roles: [mimari, abap-geliştirme, inceleme]
applies_to: [cloud]
---

# ABAP Cloud (Public Cloud)

Bu dosya `AGENTS.md` içinde `Platform kodu: cloud` yazan müşteriler içindir. S/4HANA on-premise/private (≥2022) müşteride yalnızca kullanıcı **ABAP Cloud modelini bilerek seçerse** uygulanır; seçilmediyse klasik kurallar geçerlidir. `applies_to: [ecc, s4]` yazan kurallar (SEGW, klasik rapor, BAdI/CMOD, BAPI, FM katmanı) bu müşteride **uygulanmaz**.

## 1. Temel ilke

Public Cloud'da ABAP Cloud geliştirme modeli zorunludur: yalnızca **released** (yayınlanmış, stabilite sözleşmeli) SAP nesneleri kullanılır. Released olmayan bir nesne kullanılırsa sözdizimi hatası alınır; çözüm "başka yoldan erişmek" değil, released alternatifi bulmaktır.

- Geliştirme ortamı yalnızca ADT'dir; SAP GUI / SE80 yoktur.
- Release'e bağlı ayrıntılar (hangi API released, hangi BDL özelliği var) müşterinin sisteminden doğrulanır; hafızadan yazılmaz.

## 2. İzinli / yasak

| Yasak (ABAP Cloud'da) | Karşılığı |
|---|---|
| SAP tablosuna doğrudan `SELECT` (ör. `MARA`) | Released CDS view (`I_Product`, `I_BusinessPartner` ...) |
| Klasik dynpro, selection screen, `WRITE`, ALV (`CL_GUI_*`), klasik rapor | RAP + Fiori Elements / UI5; test çıktısı için `IF_OO_ADT_CLASSRUN` |
| `CALL TRANSACTION`, `SUBMIT` | RAP action; arka plan işi için application job |
| `AUTHORITY-CHECK` | `CL_ABAP_AUTHORIZATION` (veya RAP authorization master) |
| `sy-uname`, `sy-datum`, `sy-uzeit` | `cl_abap_context_info=>get_user_technical_name( )`, `get_system_date( )`, `get_system_time( )` |
| `BAPI_*`, released olmayan FM/sınıf | Released API veya released RAP BO (EML) |
| Klasik BAdI, user exit, CMOD, implicit enhancement, modification | Yalnızca released BAdI ve key user extensibility |
| `EXEC SQL`, native SQL | ABAP SQL veya AMDP |
| `MESSAGE` ile akış | RAP `reported` / `failed` |
| Include programları, function group'ta global durum | Global sınıf |

Bir nesnenin released olup olmadığı: ADT'de "Released Objects" araması (`api:` öneki) veya `I_APISTATEOFREPOSITORYOBJECT` ile doğrulanır. Doğrulanmamış nesne kullanılmaz.

## 3. Released olmayan bir şeye ihtiyaç varsa

Sırayla:
1. Released bir CDS view / sınıf / RAP BO interface'i var mı ara (ADT, SAP Business Accelerator Hub).
2. Key user extensibility (özel alan, özel mantık) ile çözülebiliyor mu bak.
3. Hiçbiri yoksa **dur ve kullanıcıya sor**. Public Cloud'da klasik ABAP için wrapper kurmak çoğunlukla mümkün değildir (wrapper yalnızca klasik ABAP geliştirmeye izin veren sistemlerde — Private Edition/on-prem — yazılır). "Var olmayan bir API'yi varmış gibi" yazmak yasaktır.
4. Alternatif: dış sistem (side-by-side) çözümü; bu bir mimari karardır, kullanıcı onayıyla.

## 4. Sık kullanılan released sınıflar

| İhtiyaç | Sınıf |
|---|---|
| Konsol çıktısı (test) | `IF_OO_ADT_CLASSRUN` |
| UUID | `CL_SYSTEM_UUID` |
| Tarih/saat, kullanıcı | `CL_ABAP_CONTEXT_INFO` |
| JSON | `/UI2/CL_JSON`, `XCO_CP_JSON` |
| HTTP çağrısı | `CL_WEB_HTTP_CLIENT_MANAGER`, `CL_HTTP_DESTINATION_PROVIDER` |
| Mail | `CL_BCS_MAIL_MESSAGE` |
| Uygulama günlüğü | `CL_BALI_LOG` |
| Birim test | `CL_ABAP_UNIT_ASSERT`, `CL_OSQL_TEST_ENVIRONMENT`, `CL_CDS_TEST_ENVIRONMENT` |

Listede olması, müşterinin sisteminde released olduğunu garanti etmez; kullanmadan önce §2'deki doğrulamayı yap.

## 5. Yazım kuralları

- Dil sürümü "ABAP for Cloud Development"; yeni nesne bu sürümle oluşturulur.
- Modern sözdizimi zorunlu gibi düşünülür (`NEW`, `VALUE`, inline bildirim, `@` ana değişkenleri). Eski sözdizimi çoğu zaman zaten derlenmez.
- İş mantığı global sınıflarda; RAP handler içinde ince tutulur, ortak mantık yardımcı sınıfa çıkar (`rap.md`).
- İsimlendirme: sınıflar `Z<modül>_CL_<ad>` (kullanıcının mevcut standardı). CDS ve RAP adları için `cds.md` §1.

## 6. Test

ABAP Unit kullanılır. Cloud'da `cl_osql_test_environment` ve `cl_cds_test_environment` released olduğu için veritabanı/CDS bağımlılığı bu ortamlarla izole edilir (`unit-testing.md` kavramları geçerli; release tablosu kontrolü gerekmez).

## 7. Taşıma ve dağıtım

Transport, yazılım bileşeni ve dağıtım akışı Public Cloud'a özgüdür (gCTS / Manage Software Components) ve `transport-package.md` ile `developer.md` §5'teki ECC akışı **bu müşteri için doğrulanmadan kullanılmaz**. Kullanıcıdan müşterinin akışı alınır ve `Overrides` altına yazılır.

## 8. İnceleme maddeleri

- [ ] Released olmayan nesne kullanımı yok (doğrulandı mı)
- [ ] SAP tablosuna doğrudan SELECT yok
- [ ] Klasik rapor / dynpro / ALV nesnesi yok
- [ ] `sy-uname` / `sy-datum` yerine `cl_abap_context_info` kullanılmış
- [ ] `AUTHORITY-CHECK` yerine released karşılığı kullanılmış
- [ ] Wrapper/çözüm gerektiren durum kullanıcıya soruldu, uydurma API yok
