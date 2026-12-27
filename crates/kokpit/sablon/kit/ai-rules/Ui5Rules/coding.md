---
description: UI5 kodlama kuralları — stil, modern API (yeni uygulamalar), değer yardımı deseni, metinler
roles: [ui5-geliştirme, inceleme]
applies_to: [ui5]
---

# UI5 Kodlama

## 1. Genel

1. `sap.ui.define` + `"use strict"`; controller'lar `BaseController.extend`.
2. Değişken önekleri: `o` nesne, `s` string, `a` dizi, `b` boolean, `i` sayı, `f` fonksiyon; private metod/alan `_` ile başlar.
3. Kullanıcıya gösterilen metin (MessageBox, MessageToast, başlık, onay metni) controller'da yazılmaz; i18n'den gelir (`i18n-messages.md`).
4. Form etiketleri metadata'dan alınır: `{/#Notif/Qmart/@sap:label}`. Metadata'da yoksa i18n.
5. Tarih filtreleri `_fixUtcProblem` ile düzeltilir.
6. Ortak yardımcılar BaseController'dadır; controller'da tekrar yazılmaz.
7. Busy: `appView>/busy`; her `success` ve `error` yolunda kapatılır.
8. `console.log` ve yorum satırına alınmış eski kod teslim edilmez.
9. Görev hangi uygulamaya aitse yalnızca o uygulamanın `webapp/` klasöründe çalışılır.

## 2. Yeni uygulamalarda modern API

**Kapsam:** Yeni uygulamalar. Mevcut uygulamada yalnızca dokunulan dosyadaki **yeni** kod modern yazılır; eski kodun toplu temizliği ayrı iş olarak, kullanıcı isteyince yapılır.

**Sürüm:** `minUI5Version` müşterinin sistemindeki UI5 sürümüne ayarlanır (AGENTS.md → Müşteri profili → SAPUI5 sürümü; boşsa sistemde `/sap/public/bc/ui5_ui5/` veya FLP'de "Hakkında" ile öğrenilip profile yazılır). Aşağıdaki seçimler bu sürüme göre yapılır.

| Eski | Yeni | En düşük sürüm |
|---|---|---|
| `sap.ui.xmlfragment` | `this.loadFragment({ name })`; 1.93 altında `Fragment.load` | 1.93 / 1.58 |
| `jQuery.sap.require` | `sap.ui.define` bağımlılığı | — |
| `jQuery.sap.getObject` | `sap.ui.require("sap/ushell/Container")` veya `ObjectPath.get` | 1.58 |
| `jQuery.extend(true, …)` | `sap/base/util/deepExtend` | 1.58 |
| `jQuery.grep` | `Array.prototype.filter` | — |
| `jQuery(document.body).hasClass` | `document.body.classList.contains` | — |
| Global `sap.m.MessageBox`, `sap.ui.core.BusyIndicator` | Modül olarak import | — |
| `sap.ui.core.UIComponent.getRouterFor(this)` | `this.getOwnerComponent().getRouter()` | — |
| `sap.ushell.services.AppConfiguration.setWindowTitle` | `ShellUIService` → `setTitle` (manifest'te tanımlı) | — |
| `UploadCollection` | `sap.m.upload.UploadSet` | 1.63 |
| `createFLPModel` (Jam) | Kaldırılır | — |

Mümkünse `@ui5/linter` ile deprecated API taraması yapılır (`ReviewChecklists/ui5-review.md`).

## 3. Değer yardımı deseni

Fragment:

```xml
<core:FragmentDefinition xmlns="sap.m" xmlns:core="sap.ui.core">
	<SelectDialog title="{/#Sh<Alan>/<Alan>/@sap:label}" confirm="on<Alan>Selected" cancel="on<Alan>Selected"
		search="on<Alan>Search" items="{ path: '/Sh<Alan>Set' }">
		<StandardListItem title="{<Alan>}" description="{<Metin>}"/>
	</SelectDialog>
</core:FragmentDefinition>
```

### Yeni uygulama (UI5 1.93+)

```javascript
onValueHelp<Alan>: function () {
    if (!this._pSh<Alan>) {
        this._pSh<Alan> = this.loadFragment({
            name: "com.<şirket>.<musteri>.<uygulama>.fragment.Sh<Alan>"
        });
    }
    this._pSh<Alan>.then(function (oDialog) {
        var aFilter = [];   // bağımlı alan varsa: new Filter("Werks", FilterOperator.EQ, sWerks)
        oDialog.getBinding("items").filter(aFilter, "Application");
        oDialog.open();
    });
},

on<Alan>Search: function (oEvent) {
    var sValue = oEvent.getParameter("value"),
        aFilter = [];

    if (sValue) {
        var aOr = [
            new Filter("<Alan>", FilterOperator.Contains, sValue),
            new Filter("<Metin>", FilterOperator.Contains, sValue.toLocaleLowerCase("tr-TR")),
            new Filter("<Metin>", FilterOperator.Contains, sValue.toLocaleUpperCase("tr-TR"))
        ];
        if (sValue.length > 2) {
            aOr.push(new Filter("<Metin>", FilterOperator.Contains,
                sValue[0].toLocaleUpperCase("tr-TR") + sValue.substr(1).toLocaleLowerCase("tr-TR")));
        }
        aFilter = [new Filter({ filters: aOr, and: false })];
    }
    oEvent.getParameter("itemsBinding").filter(aFilter, "Control");
},

on<Alan>Selected: function (oEvent) {
    var oSelectedItem = oEvent.getParameter("selectedItem"),
        oDetailModel = this.getModel("oDetailModel");

    if (oSelectedItem) {
        var oContext = oSelectedItem.getBindingContext();
        oDetailModel.setProperty("/<Alan>", oContext.getProperty("<Alan>"));
        oDetailModel.setProperty("/<Metin>", oContext.getProperty("<Metin>"));
    }
    oEvent.getSource().getBinding("items").filter([], "Control");
}
```

`loadFragment` fragment'i view'a bağlar (`addDependent` gerekmez) ve controller'ı handler olarak kullanır.

### 1.58–1.92 arası yeni uygulama

```javascript
onValueHelp<Alan>: function () {
    var oView = this.getView();
    if (!this._pSh<Alan>) {
        this._pSh<Alan> = Fragment.load({
            id: oView.getId(),
            name: "com.<şirket>.<musteri>.<uygulama>.fragment.Sh<Alan>",
            controller: this
        }).then(function (oDialog) {
            oView.addDependent(oDialog);
            return oDialog;
        });
    }
    this._pSh<Alan>.then(function (oDialog) {
        oDialog.getBinding("items").filter([], "Application");
        oDialog.open();
    });
},
```

### Mevcut uygulama

Mevcut desen sürer (`sap.ui.xmlfragment` + `this._dialogSh<Alan>` + `addDependent`). Arama ve seçim metodları yukarıdakilerle aynıdır; seçimde `this._dialogSh<Alan>.getBinding("items").filter([], "Control")`.

## 4. Okuma/kayıt deseni

`odata-v2.md`.

## 5. Ekran başlığı

Yeni uygulamada pencere başlığı i18n'den `ShellUIService` ile verilir:

```javascript
this.getOwnerComponent().getService("ShellUIService").then(function (oService) {
    oService.setTitle(this.getResourceBundle().getText("bildirimYonetimi"));
}.bind(this));
```
