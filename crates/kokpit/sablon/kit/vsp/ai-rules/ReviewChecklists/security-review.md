---
description: ABAP ve UI5 için ortak güvenlik kontrol listesi
roles: [inceleme]
applies_to: [ecc, s4, ui5]
---

# Güvenlik İncelemesi

ABAP ve UI5 incelemelerinin her ikisinde de çalıştırılır. Seviyeler ve rapor formatı `abap-review.md` / `ui5-review.md` ile aynıdır.

| Seviye | Kontrol |
|---|---|
| Kritik | Kodda/dosyada şifre, token veya kullanıcı/şifre çifti |
| Kritik | Şifre veya şifre türevi cookie'ye ya da storage'a yazılıyor |
| Kritik | Dinamik `WHERE` kullanıcı girdisinden escape edilmeden kuruluyor (`cl_abap_dyn_prg` yok) |
| Kritik | Dinamik kod üretimi (`GENERATE SUBROUTINE POOL`, `INSERT REPORT`) veya `CALL 'SYSTEM'` kullanıcı girdisiyle |
| Kritik | `OPEN DATASET` dosya yolu kullanıcı girdisinden, doğrulamasız |
| Kritik | Veri değiştiren rapor/fonksiyon/metotta hiçbir yetki kontrolü yok |
| Orta | Okuma raporunda `AUTHORITY-CHECK` yok (`check_authority` sabit `abap_true` döndürüyor ve bu planda kabul edilmemiş) |
| Orta | Backend kimliği istekteki `Pernr`'den alıyor (bilinen sınır; yeni uygulamada oturum anahtarı önerilir) |
| Orta | Dosya yüklemede mime tipi / boyut kontrolü yok (`create_stream`) |
| Orta | Kullanıcı içeriği `sap.ui.core.HTML` / `FormattedText` ile işlenmeden basılıyor |
| Orta | Gereksiz kişisel veri dönülüyor veya loglanıyor (TC kimlik, maaş, adres, banka) |
| Orta | `CLIENT SPECIFIED` / `USING CLIENT` |
| Orta | Mail alıcısı kullanıcı girdisinden doğrulanmadan; HTML gövdeye kaçışsız değer |
| Düşük | `Content-Disposition` dosya adı escape edilmemiş |

Mevcut uygulamalarda şifrenin cookie'de tutulması gibi bulgular **bilgi** olarak raporlanır; düzeltme ayrı bir iş olarak kullanıcıya önerilir.

Sistem ve süreç kuralları (DEV dışına yazma, yeni transport, `.env` okuma) incelemenin konusu değildir; bunları `AgentRules/common.md`, izin listeleri ve vsp'nin salt okunur ayarı baştan engeller.
