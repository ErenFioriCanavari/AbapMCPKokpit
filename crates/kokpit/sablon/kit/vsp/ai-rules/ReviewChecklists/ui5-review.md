---
description: UI5 kod inceleme kontrol listesi (seviyeli) ve rapor formatı
roles: [inceleme]
applies_to: [ui5]
---

# UI5 İnceleme

**Seviyeler:** Kritik → otomatik düzeltilir · Orta → kullanıcıya sorulur · Düşük → raporlanır.

**Kapsam:** Yalnızca bu işte değişen dosyalar/satırlar (`git -C <uygulama> diff`). Eski koddaki bulgular "Eski kod (bilgi)". Küçük UI5 işlerinde review atlanır (sap-developer karar verir).

Bu listeyle birlikte `security-review.md` de çalıştırılır.

| Seviye | Kontrol |
|---|---|
| Kritik | `manifest.json` geçersiz JSON veya `sap.app.id` ile namespace uyuşmuyor |
| Kritik | Modül `sap.ui.define` ile alınmadan global kullanılıyor ve sistemde yüklü değil (çalışma anı hatası) |
| Kritik | Deep insert JSON'unda navigation adı SEGW ile eşleşmiyor |
| Kritik | `metadata-değişti` bayrağı var ama `metadata.xml` güncellenmemiş |
| Kritik | App id veya BSP adı değiştirilmiş; `dist/` düzenlenmiş |
| Orta | Kullanıcıya gösterilen metin koda gömülü (i18n'de değil) |
| Orta | Yeni anahtar `i18n.properties` veya `i18n_tr.properties`'te eksik; tekrar eden anahtar |
| Orta | `error` callback'i kendi mesajını gösteriyor (ErrorHandler ile mükerrer) |
| Orta | Hata yolunda busy kapatılmıyor |
| Orta | Anahtar elle yazılmış (`createKey` yok) |
| Orta | Servis URL'i koda gömülü (`sServiceUrl` yok) |
| Orta | Yeni uygulamada deprecated API (`sap.ui.xmlfragment`, `jQuery.sap.*`, `UploadCollection`, global `sap.m.*`) |
| Orta | Ortak yardımcı BaseController yerine controller'da tekrar yazılmış |
| Orta | Etiket metadata'da varken i18n'den alınmış |
| Orta | Dosya yüklemede `slug` `encodeURIComponent` ile kodlanmamış |
| Düşük | Değişken önek kuralı (`o`, `s`, `a`, `b`, `_`) |
| Düşük | Kullanılmayan import, `console.log`, yorum satırına alınmış kod |

## Araçlar

- `git -C <uygulama> diff` — kapsam.
- `npm --prefix <uygulama> run lint` — tanımlıysa.
- `npx @ui5/linter` (yeni uygulamalarda, uygulama klasöründe) — deprecated API taraması. Paket indirme gerektirdiği için ilk çalıştırma onaylıdır; araç yoksa bu adım atlanır ve raporda belirtilir.

## Rapor formatı

```
## İnceleme: <iş özeti>
Kapsam: <dosya listesi>

### Bulgular
| # | Seviye | Dosya | Satır | Kural | Açıklama | Öneri |

### Eski kod (bilgi)
| Dosya | Satır | Kural | Açıklama |

### Sonuç
Kritik: N (otomatik düzeltilecek) · Orta: N (onayını bekliyor) · Düşük: N
```
