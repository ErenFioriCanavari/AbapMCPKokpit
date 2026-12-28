---
description: UI5 uygulama yapısı — namespace, klasörler, modeller, Component/BaseController/ErrorHandler, giriş ve oturum
roles: [ui5-geliştirme, inceleme, mimari]
applies_to: [ui5]
---

# UI5 Proje Yapısı

Referans uygulama: bu müşteri klasöründeki worklist şablonu tabanlı en güncel uygulama; yoksa kullanıcıya sorulur. Müşteriye özel sapmalar `.ai-rules/local/Ui5Architecture`'dadır.

## 1. Kimlik

| Konu | Kural |
|---|---|
| Namespace / app id | `com.<şirket>.<müşteri>.<kısa_ad>` (ör. `com.firma.musteri.bkmbildirim`). Klasör adı farklı olabilir. Var olan app id **değiştirilmez**. |
| BSP | `ui5-deploy.yaml` → `app.name`. Var olan BSP adı değiştirilmez. |
| OData | V2, `manifest.json` → `dataSources.mainService` (`odataVersion: "2.0"`) |
| Varsayılan model | `""` adıyla, `useBatch: true`, `defaultCountMode: "None"` |

## 2. Klasörler

```
webapp/
  Component.js
  manifest.json
  controller/   App, BaseController, ErrorHandler, Error, NotFound, <Ekran>.controller.js
  view/         App, Error, NotFound, <Ekran>.view.xml
  fragment/     Sh<Alan>.fragment.xml (değer yardımları)
  fragment/template/  diğer dialog'lar (Attachments, SifreSifirlama, ...)
  model/        models.js, formatter.js, annotation/annotation.xml
  i18n/         i18n.properties, i18n_tr.properties, (i18n_en.properties)
  localService/ metadata.xml, mockserver.js
  css/style.css
```

- Yalnızca `webapp/` düzenlenir; `dist/` asla.
- Eski/yedek dosyalar (`*_eski*`, `*_old*`, `neo-app.json`, `archive.zip`) referans alınmaz, düzenlenmez.

## 3. Adlandırma

| Öğe | Biçim | Örnek |
|---|---|---|
| View / controller | PascalCase | `Notification.view.xml`, `Notification.controller.js` |
| Rota adı | camelCase | `notification` |
| Değer yardımı fragment'i | `Sh<Alan>` | `ShArbpl.fragment.xml` |
| Dialog fragment'i | `fragment/template/<Ad>` | `Attachments.fragment.xml` |

## 4. Modeller

| Model | Tür | Amaç |
|---|---|---|
| `""` | ODataModel V2 | Servis |
| `i18n` | ResourceModel | Metinler |
| `appView` | JSON (App.controller) | `busy`, `delay` — tüm busy yönetimi |
| `device`, `FLP` | JSON (Component) | Cihaz / FLP bilgisi (yeni uygulamada `FLP` kaldırılır, bkz. coding.md) |
| `userInfo` | JSON (Component seviyesi) | Oturum: `Pernr`, `Uname` |
| `oDetailModel` | JSON | Ekranın düzenlenen verisi |
| `listData` | JSON | Değer yardımı için önceden okunmuş liste |
| `<amaç>Model` | JSON | Yeni yardımcı modeller |

## 5. Temel dosyalar

- **Component.js:** `ErrorHandler` oluşturur ve `destroy`'da yok eder; `device` modelini kurar; `getContentDensityClass`; router'ı başlatır.
- **App.controller.js:** `appView` modeli; metadata yüklenince/başarısız olunca busy kapatılır; content density sınıfı.
- **BaseController.js:** `getRouter`, `getModel`, `setModel`, `getResourceBundle`, oturum metodları (§6), `_fixUtcProblem`, `liveChangeOnlyNumber`, ortak yardımcılar. Controller'larda tekrar yazılmaz.
- **ErrorHandler.js:** `attachMetadataFailed` / `attachRequestFailed` → `errordetails` dialogu (`ODataRules/error-messages.md`).

