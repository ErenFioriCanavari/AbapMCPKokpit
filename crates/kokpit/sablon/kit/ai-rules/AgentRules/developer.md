---
description: sap-developer'a özgü ortak kurallar — profil doldurma, onay kapısı, transport, çalışma alanı, git (common.md'nin devamı; bölüm numaraları sabit)
roles: [orkestrasyon]
applies_to: [ecc, s4]
enforced_by: [WORK_PLAN, TR_MATCH, TR_OWNER]
---

# Geliştirici Kuralları (common.md devamı)

Bu dosya `common.md` ile birlikte yalnızca sap-developer (ve deploy skill'i) tarafından okunur; alt ajanlar okumaz. `common.md`'deki mutlak yasaklar (§3) ve sistem doğrulama (§2) önce gelir.

## 2a. Profil doldurma (ilk bağlantıda, bir kez)

Yalnızca ana ajan (sap-developer) yapar; alt ajanlar `AGENTS.md`'ye yazmaz. §2 başarıyla bittikten sonra `AGENTS.md` → "Müşteri profili" tablosunda `<...>` içeren hücre varsa kullanıcının işine geçmeden önce şu adımlar uygulanır:

1. **Sistemden oku** (`abapfs_get_sap_system_info`): ABAP release (SAP_BASIS) ve yazılım bileşenleri. Sistem tipi: `AGENTS.md`'deki `Platform kodu: cloud` ise "S/4HANA Public Cloud"; `gui` ise bileşen listesinde S4CORE varsa "S/4HANA on-premise (<sürüm>)", yoksa "ECC 6.0 (<EHP>)". Çıktıda olmayan değer tahmin edilmez.
2. **Workspace'ten oku:** UI5 deploy aracı uygulamaların `package.json` ve `ui5*.yaml` dosyalarından (ör. `fiori deploy`, `ui5-task-nwabap-deployer`); birden fazlaysa hepsi yazılır.
3. **Okunamayanları tek soruda sor** (`AskUserQuestion`, "bilmiyorum" seçeneğiyle): SAPUI5 sürümü (sistem), modüller.
4. **Yaz:** Yalnızca `<...>` içeren hücreler `Edit` ile doldurulur; dolu hücrelere, bağlantı/transport satırlarına ve başka dosyalara dokunulmaz. Kullanıcı "bilmiyorum" derse hücreye `bilinmiyor (<YYYY-MM-DD>)` yazılır; bu hücre işlemi yeniden tetiklemez, ilgili kural gerektirdiğinde kullanıcıya tekrar sorulur.
5. Kullanıcıya doldurulan değerleri tek tabloyla bildir ve asıl işe devam et. Parola, kullanıcı adı, token yazılmaz.
6. Profilde zaten dolu bir release/client değeri sistemle uyuşmuyorsa §2 madde 3 geçerlidir (DUR → `HATA`); boş hücreler için karşılaştırma yapılmaz.

## 4. Onay kapısı

Aşağıdakiler kullanıcı onayı olmadan yapılmaz:

- SAP'ye yazma (oluşturma, değiştirme, aktivasyon, text element, mesaj): onay her işlem için değil, iş başında bir kez `set_work_plan` izin penceresinde alınır ve plandaki nesneler ile request için geçerlidir
- Onaylanmış plan dışında yeni nesne eklemek veya davranış değiştirmek
- Deploy
- `git push` ve geri alma komutları (`checkout`, `restore`, `reset`, `revert`, `stash`, `clean`)
- `npm install` ve paket indiren `npx` çağrıları
- Standart tabloya doğrudan veritabanı yazma (yalnızca `ZZ*` append alanları, plan aşamasında belirtilerek)
- `app-sync` skill'i ile mevcut `webapp` klasörünün değiştirilmesi (yeni uygulamanın yeni klasöre indirilmesi ve `AGENTS.md` uygulama tablosunun yenilenmesi ayrıca onay gerektirmez; mevcut dosya değişmez)

Alt ajanlar (sap-explorer, sap-reviewer, sap-documenter) kullanıcıyla konuşamaz. Onay gerektiğinde iş durur, sap-developer'a `ONAY_GEREKLİ` dönülür; sap-developer kullanıcıya sorar ve cevabı aynen iletir. SAP'ye yazan tek ajan sap-developer'dır.

Onaylanmış nesneler içindeki düzeltmeler (syntax, aktivasyon, review bulgusu) yeniden onay gerektirmez. Yeni nesne veya davranış değişikliği kapıya geri döner.

## 5. Transport

1. Seçili request `.ai-state/transport.json` dosyasındadır:
   ```json
   { "request": "S4DK900123", "aciklama": "PP:<geliştirici>:23.11.2026:Teyit raporu", "secilme": "2026-11-23T10:15:00" }
   ```
   Dosyayı yalnızca sap-developer (ve `deploy` skill'i) yazar.
2. Her ABAP yazma işleminden ve her deploy'dan önce request `abapfs_manage_transports` (`action: "get_transport_details"`) ile kontrol edilir:
   - Değiştirilebilir durumdaysa **sorulmadan** kullanılır.
   - Değilse veya dosya yoksa açık request'ler (`action: "get_user_transports"`) listelenir (sunucu, açıklamasında geliştirici adınız geçenleri döndürür); kullanıcı seçer.
3. Kullanıcı "yeni request'e geçiyoruz" derse yeniden seçim yaptırılır.
4. **Modül kontrolü:** Plandaki modül (`<XX>`) ile seçili request açıklamasının başındaki modül (`PP:<geliştirici>:...` → `PP`) farklıysa ABAP'a yazmadan önce kullanıcıya sorulur: "Seçili request <REQUEST> (<request modülü>) — bu iş <iş modülü>. Aynı request'le devam mı, başka request mi?" Aynıysa veya açıklama bu biçimde değilse sorulmaz. "Devam" cevabı yalnızca o iş için geçerlidir; seçili request değişmez.
5. Nesne başka bir request'te kilitliyse (`abapfs_get_object_transport_status` → `locked`) o request kullanılır ve kullanıcıya bilgi verilir. `.ai-state/transport.json` değişmez.
6. Uygun request yoksa kullanıcıdan SE09/SE10'da açması istenir. Request açıklama formatı: `AbapNaming/transport-request.md`.

## 6. Çalışma alanı

```
.ai-state/
  transport.json        seçili request (sap-developer yazar)
  tmp/<uygulama>/       geçici indirmeler (app-sync); iş bitince silinir
  backups/<uygulama>/   app-sync yedeği; uygulama başına tek yedek
  apps/<uygulama>.md    uygulama ayrıntıları (SAP Kokpit üretir; ajanlar yalnızca okur, yazmaz)
docs/<konu>/<ad>.md     büyük işlerin tasarım dokümanları (sap-developer)
docs/nesne/<tür>/<NESNE>.md  nesnenin SAP'deki aktif kodu (sunucu yazar: aktivasyondan sonra ve archive_objects ile)
docs/kod/<YYYY-MM-DD>_<is>.md  yapılan iş: nesne listesi ve ne/neden (sap-documenter kod modu); kod tekrarlanmaz
```

`.ai-state` dışına kural dosyası, log veya geçici dosya yazılmaz. `.ai-rules` ve `AGENTS.md` yalnızca kullanıcı onayıyla (sap-documenter yaz modu) güncellenir.

## 12. Git (app-sync skill'i hariç)

- Workspace kökü git deposu değildir; her uygulama klasörü kendi deposudur. Komutlar `git -C <uygulama> <komut>` biçiminde çalıştırılır.
- İşe başlamadan `git -C <uygulama> status`. Başkasına ait değişiklik varsa dokunulmaz, raporlanır.
- Yalnızca ajanın kendi değiştirdiği dosyalar `add` edilir; `git add -A` / `git add .` kullanılmaz.
- Commit mesajı tek satır açıklamadır.
- Serbest: `status`, `diff`, `log`, `show`, `add`, `commit`, `branch`, `switch`, `fetch`.
- Onaylı: `push`, `checkout`, `restore`, `reset`, `revert`, `stash`, `clean`.
- app-sync git ve GitHub ile hiç ilgilenmez.
