---
description: Transport request açıklama biçimi
roles: [orkestrasyon, abap-geliştirme, ui5-deploy]
applies_to: [ecc, s4]
enforced_by: [TR_OWNER, TR_NEW]
---

# Transport Request Açıklaması

```
<XX>:<GELİŞTİRİCİ>:<GG.AA.YYYY>:<Açıklama>
```

| Parça | Değer |
|---|---|
| `<XX>` | İşin modülü (PLAN'da belirlenir; `AbapRules/transport-package.md` → Modül) |
| `<GELİŞTİRİCİ>` | SAP Kokpit → Ayarlar'daki geliştirici adı (`get_rules` → `developer`). Kalıp Kokpit → Ayarlar → Kurallar'da değiştirildiyse `get_rules` → `requestPattern` geçerlidir |
| `<GG.AA.YYYY>` | Request'in açıldığı tarih, dört haneli yıl |
| `<Açıklama>` | İşin kısa açıklaması |

Örnek: `PP:AYILMAZ:23.11.2026:Üretim teyit raporu`

## Kurallar

1. Request açıklaması en fazla **60 karakter**dir. Önekten (`PP:<GELİŞTİRİCİ>:23.11.2026:`) kalan yer açıklamanındır; 8 harfli geliştirici adında **37 karakter** kalır.
2. Ajanlar request **oluşturmaz**. Bu biçim, kullanıcıya SE09/SE10'da açması için önerilecek açıklamada ve listede geliştirici adı filtresinde kullanılır.
3. Listede açıklamasında geliştirici adı geçen request'ler gösterilir; işin modülüyle başlayanlar en üstte.
4. Açıklamanın başındaki modül, işin modülüyle karşılaştırılır; farklıysa kullanıcıya sorulur (`AgentRules/developer.md` §5 madde 4).
5. Şirket Excel standardındaki `PP\AYILMAZ\27.08.21\...` biçimi eski request'lerde görülebilir; yeni request'ler yukarıdaki biçimdedir.
