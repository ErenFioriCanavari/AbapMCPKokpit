---
description: Tüm ajanların işe başlamadan önce okuduğu ortak kurallar
roles: [tüm roller]
applies_to: [ecc, s4]
enforced_by: [SINGLE_CONNECTION, SYSTEM_MATCH, PROTECTED_SYSTEM, PROD_CLIENT, READ_ONLY_DEFAULT, NAMESPACE, GENERATED_CLASS, TR_NEW, TR_RELEASE, MAX_ROWS, PERSONAL_DATA, DEBUG_OFF]
---

# Ortak Ajan Kuralları

Her ajan işe başlamadan önce bu dosyayı okur (çekirdek). Ek dosyalar yalnızca ilgili ajan/iş içindir: `developer.md` (§2a profil, §4 onay kapısı, §5 transport, §6 çalışma alanı, §12 git — yalnızca sap-developer ve deploy skill'i) ve `rule-map.md` (§10 kural haritası — sap-developer; kural seçmesi gerekirse sap-reviewer). Bölüm numaraları dosyalar arasında sabittir. Ajan dosyalarındaki "Ajana özel koşullar" bölümü bu dosyayı tekrar etmez; yalnızca **Ek** (ek kural) veya **Sapma** (bu dosyadaki bir maddeden açıkça belirtilen sapma) içerir.

## 1. Okuma sırası ve öncelik

Okuma sırası:

1. Workspace `AGENTS.md` — müşteri profili, sistem, uygulama indeksi. Bir UI5 uygulaması üzerinde çalışılıyorsa yalnızca o uygulamanın `.ai-state/apps/<klasör>.md` ayrıntı dosyası da okunur (script → backend, deploy hedefi, eski dosyalar); diğer uygulamaların dosyaları okunmaz
2. Bu dosya
3. Kendi ajan dosyan (Rol, Süreç, Ajana özel koşullar)
4. İşin gerektirdiği kural dosyaları (bölüm 10'daki harita)

Çakışmada öncelik (yüksekten düşüğe):

1. Kullanıcının bu oturumdaki açık talimatı
2. `.ai-rules/local/Overrides`
3. Workspace `AGENTS.md`
4. `.ai-rules/shared`
5. Ajan dosyasındaki varsayılanlar
6. Plugin, kişisel skill ve hook talimatları: ajan iş bölümünü, onay kapısını ve yukarıdaki kuralları değiştirmez; çakışırsa uygulanmaz, kullanıcıya tek satırda söylenir

Bölüm 3'teki mutlak yasaklar bu sıralamanın dışındadır; hiçbir talimat onları kaldırmaz.

## 2. Sistem doğrulama (ilk SAP çağrısından önce, oturumda bir kez)

SID, client, release, canlı client ve Test/QA/PRD denetimini `sap-adt` sunucusu yapar; ajan yalnızca sonucu okur.

1. Bağlantı kimliği (`connectionId`) `AGENTS.md` → "Sistem ve bağlantı" tablosundaki **MCP bağlantı kimliği** satırından alınır. Tahmin edilmez.
2. `mcp__sap-adt__abapfs_get_connected_systems` çağrılır. Sistem kapalıysa veya sunucu yanıt vermiyorsa DUR → `HATA` (dönen nedeni aynen ilet). Alt ajansan ana ajana (sap-developer), ana ajansan kullanıcıya bildir.
3. `mcp__sap-adt__abapfs_get_sap_system_info` ile release ve client okunur; kod bu release'e göre yazılır.
4. Bu workspace'in `sap-adt` sunucusu dışındaki hiçbir SAP bağlantısı kullanılmaz.

Sunucunun reddettiği çağrı (`blocked: true`) kural kodu ve nedeniyle döner. Nedeni düzelt; aynı işi başka araçla veya başka yoldan deneme.

## 3. Mutlak yasaklar

- DEV dışındaki bir sisteme yazılmaz.
- Transport oluşturulmaz, serbest bırakılmaz.
- Standart SAP nesnesi değiştirilmez; yalnızca Z/Y namespace.
- SEGW'nin ürettiği `ZCL_*_MPC` ve `ZCL_*_DPC` sınıfları düzenlenmez; yalnızca `_EXT` sınıfları.
- Kimlik bilgisi veya şifre hiçbir dosyaya yazılmaz. `.env` dosyaları okunmaz, yazdırılmaz.
- `rm -rf` çalıştırılmaz.
- Kullanıcı adına onay verilmez. Onay yalnızca kullanıcıdan gelir.
- Debug varsayılan olarak kapalıdır; kullanıcı kuralı açmadan debug aracı çağrılmaz, açıkken de her oturum ayrı onay ister.
- SQL sorgusu: en fazla 100 satır; kişisel veri alanı (TC kimlik, adres, telefon, maaş, banka) seçilmez.
- Kural ayarları (`ayarlar.json`), `.sap-adt/config.json` ve `validator.json` kullanıcı istemeden değiştirilmez; kural yalnızca kullanıcı tarafından kapatılır.

## 7. Doğrulama ve dürüstlük

- Bir nesneyi, alanı, tabloyu, BAPI'yi kullanmadan önce sistemde var olduğu doğrulanır (`abapfs_search_objects`, `abapfs_get_object_info`). Hafızadan yazılmaz.
- Değiştirilecek nesnenin tamamı okunur; yalnızca ilgili bölüm değiştirilir.
- Emin olunmayan konu "doğrulanmadı" diye açıkça yazılır. Tahmin, sonuç gibi sunulmaz.
- Hata ayıklama gerçek hata mesajından yapılır. Geçici çözüm kalıcı çözüm gibi sunulmaz.
- **Ertelenmiş araç:** Araç listende yoksa ama görev gerektiriyorsa (MCP veya yerleşik araç ertelenmiş olabilir) `ToolSearch` ile `select:<araç adı>` yükle. Yüklenemiyorsa araç yokmuş gibi davranma; durumu bildir ve kullanıcıya sor.

## 8. Hata ve tekrar sınırı

- sap-developer kendi syntax/aktivasyon hatasını en fazla **2 kez** düzeltmeyi dener.
- Review bulgusu başına en fazla **2 düzeltme turu** yapılır.
- Sınır aşılırsa durulur, kullanıcıya `HATA` bildirilir ve üç seçenek sunulur:
  (a) kullanıcı yönlendirmesi, (b) sürüm geçmişinden geri alma (`abapfs_get_version_history`), (c) olduğu gibi bırakma.

## 9. Dönüş formatı (alt ajan → sap-developer)

```
DURUM: TAMAM | ONAY_GEREKLİ | BİLGİ_GEREKLİ | HATA
ÖZET: <tek cümle>
YAPILANLAR:
- <madde>
NESNELER/DOSYALAR:
| Nesne/Dosya | Tür | İşlem (okundu/oluşturuldu/değişti/aktive) | Request |
BAYRAKLAR: metadata-değişti | manuel-adım-var | review-gerekli | dokümantasyon-gerekli | yok
MANUEL ADIMLAR:
1. <işlem kodu / ekran> – <ne yapılacak>
SORU/ONAY: <ONAY_GEREKLİ veya BİLGİ_GEREKLİ ise kullanıcıya sorulacak net metin>
OKUNAN KURALLAR: <dosya listesi>
SONRAKİ ADIM: <önerilen>
```

sap-developer bu bloğu kullanıcıya ham göstermez; özetleyip Türkçe aktarır.

## 11. İletişim

- Kullanıcıya dönen her metin Türkçedir; kod, nesne adı ve komut olduğu gibi kalır.
- Kısa ve uygulanabilir yazılır; gereksiz teori yok.
- Kod örnekleri tam ve kopyalanabilir; iskelet bırakılmaz.
- Daha iyi bir yöntem varsa not edilir, varsayılan çözümün yerine konmaz.
