---
description: ABAP güvenlik kuralları — yetki, dinamik SQL, kimlik bilgisi, kişisel veri
roles: [abap-geliştirme, inceleme, mimari]
applies_to: [ecc, s4]
---

# ABAP Güvenlik

1. **Yetki kontrolü**
   - Veri değiştiren her rapor, fonksiyon ve iş sınıfı metodunda yetki kontrolü bulunur (`AUTHORITY-CHECK` veya müşteriye özel yetki tablosu).
   - Okuma raporlarında `check_authority` metodu kullanılır (`report-standard.md`); yetki nesnesi bilinmiyorsa PLAN'da sorulur, cevap "yok" ise metod `abap_true` döner ve bu varsayım listelenir.
   - Yetki kontrolünden sonra `sy-subrc` kontrol edilir.
2. **Dinamik SQL**: kullanıcı girdisi dinamik `WHERE`, tablo veya alan adına giriyorsa `cl_abap_dyn_prg=>quote( )`, `escape_quotes( )`, `check_table_name_str( )`, `check_column_name( )` kullanılır.
3. **Dinamik kod**: `GENERATE SUBROUTINE POOL`, `INSERT REPORT`, `CALL 'SYSTEM'`, `CALL FUNCTION 'SXPG_*'` kullanıcı girdisiyle çalıştırılmaz; ihtiyaç varsa mimari kararıdır.
4. **Dosya**: `OPEN DATASET` yolu kullanıcı girdisinden geliyorsa `FILE_VALIDATE_NAME` ve mantıksal dosya yolu kullanılır.
5. **Kimlik bilgisi**: kod, tablo, text symbol veya yorumda şifre, token, kullanıcı/şifre çifti bulunmaz.
6. **Kişisel veri**: TC kimlik, adres, telefon, maaş, banka gibi alanlar yalnızca iş gerektiriyorsa seçilir; loglanmaz, OData'da gereksiz döndürülmez.
7. **Client**: `CLIENT SPECIFIED` / `USING CLIENT` kullanılmaz.
8. **Debug kalıntısı**: `BREAK-POINT`, `BREAK <kullanıcı>`, `WAIT UP TO` ile test kodu teslim edilmez.
9. **OData kimliği**: Backend, yazma işlemlerinde kimliği istekten gelen `Pernr` gibi bir alana güvenerek belirliyorsa bu bilinen bir sınırdır; yeni uygulamada oturum anahtarı (Z tablosunda GUID + süre, her istekte header) önerilir. Mevcut uygulamalarda bilgi olarak raporlanır.
10. **Dosya yükleme** (`create_stream`): mime tipi ve boyut kontrolü yapılır; izin verilen tipler sabit listede tutulur.
11. **Mail**: alıcı adresleri kullanıcı girdisinden geliyorsa doğrulanır; HTML gövdeye giren her değer `escape( ... format = cl_abap_format=>e_html_text )` ile kaçışlanır.
