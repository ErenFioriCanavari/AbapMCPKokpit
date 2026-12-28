---
description: UI5 OData V2 kullanımı — okuma/kayıt deseni, createKey, servis URL'i, media, deep insert
roles: [ui5-geliştirme, inceleme]
applies_to: [ui5]
---

# OData V2 (UI5)

## Kurallar

1. **Okuma:** `oModel.read` → `delete oData.__metadata` → `new JSONModel(oData)` → `oDetailModel`.
2. **Kayıt:** `oDetailModel` verisinin derin kopyası (`jQuery.extend(true, {}, ...)`; yeni uygulamada `deepExtend({}, ...)`) → `oModel.create` (deep).
3. `error` callback'inde **yalnızca busy kapatılır**; mesajı ErrorHandler gösterir (`ODataRules/error-messages.md`).
4. Anahtarlar `oModel.createKey("NotifSet", { Qmnum: sQmnum })` ile kurulur; elle `"NotifSet('..')"` yazılmaz.
5. Servis URL'i koda gömülmez. Fragment'te (`uploadUrl`) ve formatter'da (`buildDownloadUrl`) `this.getModel().sServiceUrl` kullanılır.
6. Media URL'i: `sServiceUrl + "/" + oModel.createKey("NotifDocSet", {...}) + "/$value"`.
7. Dosya yüklerken `slug` header'ına `encodeURIComponent(sDosyaAdi)` verilir (ABAP tarafı `unescape_url` ile çözer).
8. Deep insert JSON'undaki navigation adları SEGW'deki adlarla birebir aynıdır (`ArbplList`).
9. `useBatch: true` varsayılandır; atomik çoklu kayıt deep insert ile yapılır, changeset ile değil.
10. Tarih alanları UTC farkı için `_fixUtcProblem` ile gönderilir.

## Şablon — okuma

```javascript
_bindView: function (sObjectPath) {
    var oAppView = this.getModel("appView"),
        oModel = this.getModel();

    oAppView.setProperty("/busy", true);
    oModel.read(sObjectPath, {
        success: function (oData) {
            delete oData.__metadata;
            this.setModel(new JSONModel(oData), "oDetailModel");
            oAppView.setProperty("/busy", false);
        }.bind(this),
        error: function () {
            oAppView.setProperty("/busy", false);
        }
    });
},
```

## Şablon — kayıt (deep)

```javascript
onSave: function () {
    var oAppView = this.getModel("appView"),
        oModel = this.getModel(),
        oResourceBundle = this.getResourceBundle(),
        oData = deepExtend({}, this.getModel("oDetailModel").getData());

    if (!oData.ArbplList || oData.ArbplList.length === 0) {
        MessageBox.error(oResourceBundle.getText("enAzBirIsyeri"));
        return;
    }

    oAppView.setProperty("/busy", true);
    oModel.create("/NotifSet", oData, {
        success: function (oResult, oResponse) {
            oAppView.setProperty("/busy", false);
            if (!this.showSapMessage(oResponse)) {
                MessageBox.success(oResourceBundle.getText("bildirimOlusturuldu", [oResult.Qmnum]));
            }
        }.bind(this),
        error: function () {
            oAppView.setProperty("/busy", false);
        }
    });
},
```

Mevcut uygulamada `deepExtend` yerine uygulamanın kullandığı `jQuery.extend(true, {}, ...)` kalır.

## Şablon — indirme URL'i (formatter)

```javascript
buildDownloadUrl: function (sQmnum, sDocId) {
    if (!sQmnum || !sDocId) {
        return "";
    }
    var oModel = this.getModel();
    return oModel.sServiceUrl + "/" + oModel.createKey("NotifDocSet", { Qmnum: sQmnum, DocId: sDocId }) + "/$value";
}
```

Formatter `this` olarak controller'ı alır (view'da `formatter: '.formatter.buildDownloadUrl'`).
