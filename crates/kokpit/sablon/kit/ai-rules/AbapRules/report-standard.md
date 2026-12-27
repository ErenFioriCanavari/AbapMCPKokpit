---
description: ABAP rapor standardı — include yapısı, lcl_main, cl_gui_alv_grid iskeleti, text symbol listesi
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
min_release: 7.40
---

# ABAP Rapor Standardı

> Kullanıcı **"rapor"** dediğinde (yeni ABAP raporu, ALV raporu, Z*_R_* programı) bu dosyadaki kurallara ve iskelete **birebir** uy.
> İskelet sabittir; değişen kısımlar yalnızca çıktı yapısı, seçim ekranı, field catalog, `get_data` ve butonlardır.

---

## 1. Kod yazmadan önce topla

Eksik olanı **tek mesajda** sor. Kullanıcı "şimdilik boş bırak" derse ilgili yeri `" TODO` ile boş bırak.

| # | Bilgi | Varsayılan (söylenmezse) |
|---|-------|--------------------------|
| 1 | Program adı | `Z<MODÜL>_R_<AD>` önerisi yap |
| 2 | Rapor tipi | **Salt okunur** |
| 3 | Çıktı yapısı (alan, referans tablo-alan/tip, başlık, gizli mi) | — (zorunlu) |
| 4 | Alan özellikleri (edit, checkbox, F4, hotspot→hangi tcode, toplam/ara toplam, qfieldname/cfieldname) | Hiçbiri |
| 5 | Seçim ekranı (select-option/parameter, referans, zorunlu, varsayılan, blok) | — |
| 6 | Veri kuralları (tablolar, join, filtreler) | `get_data` boş + TODO |
| 7 | Toolbar butonları (fcode, metin, ikon, ne yapacak) | Yok |
| 8 | Yetki nesnesi | Boş `check_authority` (abap_true döner) |
| 9 | Paket | AGENTS.md "Paketler ve transport" bölümündeki paket |

Kolon listesini aldıktan sonra **tablo halinde göster, onay al, sonra kodu yaz.**

---

## 2. Değişmez kurallar

### Yapı
- Include'lar: `<PROG>_TOP`, `<PROG>_SEL`, `<PROG>_CLD`, `<PROG>_CLI`, `<PROG>_MDL`.
- Sınıflar: `lcl_main` (tüm iş mantığı) ve `lcl_event_receiver` (sadece ALV event'lerini yakalar, işi `go_main`'e devreder).
- ALV: `cl_gui_docking_container` + `cl_gui_alv_grid`, dynpro **0100**, GUI status **STATUS_0100**, title **TITLE_0100**.
- MDL içinde **sadece** `go_main->...( )` çağrısı olur. MDL'de iş mantığı, SELECT, FORM yok.
- Kaydet / doğrula / sil / mail gönder vb. her şey `lcl_main` metodu.
- `FORM` / `PERFORM` kullanma.

### Davranış
- **Salt okunur rapor:** veri yoksa mesaj ver (`TYPE 'S' DISPLAY LIKE 'E'`), ALV **açma**.
- **Editable rapor:** veri olmasa da ALV **her zaman açılır**.
- Field catalog: tüm alanlar varsayılan **görünür**. Gizlenecekler `CASE` içinde **tek tek** `no_out = abap_true`. `WHEN OTHERS. no_out = abap_true.` **YASAK.**
- Field catalog özellikleri (edit, checkbox, F4, hotspot) rapora özeldir; sadece istenen alana ver.
- Layout: `cwidth_opt`, `zebra`, `sel_mode = 'A'`, `grid_title`; variant: `is_variant-report = sy-repid`, `i_save = 'A'`.

