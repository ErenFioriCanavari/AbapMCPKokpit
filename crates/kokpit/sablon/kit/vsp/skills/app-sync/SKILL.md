---
name: app-sync
description: UI5 uygulamasını sistemden (BSP) indirir. Yerelde olmayan yeni uygulamayı yeni klasöre indirir; yerelde olanı karşılaştırıp onaydan sonra tek yedekle günceller. İşin sonunda workspace AGENTS.md'deki uygulama tablosunu ve uygulama notlarını yeniler. Kullanıcı "şu uygulamayı sistemden indir/çek" dediğinde veya /app-sync <uygulama> yazdığında kullan. Git ve GitHub ile ilgilenmez.
argument-hint: <uygulama-klasörü> [BSP adı]
model: haiku
---

# app-sync

Uygulama: `$ARGUMENTS` (boşsa hangi uygulama olduğunu kullanıcıya sor).

Araçlar: `.ai-rules/shared/tools/ui5-sync.mjs` ve (yalnızca adım 4) `C:/Program Files/SAP Kokpit/Kokpit.exe`. Git komutu çalıştırma (status, diff, commit yok). Kimlik bilgisi betik tarafından uygulamanın `.env` dosyasından, workspace `.env` dosyasından veya ortam değişkenlerinden okunur; `.env`'i okuma. Betik kimlik bilgisi bulamazsa çıktıdaki talimatı aynen kullanıcıya ilet. Betik hata verirse hata metnini aynen göster; başka yöntem deneme.

## 0. Yeni mi, mevcut mu?

`<uygulama>/webapp/manifest.json` var mı bak.

- **Yok → yeni uygulama** (§1A). Klasör adı kullanıcıdan alınır (küçük harf, rakam, `-`, `_`); söylemediyse BSP adından türet ve kullanıcıya bildir. **BSP adı** bilinmiyorsa kullanıcıya sor; tahmin etme.
- **Var → mevcut uygulama** (§1B).

## 1A. Yeni uygulamayı indir

```
node .ai-rules/shared/tools/ui5-sync.mjs new <klasör> --bsp <BSP adı>
```

- Betik sistemdeki dosya listesini okur, dosyaları `<klasör>/webapp` altına indirir. Klasör zaten varsa durur.
- Başarılıysa §4'e geç. Onay gerekmez (mevcut hiçbir dosya değişmez).

## 1B. Mevcut uygulamayı karşılaştır

```
node .ai-rules/shared/tools/ui5-sync.mjs fetch <uygulama>
```

- Betik sistemdeki dosya listesini (`sap-ui-cachebuster-info.json`) okur, okunabilir orijinalleri (`-dbg.js`) indirir, `.ai-state/tmp/<uygulama>/webapp` altına koyar ve yereldeki `webapp` ile karşılaştırır.
- Özeti aynen göster: eklenecek, değişecek, yalnızca yerelde olan dosyalar.
- **Fark yoksa** "fark yok" de ve bitir (§4 gerekmez).
- Değişen dosyanın ayrıntısı istenirse:
  ```
  node .ai-rules/shared/tools/ui5-sync.mjs diff <uygulama> <göreli-dosya-yolu>
  ```

## 2. Onay (yalnızca mevcut uygulama)

Fark varsa özetle ve kullanıcıdan **açık onay** iste ("webapp sistemdeki hale güncellensin mi? Mevcut webapp tek yedek olarak alınır, önceki yedeğin üzerine yazılır"). Onay gelmeden `apply` çalıştırma. Onay verilmezse geçici klasörü bırakma; kullanıcıya `.ai-state/tmp/<uygulama>/` altında kaldığını söyle.

## 3. Apply (yalnızca onaydan sonra)

```
node .ai-rules/shared/tools/ui5-sync.mjs apply <uygulama>
```

- Betik mevcut `webapp`'ı `.ai-state/backups/<uygulama>/webapp` altına yedekler (önceki yedek silinir; tek yedek), indirilen dosyaları yerine koyar, geçici klasörü siler.
- Yalnızca yerelde olan dosyalar (ör. `localService/`, `test/`) silinmez; listelenir.
- Değişiklik commit edilmez; commit kararı kullanıcınındır.

## 4. AGENTS.md'yi güncelle (yeni uygulama indirildiyse veya apply çalıştıysa)

Workspace adı = workspace klasörünün adı (`AGENTS.md` ilk satırındaki ad). Workspace kökünden:

```
"C:/Program Files/SAP Kokpit/Kokpit.exe" --uygulamalar <workspace-adı>
```

- Bu komut `AGENTS.md` içindeki "Uygulamalar" indeksini yeniler, yeni uygulama için boş "Uygulama notları" bölümü ekler ve `.ai-state/apps/<klasör>.md` ayrıntı dosyalarını (script → backend, deploy hedefi) üretir. Başka dosyaya dokunmaz, soru sormaz.
- Komut pencere açmaz ve çıktı yazmaz; başarılıysa çıkış kodu 0'dır. Hata kodu dönerse kullanıcıdan SAP Kokpit'te bu müşteriyi açmasını iste: Kokpit tabloyu müşteri açılırken de yeniler.
- **Yeni uygulamaysa**, `AGENTS.md` → "Uygulama notları" altındaki yeni bölümü doldur: `webapp/manifest.json` ve `Component.js`'ten okunabilen bilgileri (amaç, kullanılan OData servisi, route/view listesi) yaz; okunamayanı `<...>` bırak, uydurma. Backend (SEGW, sınıf, BAPI) bilgisi sistemden doğrulanmadan yazılmaz.

## Sonuç (kullanıcıya, kısa Türkçe)

Yeni/eklenen/değişen/yalnızca yerelde kalan dosya sayıları, yedek yolu (mevcut uygulamada), AGENTS.md'de ne güncellendi, doldurulamayan not alanları.
