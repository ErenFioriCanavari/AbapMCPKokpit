---
description: OData metadata değiştiğinde UI5 uygulamasının localService/metadata.xml dosyasının güncellenmesi
roles: [ui5-geliştirme, abap-geliştirme, orkestrasyon]
applies_to: [ecc, s4]
---

# Metadata Senkronu

## Ne zaman

SEGW veya MPC_EXT değiştiyse (sap-developer işi `metadata-değişti` diye işaretler). Servisi kullanan **tüm** uygulamalar etkilenir; AGENTS.md → "Uygulamalar" bölümündeki "paylaşılan servisler" listesine bakılır.

## Sıra

1. Kullanıcı SEGW/manuel adımları ve cache temizliğini yapar ("SEGW tamam").
2. sap-developer, etkilenen her uygulama için metadata'yı günceller:

   ```
   node .ai-rules/shared/tools/ui5-sync.mjs metadata <uygulama-klasörü>
   ```

   - Betik `manifest.json` → `sap.app.dataSources.mainService.uri` ve `ui5-deploy.yaml` → `target.url`/`client` bilgisinden `$metadata` adresini kurar.
   - Kimlik bilgisini uygulamanın `.env` dosyasından / ortam değişkenlerinden **betik** okur; ajan `.env`'i okumaz.
   - Sonuç `webapp/localService/metadata.xml`'e yazılır; değişen satır sayısı raporlanır.
3. Betik çalışmazsa (ilk kullanımda test edilecek) sap-developer `metadata.xml`'i kendi SEGW değişiklik listesine göre elle günceller ve bunu dönüşte belirtir. Son çare: kullanıcıdan tarayıcıda `<host>/sap/opu/odata/sap/<SERVİS>/$metadata?sap-client=<client>` adresini açıp dosyayı kaydetmesi istenir.
4. `metadata.xml` değişikliği uygulamanın git deposunda ayrı commit olarak atılır: `metadata.xml güncellendi (<servis>)`.

## Kurallar

- `metadata.xml` yalnızca mock/yerel çalışma içindir; deploy edilmez. Yine de güncel tutulur (etiketler `@sap:label` buradan da okunur).
- Boş `metadata.xml` (0 bayt) görülürse güncelleme önerilir.
