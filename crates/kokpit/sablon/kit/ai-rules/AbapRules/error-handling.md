---
description: ABAP hata yönetimi — sy-subrc, exception sınıfları, mesaj taşıma, OData'da yasak kullanım
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [EMPTY_CATCH]
---

# Hata Yönetimi

1. `SELECT SINGLE`, `READ TABLE`, `ASSIGN`, `CALL FUNCTION ... EXCEPTIONS`, `AUTHORITY-CHECK` sonrasında `sy-subrc` kontrol edilir.
2. `CALL FUNCTION` her zaman `EXCEPTIONS OTHERS = 1` (veya tanımlı exception'lar) ile çağrılır; aksi halde istisna dump'a dönüşür.
3. **İş sınıfında** hata exception ile taşınır: `Z<XX>_CX_<NESNE>` (`AbapTemplates/exception-class.md`).
   - Tek mesaj: `RAISE EXCEPTION TYPE z<xx>_cx_<nesne> MESSAGE e001(z<xx>) WITH lv_deger.` (7.50+)
   - Birden çok mesaj (doğrulama, BAPI return): `RAISE EXCEPTION TYPE z<xx>_cx_<nesne> EXPORTING it_return = lt_return.`
4. **Fonksiyonda** exception yakalanır ve `et_return`'e çevrilir; fonksiyon dışarıya exception sızdırmaz.
5. **Raporda** exception yakalanıp `MESSAGE lx->get_text( ) TYPE 'S' DISPLAY LIKE 'E'` ile gösterilir.
6. `CATCH cx_root` yalnızca en dış katmanda (rapor `start_of_selection`, arka plan işi) kullanılır; iş mantığında spesifik exception yakalanır.
7. Mesaj metinleri mesaj sınıfından (`Z<XX>`) veya text symbol'den gelir; koda gömülü kullanıcı metni yazılmaz.
8. Mesajı `bapiret2`'ye çevirirken `MESSAGE ... INTO` kullanılır ve `id`, `number`, `message_v1..4`, `message` alanlarının hepsi doldurulur (`business-class.md` → `add_sy_message`).
9. **OData akışında** (DPC_EXT, OData giriş fonksiyonu, onların çağırdığı sınıflar) `MESSAGE ... TYPE 'E'/'A'/'X'` **yasaktır** (INTO olmadan); dump veya anlamsız hata üretir. Hata `rfc_save_log` ile bildirilir (`ODataRules/error-messages.md`).
10. Mesajlar birikir: `et_return = ...` ile ezilmez, `APPEND LINES OF` kullanılır.
11. Yakalanan exception yutulmaz (boş `CATCH`); en azından mesaj tablosuna eklenir veya yeniden fırlatılır (`previous` ile).
