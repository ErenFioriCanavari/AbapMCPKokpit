---
description: ABAP'tan UI5'e mesaj akışı — mesaj sınıfı, rfc_save_log, başarı mesajı header'ı, UI5 ErrorHandler
roles: [abap-geliştirme, ui5-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [ODATA_MESSAGE]
---

# Hata ve Mesaj Akışı

```
Sınıf: RAISE z<xx>_cx_<nesne> (mt_return)
  └▶ Fonksiyon: et_return'e ekler, rollback
      └▶ DPC_EXT: rfc_save_log → E/A varsa business exception → HTTP 400
          └▶ UI5: ErrorHandler (attachRequestFailed) errordetails'i gösterir
```

## ABAP tarafı

1. **Mesaj sınıfı:** modül bazında tek sınıf (`ZPM`, `ZPP`). Projenin 30'dan fazla mesajı olursa `Z<XX>_<PROJE>`.
2. **Mesaj metni:** kullanıcıya yönelik, kısa, Türkçe; değişkenler `&1`–`&4`; teknik terim (tablo, alan, BAPI adı) yok.
3. **Yeni mesaj:** sap-developer PLAN'da numara ve metinle listeler. Mesaj sınıfı iş planına eklenir ve mesaj `abapfs_manage_message_class` ile yazılır.
4. **Hata mesajları:** `rfc_save_log` ile, `iv_entity_type = iv_entity_name`.
5. **Başarı/uyarı mesajları:** hata yoksa `rfc_save_log` UI5'e mesaj taşımaz. Kullanıcı görsün isteniyorsa response header'a eklenir:

   ```abap
   IF lt_return IS NOT INITIAL AND NOT ( line_exists( lt_return[ type = 'E' ] ) OR line_exists( lt_return[ type = 'A' ] ) ).
     mo_context->get_message_container( )->add_messages_from_bapi(
       it_bapi_messages          = lt_return
       iv_add_to_response_header = abap_true ).
   ENDIF.
   ```

6. **Teknik hata:** fonksiyon `EXCEPTIONS` ile dönerse `/iwbep/cx_mgw_tech_exception`; bu program hatasıdır, kullanıcı mesajı değildir.
7. OData akışında `MESSAGE ... TYPE 'E'` (INTO olmadan) **yasak**; mesajlar yalnızca `MESSAGE ... INTO` ile üretilir.

## UI5 tarafı

1. Hatalar uygulamanın `controller/ErrorHandler.js` dosyası tarafından gösterilir (`attachRequestFailed` → `errordetails` dialogu, mükerrer eleme, severity eşleme). Yeni uygulamada bu dosya mevcut uygulamadan kopyalanır.
2. `oModel.create/read/update/remove` `error` callback'inde **yalnızca busy kapatılır**; ayrıca MessageBox/MessageToast gösterilmez (ErrorHandler ile mükerrer olur).
3. İstemci tarafı doğrulama mesajları (zorunlu alan vb.) i18n'den gelir ve `MessageBox.error` ile gösterilir.
4. Başarı mesajı backend'den header ile geliyorsa `sap-message` okunur; BaseController'a eklenir:

   ```javascript
   showSapMessage: function (oResponse) {
       var sHeader = oResponse && oResponse.headers && oResponse.headers["sap-message"];
       if (!sHeader) {
           return false;
       }
       try {
           var oMessage = JSON.parse(sHeader);
           MessageToast.show(oMessage.message);
           return true;
       } catch (e) {
           return false;
       }
   }
   ```

   `MessageToast` BaseController'ın `sap.ui.define` bağımlılıklarına (`"sap/m/MessageToast"`) eklenir.
5. Başarı mesajı istemcide üretiliyorsa i18n'de değişkenli anahtar kullanılır: `bildirimOlusturuldu = {0} numaralı bildirim oluşturuldu.` → `getText("bildirimOlusturuldu", [oData.Qmnum])`.
