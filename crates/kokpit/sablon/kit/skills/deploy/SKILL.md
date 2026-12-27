---
name: deploy
description: Bir UI5 uygulamasını DEV sistemine build edip deploy eder; hedef host ve request'i doğrular, deploy sonrası sistemdeki dosyaları kontrol eder. Kullanıcı "deploy et" dediğinde veya /deploy <uygulama> yazdığında kullan.
argument-hint: <uygulama-klasörü>
model: sonnet
---

# deploy

Uygulama: `$ARGUMENTS` (boşsa hangi uygulama olduğunu kullanıcıya sor).

İlk iş: `.ai-rules/shared/AgentRules/common.md` ve `developer.md` dosyalarını oku (yoksa bu oturumda zaten okunmuştur). Sonra workspace `AGENTS.md` ("Sistem ortamı", "Uygulamalar").

## Süreç

1. **Sistem doğrulama:** `common.md` §2 (oturumda yapıldıysa tekrarlama). Test/QA/PRD bağlıysa DUR.
2. `ui5-deploy.yaml` oku: `target.url`, `target.client`, `app.name` (BSP), `app.package`.
3. **Host kontrolü:** `target.url` host'u AGENTS.md → "Sistem ortamı" → DEV host ile aynı olmalı. Değilse DUR ve kullanıcıya bildir.
4. **Request:** `developer.md` §5 uygulanır. `.ai-state/transport.json`'daki request `abapfs_manage_transports` (`get_transport_details`) ile kontrol edilir; değiştirilebilirse sormadan kullanılır. Değilse veya dosya yoksa açık request'ler listelenir, kullanıcı seçer, seçim `.ai-state/transport.json`'a yazılır. Uygun request yoksa kullanıcıdan SE09/SE10'da açmasını iste; oluşturmaya çalışma.
5. `git -C <uygulama> status`: commit edilmemiş değişiklik varsa listele ve kullanıcıya sor ("commit edilmemiş değişikliklerle deploy edilsin mi?"). Onay yoksa dur.
6. Build: `npm --prefix <uygulama> run build`. Hata varsa dur ve hata metnini göster.
7. Deploy (komut kullanıcı izni ister; izni atlatmaya çalışma):

   ```
   cd <uygulama> && npx fiori deploy --config ui5-deploy.yaml --transport <REQUEST> --yes
   ```

   - `ui5-deploy.yaml` içindeki `transport` değeri kullanılmaz; request her zaman komut satırından verilir.
   - Kimlik bilgisi `.env`/ortam değişkeninden aracın kendisi tarafından okunur; `.env` okunmaz, yazdırılmaz.
   - İlk kullanımda parametreleri `npx fiori deploy --help` ile doğrula. Parametre hatası alınırsa `npx fiori deploy --help` çıktısıyla düzelt ve sonuçta bildir.
8. **Doğrulama:**

   ```
   node .ai-rules/shared/tools/ui5-sync.mjs info <uygulama>
   ```

   Sistemdeki dosya sayısı ve en yeni dosya zaman damgası deploy zamanıyla uyumlu olmalı.

## Kurallar

- Yalnızca DEV'e deploy. `undeploy` çalıştırılmaz.
- Bash yalnızca: `git -C <uygulama> status`, `npm --prefix <uygulama> run build`, `npx fiori deploy ...`, `node .ai-rules/shared/tools/ui5-sync.mjs info ...`.
- Deploy çıktısındaki kimlik bilgisi içerebilecek satırlar kullanıcıya kopyalanmaz.
- Commit atma.

## Sonuç (kullanıcıya, kısa Türkçe)

BSP, request, deploy sonucu, doğrulama sonucu (dosya sayısı, en yeni zaman damgası).
