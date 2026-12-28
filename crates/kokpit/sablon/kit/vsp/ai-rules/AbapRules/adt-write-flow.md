---
description: vsp MCP sunucusu ile yazma, oluşturma ve aktivasyon akışı
roles: [abap-geliştirme]
applies_to: [ecc, s4]
---

# ADT Yazma Akışı (vsp)

Araçların tam adı `mcp__<sunucu>__<Araç>` biçimindedir; sunucu adı AGENTS.md'deki **MCP sunucusu** satırındadır. Aşağıda kısa adlar kullanılır. Yazma yalnızca geliştirme sunucusunda yapılır.

vsp iş planını, request'i ve kod kurallarını **denetlemez**: bunlara uymak senin sorumluluğundadır. vsp'nin kendisinin reddettiği (salt okunur, paket kısıtı, sistem uyuşmazlığı) çağrı başka araçla veya başka yoldan denenmez.

## 1. İş planı (yazmadan önce, iş başında bir kez)

1. `.ai-rules/local/Overrides/kokpit.md` okunur: geliştirici adı, request kalıbı, ek ve kapalı kurallar.
2. Plan kullanıcıya `working-mode.md` biçiminde sunulur: nesne tablosu, paket, request, değişiklik özeti.
3. Kullanıcı açıkça onaylamadan yazılmaz. Ayrıca her yazma aracı Claude'un izin penceresini açar; kullanıcı reddederse dur.

Listede olmayan nesne veya başka request için plan yeniden sunulur.

## 2. Var olan nesneyi değiştirme

| Adım | Araç | Not |
|---|---|---|
| 1 | `ListTransports`, `GetTransport` | Nesne başka bir açık request'teyse planda o request kullanılır |
| 2 | `GetSource` | `include_hash: true`; sınıfta yalnızca bir metod gerekiyorsa `method` |
| 3 | `EditSource` | `object_url`, `old_string`, `new_string`, `transport`, `expected_source_hash`; `syntax_check` açık kalır |
| 4 | `GetSource` | Yalnızca değişen bölüm okunur; değişikliğin doğru yere yazıldığı kontrol edilir |
| 5 | `SyntaxCheck` | Hata varsa düzelt (en fazla 2 deneme) |
| 6 | `Activate` | Yalnızca plandaki nesneler |

`transport` her yazmada **açıkça** verilir; verilmezse sunucu kendisi request seçer. Request açılmaz, serbest bırakılmaz.

### old_string kuralları

- Tam olarak **bir** eşleşme olmalı; girinti ve boşluklar dahil (3–5 satır bağlam).
- Uzun değişikliklerde nesne tek seferde yeniden yazılmaz; ilgili bloklar ayrı ayrı değiştirilir.
- Kaynağın tamamı yalnızca yeni oluşturulan nesnede `WriteSource` ile yazılır.

## 3. Yeni nesne oluşturma

| Adım | Araç | Not |
|---|---|---|
| 1 | `SearchObject` | Aynı adda nesne yok mu? |
| 2 | `WriteSource` | `mode: "create"`, `object_type`, `name`, `description`, `package`, `source`, `transport` |
| 3 | 2. bölümdeki 5–6. adımlar | Kontrol, aktivasyon |

- `package` **her zaman açıkça** verilir. `$TMP` yalnızca kullanıcı deneme istediğinde ve planda yazılıysa.
- `description` en fazla 60 karakter.
- Oluşturma çağrıları **sırayla** yapılır; paralel çağrılmaz.
- `WriteSource` PROG, CLAS, INTF, INCL, DDLS, BDEF ve SRVD yazar. Fonksiyon grubu, fonksiyon ve DDIC nesnesi için başka araç gerekiyorsa uydurulmaz; manuel adım olarak listelenir.

## 4. Text symbol ve mesaj

- Metinler `GetTextElements` ile okunur, `SetTextElements` ile yazılır.
- Mesaj sınıfı yalnızca okunur (`GetMessages`). Yeni mesaj **manuel adımdır** (SE91): numara ve metinle listelenir.

## 5. Aktivasyon sırası

DDIC → CDS → interface → exception sınıfı → sınıf → fonksiyon grubu/fonksiyon → include → ana program → MPC_EXT → DPC_EXT.

## 6. Yapılamayanlar (manuel adım olarak listelenir)

| İş | Nerede |
|---|---|
| Dynpro (ekran 0100) ve flow logic | SE51 |
| GUI status / title | SE41 |
| Mesaj ekleme ve değiştirme | SE91 |
| SEGW proje değişikliği, generate | SEGW |
| Servis kaydı, cache temizliği | /IWFND/MAINT_SERVICE, /IWFND/CACHE_CLEANUP |

## 7. Geri alma

`GetRevisions` ile önceki sürüm bulunur, `GetRevisionSource` ile okunur ve `EditSource` ile geri yazılır. Bu da bir yazma işlemidir; nesne iş planında olmalıdır.
