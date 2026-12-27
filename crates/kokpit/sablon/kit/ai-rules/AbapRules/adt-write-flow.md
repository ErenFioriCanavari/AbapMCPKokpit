---
description: sap-adt MCP sunucusu ile yazma, oluşturma ve aktivasyon akışı
roles: [abap-geliştirme]
applies_to: [ecc, s4, cloud]
enforced_by: [WORK_PLAN, TR_MATCH, PACKAGE_ALLOW, PACKAGE_REQUIRED, TMP_IN_PLAN, DESCRIPTION_LEN, SYNTAX_FIRST]
---

# ADT Yazma Akışı

Araçların tam adı `mcp__sap-adt__<araç>` biçimindedir. Aşağıda kısa adlar kullanılır. `connectionId` her zaman AGENTS.md'deki **MCP bağlantı kimliği**dir.

Sunucu her yazmada sistemi, iş planını, request'i, paketi ve kod kurallarını kendisi denetler. Reddedilen çağrı `blocked: true` ve kural koduyla döner; nedeni düzeltilir, aynı iş başka araçla veya başka yoldan denenmez.

## 1. İş planı (yazmadan önce, iş başında bir kez)

1. `get_rules` ile açık/kapalı kurallar okunur.
2. `set_work_plan` çağrılır: `connectionId`, `summary`, `transport` (request numarası), `objects` (tür, ad, paket, `create`/`change`) ve `disabledRules` (`get_rules`'un döndürdüğü kapalı kuralların tamamı; yoksa `[]`).
3. Kullanıcı planı açılan izin penceresinde onaylar. Reddederse yazma yapılmaz.

Listede olmayan nesne veya başka request için plan yeniden sunulur. Onaylı nesnelerdeki syntax, aktivasyon ve review düzeltmeleri yeni onay istemez.

## 2. Var olan nesneyi değiştirme

| Adım | Araç | Not |
|---|---|---|
| 1 | `abapfs_get_object_transport_status` | Nesne başka bir request'te kilitliyse planda o request kullanılır |
| 2 | `abapfs_get_object_source` | `version: "inactive"`; sınıfta yalnızca bir metod gerekiyorsa `onlyMethod` |
| 3 | `replace_string_in_abap_object` | `objectName` + `objectType` (ör. `CLAS/OC`, `PROG/P`, `PROG/I`; fonksiyon için `FUGR/FF` ve `parentName` = grup) veya `fileUri`; `oldString`, `newString` |
| 4 | `abapfs_batch_get_lines` | Yalnızca **değişen aralık** (±5 satır) okunur; değişikliğin doğru yere yazıldığı kontrol edilir |
| 5 | `get_abap_diagnostics` | Syntax hatası varsa düzelt (en fazla 2 deneme) |
| 6 | `abapfs_activate_object` | `action: "activate"`, `objects`: yalnızca plandaki nesneler |

Request'i sunucu plandan doldurur; `transportChoice` verilmez. Yeni request açılmaz.

### oldString kuralları

- Tam olarak **bir** eşleşme olmalı; girinti ve boşluklar dahil (3–5 satır bağlam).
- Uzun değişikliklerde nesne tek seferde yeniden yazılmaz; ilgili bloklar ayrı ayrı değiştirilir.
- Kaynağın tamamı yalnızca yeni oluşturulan nesnede `abapfs_set_object_source` ile yazılır.

## 3. Yeni nesne oluşturma

| Adım | Araç | Not |
|---|---|---|
| 1 | `abapfs_search_objects` | Aynı adda nesne yok mu? |
| 2 | `abapfs_create_object` | `objectType`, `name`, `description`, `packageName`, `connectionId` |
| 3 | `abapfs_set_object_source` | Kaynağın tamamı |
| 4 | 2. bölümdeki 5–6. adımlar | Kontrol, aktivasyon |

- `packageName` **her zaman açıkça** verilir. `$TMP` yalnızca kullanıcı deneme istediğinde ve planda yazılıysa.
- `description` en fazla 60 karakter.
- Oluşturma çağrıları **sırayla** yapılır; paralel çağrılmaz.
- Fonksiyon için önce fonksiyon grubu (`FUGR/F`), sonra fonksiyon (`FUGR/FF`, `parentName` = grup adı).
- Include için `PROG/I`; rapor include'ları ana programdan önce oluşturulur, ana program en son aktive edilir.

## 4. Text symbol ve mesaj

- `abapfs_manage_text_elements`: önce `action: "read"`, sonra `create` veya var olan id için `update` (`objectType: "PROGRAM"`, `category: "symbols"`).
- `abapfs_manage_message_class`: önce `action: "read"` ile boş numara bulunur, sonra `create` veya `update`. Mesaj sınıfı da iş planında yer alır.

## 5. Aktivasyon sırası

DDIC → CDS → interface → exception sınıfı → sınıf → fonksiyon grubu/fonksiyon → include → ana program → MPC_EXT → DPC_EXT.

Birbirine bağımlı nesneler tek `abapfs_activate_object` çağrısında birlikte verilebilir.

## 6. Yapılamayanlar (manuel adım olarak listelenir)

| İş | Nerede |
|---|---|
| Dynpro (ekran 0100) ve flow logic | SE51 |
| GUI status / title | SE41 |
| SEGW proje değişikliği, generate | SEGW |
| Servis kaydı, cache temizliği | /IWFND/MAINT_SERVICE, /IWFND/CACHE_CLEANUP |

## 7. Geri alma

`abapfs_get_version_history` ile önceki sürüm okunur ve `replace_string_in_abap_object` ile geri yazılır. Bu da bir yazma işlemidir; nesne iş planında olmalıdır.