### Kodlama
- `'X'` yerine `abap_true` / `abap_false`.
- Modern syntax: inline `DATA(...)`, `VALUE #( )`, `REDUCE`, `FOR ... IN`, `FIELD-SYMBOL` + `ASSIGNING`.
- `SELECT *` yok, alanları tek tek yaz. LOOP içinde SELECT yok.
- `FOR ALL ENTRIES` öncesi her zaman `IS NOT INITIAL` kontrolü; driver tablo önce doldurulur.
- Anahtar okuma → `HASHED TABLE`; `LOOP ... WHERE` → `SORTED TABLE`.
- `READ TABLE ... BINARY SEARCH` "ilk kayıt" garantisi vermez; ilk kayıt gerekiyorsa sıralı tabloda `LOOP ... WHERE ... EXIT`.
- Toplu işlem: `MODIFY ... TRANSPORTING ... WHERE`, `DELETE ... WHERE` tercih et.
- Mesaj ve başlıklar text symbol (`TEXT-xxx`); seçim ekranı metinleri `set_selection_texts` içinde text symbol'den atanır.
- Open SQL sözdizimini sistemin sürümüne göre seç: 7.40 SP05+ ise `@` host değişkenleri, değilse klasik sözdizimi. Emin değilsen sistemde mevcut bir programa bak veya kullanıcıya sor.
- Virgüllü sayılar (`"137,26"`) sayıya çevrilmeden önce `REPLACE ',' WITH '.'`.

---

## 3. İskelet

Boş rapor iskeleti (3.1 ana program, 3.2 TOP, 3.3 SEL, 3.4 CLD, 3.5 CLI, 3.6 MDL) `AbapTemplates/report-skeleton.md` dosyasındadır. **Yalnızca yeni rapor yazarken** oku; var olan raporu düzeltirken okunmaz (programın mevcut yapısına uyulur). Yeni raporda iskelete birebir uyulur.

---

## 4. Ekran ve GUI ayarları

**Ekran 0100** — Tip: Normal. Element listesinde OK alanı: `GV_OKCODE`. Layout boş (docking container ekranı kaplar).

```abap
PROCESS BEFORE OUTPUT.
  MODULE status_0100.

PROCESS AFTER INPUT.
  MODULE exit_command_0100 AT EXIT-COMMAND.
  MODULE user_command_0100.
```

**GUI Status `STATUS_0100`** (Normal ekran) — fonksiyon tuşları:
| Tuş | Fcode | Tip |
|-----|-------|-----|
| Geri (F3) | `BACK` | E |
| Çıkış (Shift+F3) | `EXIT` | E |
| İptal (F12) | `CANCEL` | E |

**Title `TITLE_0100`**: rapor başlığı.

---

## 5. Text symbol listesi (minimum)

| Id | Metin |
|----|-------|
| B01 | Seçim Kriterleri |
| T01 | ALV başlığı |
| M01 | Seçim kriterlerine uygun veri bulunamadı |
| M02 | Bu işlem için yetkiniz bulunmamaktadır |
| M03 | Lütfen en az bir satır seçiniz |
| Q00 | Onay |
| Q98 | Evet |
| Q99 | Hayır |
| S01… | Seçim ekranı alan metinleri |
| C01… | Kolon başlıkları (DDIC başlığı yetmiyorsa) |

---

## 6. Teslim (ajan akışında)

1. PLAN aşamasında §1'deki bilgiler tek seferde toplanır; ALV kolonları tablo halinde gösterilip onay alınır.
2. Plan; include listesi, text symbol listesi (§5 + rapora özel), ekran 0100 ve GUI status için manuel adımlar ve varsayımlar ("kontrol etmen gerekenler") ile birlikte sunulur.
3. Onaydan sonra `AbapRules/adt-write-flow.md` akışıyla sisteme yazılır:
   1. Include'lar (`PROG/I`): `<PROG>_TOP`, `<PROG>_SEL`, `<PROG>_CLD`, `<PROG>_CLI`, `<PROG>_MDL`
   2. Ana program (`PROG/P`)
   3. Text symbol'ler (`abapfs_manage_text_elements`, `category: "symbols"`)
   4. Aktivasyon: include'lar ve ana program tek `activate` çağrısında
4. Ekran 0100 ve `STATUS_0100` / `TITLE_0100` §4'teki bilgilerle **manuel adım** olarak kullanıcıya verilir (SE51 / SE41).
5. Kullanılmayan metot/olay (ör. salt okunur raporda `on_data_changed`, `cellstyle`) PLAN'da sorulur; kullanıcı "temizle" derse çıkarılır, aksi halde iskelette kalır.
6. Raporlarda Object ID kullanılmaz; başlık §3.1'deki biçimdedir (Açıklama / Geliştirici / Tarih).
