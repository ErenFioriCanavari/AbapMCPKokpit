---
description: Kural haritası — hangi iş hangi kural dosyasını okutur (sap-developer okur; sap-reviewer gerekirse)
roles: [orkestrasyon, inceleme]
applies_to: [ecc, s4]
---

# Kural Haritası

## 10. Kural haritası (hangi iş → hangi dosya)

Aynı harita `get_rules` aracıyla da okunur: `work` iş türüne göre süzer, `file` kural dosyasının metnini verir, `all` sunucunun denetlediği bütün kuralları listeler. Araç bu tabloyu okur; satırlar burada değiştirilir.

| İş | Okunacak dosyalar (`.ai-rules/shared/` altında) |
|---|---|
| Karmaşık/çok tablolu/toplamalı sorgu (HANA'lı sistem; ecc 7.40 SP05+, s4, cloud) | AbapRules/cds (§7 code pushdown), sql-performance |
| Yeni RAP uygulaması/servisi (s4 ≥1909 veya cloud) | AbapRules/rap, cds; ABAP Cloud modeli seçildiyse + abap-cloud |
| **Platform kodu `cloud` (GUI'siz) — herhangi bir ABAP işi** | AbapRules/abap-cloud, rap, cds, working-mode (yalnızca PLAN→onay akışı; SEGW/rapor/Object ID/transport.json kısımları geçerli değil), adt-write-flow, unit-testing; AbapNaming/objects. `applies_to` içinde `cloud` olmayan kurallar (report-standard, bapi-usage, ODataRules, enhancement, transport-package ...) **okunmaz ve uygulanmaz** |
| Herhangi bir ABAP yazma (platform `gui`) | AbapRules/working-mode, adt-write-flow, transport-package, modern-abap, sql-performance, error-handling; AbapNaming/objects, variables |
| Rapor | + AbapRules/report-standard; yeni rapor ise + AbapTemplates/report-skeleton (var olan raporu düzeltirken iskelet okunmaz) |
| Rapor dışı program | + AbapTemplates/program-header |
| İş mantığı / BAPI | + AbapRules/bapi-usage; AbapTemplates/business-class, function-module, bapi-call, exception-class |
| Mail | + AbapTemplates/html-mail |
| Var olan nesnede değişiklik | + AbapTemplates/revision-note |
| Nesne değişen işin sonu; kullanıcı kodu arşivlemek/dokümante etmek istedi | AbapTemplates/code-doc (sap-documenter kod modu) |
| Standart davranışı değiştirme (BAdI, exit, enhancement) | + AbapRules/enhancement |
| ABAP Unit testi yazılacaksa | + AbapRules/unit-testing |
| OData backend | + ODataRules/dpc-ext-patterns, mpc-ext-patterns, error-messages, segw-limits |
| UI5 | Ui5Rules/project-structure, coding, odata-v2, i18n-messages, git |
| Metadata değişikliği | ODataRules/metadata-sync |
| Review | ReviewChecklists/abap-review veya ui5-review + security-review |
| Yetki/güvenlik içeren her iş | AbapRules/security |
| Transport / request | AbapNaming/transport-request |

## Klasörler

| Klasör (`.ai-rules/` altında) | Amaç |
|---|---|
| shared/AgentRules | Ajanların ortak çalışma kuralları (common, developer, bu harita) |
| shared/AbapRules | ABAP çalışma şekli, ADT yazma akışı, kod/SQL/güvenlik, rapor standardı, CDS/RAP |
| shared/AbapNaming | Nesne, değişken ve request isimlendirmesi |
| shared/AbapTemplates | Başlık, revizyon notu, rapor iskeleti, sınıf/FM/BAPI/exception/mail şablonları |
| shared/ODataRules | DPC_EXT/MPC_EXT desenleri, mesaj akışı, SEGW sınırları, metadata senkronu |
| shared/Ui5Rules | UI5 yapısı, kodlama, OData V2, i18n, git |
| shared/ReviewChecklists | ABAP, UI5 ve güvenlik inceleme listeleri |
| shared/tools | ui5-sync |
| local/Ui5Architecture | Müşterinin UI5 mimarisi (BaseController, userInfo, fragment) |
| local/SapProcess | Müşterinin iş süreçleri ve BAPI notları |
| local/Overrides | Ortak kurallardan sapmalar; ortak kurallara üstündür |

İşle ilgiliyse `local/` altındaki dosyalar da okunur.
