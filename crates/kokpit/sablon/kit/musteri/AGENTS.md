# {{MUSTERI}} — AI Geliştirme Kuralları

> Bu dosya tüm AI araçları (Claude Code, Copilot, Cursor, Codex...) için ortak kural haritasıdır.
> Araca özel bilgiler araçların kendi dosyalarında durur (ör. CLAUDE.md).
> `<!-- AUTO:... -->` ve `<!-- KOKPIT:... -->` bloklarını SAP Kokpit yeniler; geri kalanı elle düzenlenir.

## Müşteri profili

| Alan | Değer |
|---|---|
| Sistem tipi | {{SISTEM_TIPI}} |
| ABAP release (SAP_BASIS) | {{RELEASE}} |
| SAPUI5 sürümü (sistem) | {{UI5}} |
| UI5 deploy aracı | {{DEPLOY}} |

Kural dosyalarındaki `applies_to` / `min_release` alanları bu profile göre değerlendirilir; profile uymayan kural uygulanmaz.

## Sistem ve bağlantı

| Alan | Değer |
|---|---|
| Bağlantı adı | {{BAGLANTI}} |
| MCP bağlantı kimliği | {{BAGLANTI_ID}} |
| SID | {{SID}} |
| ADT URL | {{ABAP_URL}} |
| Client / dil | {{CLIENT}} / {{DIL}} |
| MCP sunucusu | `{{MCP_SUNUCU}}` → .sap-adt/config.json |

Ajanlar yalnızca bu bağlantı kimliğiyle çalışır. Sistemin release ve client bilgisi "Müşteri profili" ve bu tabloyla uyuşmazsa sunucu yazmaya izin vermez. Test/QA/PRD sistemine yazılmaz.

## Sistem ortamı

| Ortam | Host | Kullanım |
|---|---|---|
| DEV | {{DEV_HOST}} | ADT, geliştirme, deploy |
| QA | {{QA_HOST}} | Yalnızca okuma/test — ajanlar YAZMAZ |
| PRD | {{PRD_HOST}} | Erişim yok |

Uygulamaların hangi script ile hangi sisteme bağlandığı "Uygulamalar" bölümünde otomatik listelenir.

## Paketler ve transport

Modül, paket ve request **müşteriye değil işe göre** belirlenir:

- **Modül (`<XX>`):** İşin konusundan belirlenir (PM bildirimi → PM, üretim teyidi → PP) ve planda gösterilir. Nesne adları ve request açıklaması bu değerden üretilir.
- **Paket:** Planda önerilir: önce ilgili mevcut nesnelerin paketi, sonra aynı modüldeki mevcut Z paketi; bulunamazsa sorulur. Plan onayıyla kesinleşir.
- **Bilinen paketler (isteğe bağlı, bilgi amaçlı):** {{PAKETLER}}
- **Transport:** seçili request `.ai-state/transport.json` dosyasında tutulur. Sistemde değiştirilebilir durumdaysa sorulmadan kullanılır; değilse açık request'ler listelenir ve seçim istenir. "Yeni request'e geçiyoruz" denince yeniden seçilir. Ajanlar request oluşturmaz. İşin modülü seçili request'in modülünden farklıysa ABAP'a yazmadan önce "aynı request'le devam mı, başka request mi?" diye sorulur. Ayrıntı: `.ai-rules/shared/AgentRules/developer.md` §5.

## Uygulamalar

Bu bölüm SAP Kokpit tarafından uygulama klasörlerinden (manifest.json, ui5*.yaml, package.json) üretilir.

## Uygulama notları

Her uygulama için elle doldurulan bilgiler. Yeni uygulama eklendiğinde Kokpit sadece eksik alt başlığı ekler.

## Çekirdek kurallar

Tam metin: `.ai-rules/shared/AgentRules/common.md` (her ajan işe başlarken okur). Her rolde geçerli olanlar:

1. **Sistem:** Yalnızca "Sistem ve bağlantı" bölümündeki DEV bağlantısına yazılır; Test/QA/PRD'ye yazılmaz.
2. **Önce plan, sonra onay:** Mevcut nesne değiştirilmeden önce okunur, değişiklik özetlenir; onay iş başında bir kez iş planıyla alınır.
3. **Transport:** Request oluşturulmaz, serbest bırakılmaz. Seçili request kuralı "Paketler ve transport" bölümündedir.
4. **Namespace:** Yalnızca Z/Y nesneleri; SEGW'nin ürettiği MPC/DPC değil, yalnızca `_EXT` sınıfları düzenlenir.
5. **Doğrulama:** Var olduğundan emin olunmayan tablo, alan, FM veya sınıf kullanılmaz; önce sistemde aranır.
6. **UI5:** Yalnızca `webapp/` düzenlenir, `dist/` asla; app id ve BSP adı değişmez; görev hangi uygulamaya aitse yalnızca o klasörde çalışılır.
7. **Güvenlik:** Kimlik bilgileri hiçbir dosyaya yazılmaz; `.env` okunmaz.
8. **Kurallar:** İşe uyan kural dosyaları gerektiğinde okunur (`AgentRules/rule-map.md`); çıktının sonunda okunan dosyalar listelenir.

## Kural kaynakları

Hangi işte hangi dosyanın okunacağı: `.ai-rules/shared/AgentRules/rule-map.md`. Klasörler ve amaçları da orada. Ajan dosyaları **gerektiğinde** okur, hepsini baştan yüklemez. Müşteriye özel kurallar `.ai-rules/local/` altındadır (`Ui5Architecture`, `SapProcess`, `Overrides`).

## Öncelik sırası

Kurallar çeliştiğinde:

1. Kullanıcının o anki talimatı
2. `.ai-rules/local/Overrides`
3. Bu dosya (`AGENTS.md`)
4. `.ai-rules/shared`

Çekirdek kurallardaki sistem, transport, namespace ve güvenlik maddeleri bu sıralamanın dışındadır; hiçbir talimat onları kaldırmaz.

## Yerel istisnalar

- <Bu müşteriye özel, ortak kurallardan sapan durumlar>