Yeni uygulamada bu dosyalar referans uygulamadan kopyalanır ve `coding.md` §2'deki modern API'lerle ve aşağıdaki oturum kuralıyla güncellenir. İlk yeni uygulamada sap-developer bu dosyaları üretir; kullanıcı onaylayınca ortak şablon olarak `.ai-rules/shared/Ui5Rules/templates/` altına konur (sap-documenter yaz modu) ve sonraki uygulamalar oradan kopyalanır.

## 6. Giriş ve oturum

Mevcut uygulamalarda giriş: `PersonelGirisi` view'ı (`""` rotası) → `PersLoginSet(Pernr, Passw, App)` → bilgiler cookie'ye. Bu desen mevcut uygulamalarda **değiştirilmez** (yalnızca raporlanır). Yeni uygulamada:

1. Şifre giriş isteğinden sonra hiçbir yerde saklanmaz: cookie, model, storage.
2. Oturumda yalnızca `Pernr` ve `Uname` tutulur; `sessionStorage`, anahtar `<app id>.session`.
3. Kullanıcıya bağlı varsayılan değerler (üretim yeri, iş yeri, rol) oturumda tutulmaz; backend'den okunur (DPC_EXT veya iş sınıfı Pernr'den bulur).
4. Şifre sıfırlama modelindeki şifre alanları istek bittiğinde (başarılı/başarısız) temizlenir.

BaseController'a gelen metodlar (`getCookie`, `_setCookie`, `_getUserInfo` yerine):

```javascript
_getSessionKey: function () {
    return this.getOwnerComponent().getManifestEntry("/sap.app/id") + ".session";
},

setSession: function (oSession) {
    var oData = {
        Pernr: oSession.Pernr || "",
        Uname: oSession.Uname || ""
    };
    try {
        window.sessionStorage.setItem(this._getSessionKey(), JSON.stringify(oData));
    } catch (e) {
        // storage kapalıysa oturum yalnızca bu sayfa ömrü boyunca modelde kalır
    }
    this.getOwnerComponent().setModel(new JSONModel(oData), "userInfo");
},

getSession: function () {
    var oModel = this.getOwnerComponent().getModel("userInfo");
    if (oModel && oModel.getProperty("/Pernr")) {
        return oModel.getData();
    }
    try {
        var sData = window.sessionStorage.getItem(this._getSessionKey());
        if (sData) {
            var oData = JSON.parse(sData);
            this.getOwnerComponent().setModel(new JSONModel(oData), "userInfo");
            return oData;
        }
    } catch (e) {
        // bozuk veya erişilemeyen storage: oturum yok sayılır
    }
    return null;
},

clearSession: function () {
    try {
        window.sessionStorage.removeItem(this._getSessionKey());
    } catch (e) {
        // yok sayılır
    }
    this.getOwnerComponent().setModel(new JSONModel({}), "userInfo");
},

checkSession: function () {
    var oSession = this.getSession();
    if (!oSession) {
        this.getRouter().navTo("personelGirisi", {}, true);
    }
    return oSession;
},

onLogout: function () {
    this.clearSession();
    this.getRouter().navTo("personelGirisi", {}, true);
}
```

`JSONModel` BaseController'ın bağımlılıklarında bulunur (`"sap/ui/model/json/JSONModel"`).

Controller kullanımı:

```javascript
onPatternMatched: function () {
    var oSession = this.checkSession();
    if (!oSession) {
        return;
    }
    this._sPernr = oSession.Pernr;
    // ...
},
```

Giriş başarılı olduğunda (PersonelGirisi.controller):

```javascript
this.setSession({
    Pernr: oData.Pernr,
    Uname: oData.Vorna + " " + oData.Nachn
});
this.getModel("personelGirisi").setProperty("/Passw", "");
this.getRouter().navTo("<ilkRota>");
```

View'larda `{userInfo>/Uname}`; `userInfo` Component seviyesinde olduğu için her controller'da ayrıca kurulmaz.

**Not:** Bu yapı şifreyi korur; backend'in istekteki `Pernr`'e güvenmesi sınırı devam eder (`AbapRules/security.md` §9).
