Bu müşterinin SAP sisteminde ADT yoktur. Bağlantı SOAP-RFC iledir ve **yalnızca okur**. Başka bir kural dosyası buradakilerle çelişirse bu dosya geçerlidir.

## Araçlar
- `read_source` program ve include, `read_function` fonksiyon, `read_class` sınıf kaynağını okur; `find_objects` nesne arar (fonksiyonu bulmaz; fonksiyon `read_function` ile doğrulanır).
- `table_structure` tablo veya yapının alanlarını, `read_table` tablo içeriğini okur.
- Yazma, aktivasyon, request, sözdizimi denetimi, ATC, birim testi, debug ve sürüm karşılaştırma aracı **yoktur**. Bunları isteyen adımlar atlanır ve atlandığı söylenir; yapılmış gibi yazılmaz.
- `common.md` içindeki bağlantı ve sistem doğrulama adımı da atlanır, araçları bu sistemde yoktur. Sunucu adları `.mcp.json` dosyasındadır; sürüm "SAP sistem özellikleri" tablosundadır.

## Değişiklik nasıl verilir
1. Nesnenin güncel kaynağı değişiklikten hemen önce okunur.
2. Değişiklik "nesne + satır aralığı + yeni kod" olarak verilir. Satır numarası okunan kaynaktaki numaradır; değişecek eski satırlar da gösterilir.
3. Kullanıcı kodu kendisi yapıştırır: program ve include SE38, fonksiyon SE37, sınıf SE24. Sözdizimi denetimini (Ctrl+F2) ve aktivasyonu da kullanıcı yapar.
4. Kullanıcı "aktif ettim" dedikten sonra kaynak yeniden okunur ve verilen kodla karşılaştırılır.

## Kod
- Kod sistemin ABAP sürümüne uyar; sürüm "SAP sistem özellikleri" tablosundadır, orada yoksa kullanıcıya sorulur.
  - 7.40 öncesinde `DATA(x)`, `NEW`, `VALUE #( )`, tablo ifadesi (`itab[ ... ]`) ve Open SQL'de `@` yoktur.
  - 7.02 öncesinde string şablonu (`|...|`) ve iç içe fonksiyon çağrısı (`condense( ... )`) da yoktur.
- `LOOP`, `DO`, `WHILE` içinde `SELECT` yazılmaz; veri döngüden önce tek seferde okunur.
- `FOR ALL ENTRIES` öncesinde tablonun boş olmadığı denetlenir.
- Nesne, tablo ve alan adı sistemde doğrulanmadan kullanılmaz (`find_objects`, `table_structure`, `read_function`).

## İnceleme
Kod hazır olunca `sap-reviewer` ajanı çağrılır. Ona nesne listesi, değişen satır aralıkları, eski ve yeni kod ile sistemin ABAP sürümü verilir; değişiklik henüz SAP'de olmadığı için sistemden okuyarak bulamaz.
