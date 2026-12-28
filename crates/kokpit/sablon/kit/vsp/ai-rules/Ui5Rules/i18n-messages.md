---
description: UI5 i18n anahtar ve dosya kuralları
roles: [ui5-geliştirme, inceleme]
applies_to: [ui5]
---

# i18n

1. Anahtarlar camelCase Türkçe (`bildirimOlustur`, `isyeriMevcut`).
2. Aynı anahtar bir dosyada iki kez tanımlanmaz.
3. Değişkenli metin `{0}`, `{1}` ile: `bildirimOlusturuldu = {0} numaralı bildirim oluşturuldu.` → `getText("bildirimOlusturuldu", [oData.Qmnum])`.
4. Ana dosya (`i18n.properties`) Türkçedir. Yeni anahtar **hem** `i18n.properties` **hem** `i18n_tr.properties` dosyasına eklenir. `i18n_en.properties` yalnızca dosya mevcutsa güncellenir (çeviri yoksa Türkçe metin konur ve dönüşte belirtilir).
5. Gruplar yorum satırıyla ayrılır (`#~~~ Application Texts ~~~`); yeni anahtar ilgili grubun sonuna eklenir.
6. Dosya kodlaması UTF-8; Türkçe karakter doğrudan yazılır (`\u` kaçışı gerekmez, mevcut dosya kaçış kullanıyorsa ona uyulur).
7. Form etiketleri için i18n anahtarı açılmadan önce metadata'da `sap:label` olup olmadığına bakılır.
8. Uygulama başlığı `appTitle`, açıklaması `appDescription` anahtarlarındadır; değiştirilirse `manifest.json` etkilenmez (`{{appTitle}}`).
