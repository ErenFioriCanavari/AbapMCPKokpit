@AGENTS.md

# Claude Code'a özel

> Ortak kurallar ve kural haritası `AGENTS.md` dosyasındadır. Bu dosya yalnızca Claude Code'a özgü bilgileri içerir.

## Ajan ve rol eşleşmesi

| Ajan (.claude/agents → ortak klasör) | AGENTS.md rolü | Model |
|---|---|---|
| sap-developer (ana ajan) | orkestrasyon, mimari, abap-geliştirme, ui5-geliştirme | opus |
| sap-explorer | hata-ayıklama | sonnet |
| sap-reviewer | inceleme | sonnet |
| sap-documenter | dokümantasyon | haiku |

| Skill (.claude/skills → ortak klasör) | AGENTS.md rolü | Model | Çağrı |
|---|---|---|---|
| deploy | ui5-deploy | sonnet | `/deploy <uygulama>` veya "deploy et" |
| app-sync | ui5-senkron | haiku | yalnızca `/app-sync <uygulama>` |

SAP'ye yazan tek ajan sap-developer'dır; alt ajanlar salt okunur veya dar kapsamlıdır.

## Ortak ajan kuralları

Her ajan işe başlamadan önce `.ai-rules/shared/AgentRules/common.md` dosyasını okur: sistem doğrulama, mutlak yasaklar, doğrulama/dürüstlük, hata sınırı, dönüş formatı, iletişim. sap-developer ayrıca `developer.md` (profil doldurma, onay kapısı, transport, çalışma alanı, git) ve gerektiğinde `rule-map.md` (kural haritası) okur.

## MCP

- Sunucu: `sap-adt` (sistemleri `.sap-adt/config.json`; şifre Windows kasasından gelir, dosyada yoktur)
- Araçlar: `mcp__sap-adt__*`
- Sistem, iş planı, request, paket ve kod kurallarını sunucu denetler. Reddedilen çağrı `blocked: true` ve kural koduyla döner; başka yoldan denenmez.

## Sistem doğrulama

Oturumdaki ilk SAP işinden önce:

1. `abapfs_get_connected_systems` → sistem kapalıysa veya sunucu yanıt vermiyorsa DUR.
2. `abapfs_get_sap_system_info` → release ve client okunur; AGENTS.md ile uyuşmazlığı sunucu bildirir.

## Onay kapısı

1. sap-developer önce PLAN yapar (sisteme yazma yok) ve planı tek özette sunar: nesneler, text symbol/mesajlar, SEGW listesi, kullanılacak request (`.ai-state/transport.json`), manuel adımlar.
2. `get_rules` ile kapalı kurallar okunur, `set_work_plan` çağrılır; kullanıcı izin penceresinde bir kez onaylar.
3. UYGULA: `.ai-rules/shared/AbapRules/adt-write-flow.md` akışı. Planda olmayan nesne yeni onay ister.

## Araçlar

- `node .ai-rules/shared/tools/ui5-sync.mjs fetch|diff|apply|metadata|info <uygulama>` — sistemden çekme (`app-sync` skill'i), metadata güncelleme, deploy doğrulama (`deploy` skill'i)
- `.ai-state/` — seçili request, geçici indirmeler, tek yedek
