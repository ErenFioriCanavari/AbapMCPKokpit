# Genel Kurallar (tüm müşteriler)

> Bu dosya tüm müşteri klasörlerinde geçerlidir. `CLAUDE.md` içinden yüklenir.
> Kendi kurallarınızı (kod standardı, isimlendirme) buraya ekleyin. Değişiklik, yeni açılan Claude oturumlarında geçerli olur.

## SAP'de çalışma (ADT / MCP)
- Okuma, arama ve where-used serbesttir, onay gerekmez.
- Oluşturma, değiştirme, aktivasyon ve silme işlemlerinin **her birinden önce onay al**. Önce yapılacak değişikliği ve kodu göster, onaydan sonra SAP'ye yaz.
- **`sap-adt` sunucusunda** onay her işlem için değil, iş başında bir kez `set_work_plan` ile alınır (nesne listesi ve transport). Listede olmayan nesne yeni onay ister.
- **Transport:** Kendi başına TR oluşturma. Taşınabilir bir nesneyi değiştirmeden önce hangi TR'ye yazılacağını kullanıcıya sor.
- Kod yazmadan önce ilgili nesneleri, kullanım yerlerini ve sistemdeki benzer kodu oku.

## İsimlendirme
- Ön ek modüle göre değişir: `Z` + modül kodu (`ZPP_`, `ZMM_`, `ZSD_`, `ZFI_` ...). Modül belli değilse sor.
