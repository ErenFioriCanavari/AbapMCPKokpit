---
description: Arşiv ve belge biçimi. Nesnenin kodu docs/nesne, yapılan iş docs/kod, notlar docs/notlar altındadır.
roles: [dokümantasyon, abap-geliştirme]
applies_to: [ecc, s4, cloud]
---

# Arşiv ve belgeler

"Arşivle", "kaydet" veya "belgele" denince yalnızca aşağıdaki yerler kullanılır. `.abap` dosyası ve `arşiv` gibi yeni bir klasör **oluşturulmaz**; SAP Kokpit'in Belgeler sekmesi yalnızca bu yerleri gösterir.

| Ne | Nereye |
|---|---|
| Nesnenin kodu | `docs/nesne/<tür>/<NESNE>.md` |
| Nesnenin önceki hâli | `docs/nesne/gecmis/<tür>/<NESNE>/<YYYYAAGG-SSDD>.md` |
| Yapılan iş | `docs/kod/<YYYY-AA-GG>_<konu>.md` |
| Not | `docs/notlar/<konu>.md` |

- `archive_objects` aracı varsa nesnenin kodu onunla arşivlenir, dosya elle yazılmaz. Yoksa aşağıdaki biçimle yazılır.
- `<tür>` şunlardan biridir: `program`, `include`, `sinif`, `interface`, `fonksiyon`, `fonksiyon-grubu`, `tablo`, `yapi`, `veri-ogesi`, `domain`, `cds`, `cds-erisim`, `cds-metadata`, `behavior`, `service`, `mesaj`.
- Sayfa varsa ve kod değiştiyse önce eski dosya `gecmis` altına kopyalanır; adındaki zaman eski sayfanın **Kayıt** satırından alınır.
- Başlıktaki tür nesnenin SAP'deki türüdür. Include her zaman `## <NESNE> (Include)` yazılır; içinde yerel sınıf olsa da "Sınıf" veya "CLASS DEFINITION" denmez. `Sınıf` yalnızca global sınıftır.
- Include tek başına arşivlenmez: ana programı ve programın diğer include'ları da arşivlenir. Include birden çok programda kullanılıyorsa hangilerinin alınacağı kullanıcıya sorulur. Standart SAP programı arşivlenmez.
- Fonksiyon modülünün başlığı grubunu da taşır: `## <MODÜL> (Fonksiyon modülü, grup <GRUP>)`.
- Kod SAP'deki aktif sürümden birebir kopyalanır; kısaltılmaz, özetlenmez.

## Nesne sayfası
Sınıfta her metot ayrı bölümdür: `## <NESNE> - <METOT> (Metot)`

````markdown
# <NESNE>

| Alan | Değer |
|---|---|
| Tür | Program |
| Paket | <PAKET> |
| Sistem | <bağlantı adı> |
| Request | <numara> |
| İş | <kısa açıklama> |
| Kayıt | <GG.AA.YYYY SS:DD> |

## <NESNE> (Program)

```abap
<kod>
```
````

## İş dosyası

```markdown
# <İşin adı>

| Alan | Değer |
|---|---|
| Modül | <PP> |
| Request | <numara> |

## Nesneler

| Nesne | Tür | Paket |
|---|---|---|
| <NESNE> | <Program> | <PAKET> |

## Yapılanlar

<ne, neden>
```
