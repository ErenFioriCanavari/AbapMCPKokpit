---
description: SEGW'de ajanın yapabildikleri ve yapamadıkları, SEGW değişiklik listesi formatı
roles: [abap-geliştirme, mimari, orkestrasyon]
applies_to: [ecc, s4]
---

# SEGW Sınırları

## 1. Ajanın yapamadıkları (manuel adım olarak verilir)

ADT SEGW projesini (IWPR) düzenleyemez. Şunlar kullanıcıya liste olarak verilir:

- Entity type, entity set, property, association, navigation property ekleme/değiştirme
- Media işareti, function import tanımı
- "Generate Runtime Objects"
- Yeni serviste `/IWFND/MAINT_SERVICE` ile servis kaydı
- MPC_EXT değişikliğinden sonra `/IWFND/CACHE_CLEANUP` ve `/IWBEP/CACHE_CLEANUP`

Kullanıcı "SEGW tamam" dediğinde ajan DPC_EXT/MPC_EXT işine geçer.

## 2. SEGW değişiklik listesi formatı

sap-developer PLAN'da (büyük işte tasarım dokümanında) şu tabloları verir:

**Entity / property**

| Entity | Property | ABAP alanı | Edm tipi | Key | Nullable | MaxLength | Not |
|---|---|---|---|---|---|---|---|
| Notif | Qmnum | QMNUM | Edm.String | ✓ | | 12 | |
| Notif | Qmdat | QMDAT | Edm.DateTime | | ✓ | | display-format Date (MPC_EXT) |

**Entity set**

| Entity set | Entity | Creatable | Updatable | Deletable | Pageable | Addressable |
|---|---|---|---|---|---|---|

**Navigation**

| Kaynak | Hedef | Kardinalite | Navigation adı (ABAP adı) | Association |
|---|---|---|---|---|

**Function import**

| Ad | Dönüş tipi | HTTP metodu | Parametreler |
|---|---|---|---|

## 3. Ajanın yaptıkları ve kuralları

1. Yalnızca `_EXT` sınıfları düzenlenir. `ZCL_<PROJE>_MPC` ve `ZCL_<PROJE>_DPC` her generate'te üzerine yazılır.
2. Redefine: DPC_EXT kaynağına `METHODS <metod> REDEFINITION.` eklenip implementasyon yazılarak yapılır.
3. Deep insert: MPC_EXT'teki deep tipte tablo bileşen adları navigation property ABAP adıyla aynıdır (`mpc-ext-patterns.md` §5).
4. Function import: SEGW'de tanımlandıktan sonra `execute_action` içinde (`dpc-ext-patterns.md`).
5. SEGW veya MPC_EXT değiştiğinde dönüşte `metadata-değişti` bayrağı.

## 4. Atomik çoklu kayıt

Giriş fonksiyonları kendi içinde commit yaptığı için birden fazla işlemi tek `$batch` changeset'te birlikte geri almak mümkün değildir. "Ya hepsi ya hiçbiri" gereken işler tek deep entity olarak tasarlanır (Order + Checklist + Component deseni).
