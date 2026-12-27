---
description: Paket seçimi ve transport request kullanımı (ABAP yazma ve UI5 deploy)
roles: [abap-geliştirme, ui5-deploy, orkestrasyon]
applies_to: [ecc, s4]
enforced_by: [PACKAGE_ALLOW, PACKAGE_REQUIRED, TMP_IN_PLAN, TR_NEW, TR_MATCH]
---

# Paket ve Transport

## Modül

Geliştirici tüm modüllere destek verir; modül müşteriye değil **işe** bağlıdır.

1. İşin modülü (`<XX>`) PLAN'da işin konusundan belirlenir (PM bildirimi → PM, üretim teyidi → PP, satış siparişi → SD).
2. Var olan nesnede değişiklik yapılıyorsa modül o nesnenin adından alınır (`ZPMF_...` → PM).
3. İş birden fazla modüle eşit uyuyorsa sorulur.
4. Modül; yeni nesne adlarında (`AbapNaming/objects.md`) ve önerilecek request açıklamasında (`AbapNaming/transport-request.md`) kullanılır.

## Paket

1. Var olan nesnenin paketi değiştirilmez.
2. Yeni nesnenin paketi PLAN'da şu sırayla önerilir:
   1. Aynı işteki ilgili mevcut nesnelerin paketi (değişen DPC_EXT, fonksiyon grubu, iş sınıfı) — `abapfs_get_object_info`
   2. Aynı modülde var olan Z paketi (`abapfs_search_objects` ile `Z<XX>*` paketleri; AGENTS.md'deki "Bilinen paketler" listesi varsa ona da bakılır)
   3. Bulunamazsa kullanıcıya sorulur
3. Paket planın nesne tablosunda gösterilir; plan onayıyla kesinleşir.
4. `$TMP` yalnızca kullanıcı "deneme / prototip" dediğinde kullanılır; bu durumda transport sorulmaz.
5. Yeni paket oluşturulmaz; gerekiyorsa kullanıcıdan istenir.

## Transport

Kural `AgentRules/developer.md` §5'tedir. Özet:

| Durum | Davranış |
|---|---|
| `.ai-state/transport.json` var ve request değiştirilebilir | Sorulmadan kullanılır |
| Dosya yok veya request kapanmış/serbest bırakılmış | Açık request listesi gösterilir, kullanıcı seçer, sap-developer dosyaya yazar |
| Kullanıcı "yeni request'e geçiyoruz" dedi | Yeniden seçim |
| İşin modülü request'in modülünden farklı (`PP:...` request, PM işi) | Yazmadan önce sorulur: aynı request'le devam mı, başka request mi? |
| Nesne başka request'te kilitli | O request kullanılır, kullanıcı bilgilendirilir, dosya değişmez |
| Hiç açık request yok | Kullanıcıdan SE09/SE10'da açması istenir |

### Kontrol çağrıları

```json
{ "action": "get_transport_details", "transportNumber": "S4DK900123", "connectionId": "<id>" }
{ "action": "get_user_transports", "connectionId": "<id>" }
```

### Liste gösterimi

```
| # | Request | Açıklama | Sahibi |
|---|---|---|---|
| 1 | S4DK900123 | PP:<geliştirici>:23.11.2026:Teyit raporu | <geliştirici> |
```

Sunucu, açıklamasında geliştirici adınız (`get_rules` → `developer`) geçen request'leri döndürür.

## Deploy

UI5 deploy aynı request kuralını kullanır (`deploy` skill'i). `ui5-deploy.yaml` içindeki `transport` değeri **kullanılmaz**; request her zaman `.ai-state/transport.json`'dan gelir ve komut satırında verilir.
