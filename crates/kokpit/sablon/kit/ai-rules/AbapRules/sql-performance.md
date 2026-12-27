---
description: Open SQL ve iç tablo performans kuralları
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [SELECT_STAR, SELECT_IN_LOOP, FAE_CHECK, CLIENT]
---

# SQL ve Performans

## SQL

1. `SELECT *` yok; alanlar tek tek yazılır. (İstisna: tablonun tüm alanları gerçekten kullanılıyorsa ve bu planda belirtildiyse.)
2. `LOOP` içinde `SELECT` yok; iç içe `SELECT` yok. Veri önce toplu okunur, sonra iç tabloda eşlenir.
3. `FOR ALL ENTRIES` öncesinde sürücü tablo **mutlaka** `IS NOT INITIAL` ile kontrol edilir; boşsa SELECT yapılmaz. Sürücü tablodaki tekrarlar silinir (`SORT` + `DELETE ADJACENT DUPLICATES`).
4. `FOR ALL ENTRIES` sonucu tekrarları siler; anahtar alanların tamamı seçilmezse kayıt kaybı olur. Anahtar alanlar seçime dahil edilir.
5. Mümkünse `JOIN` veya CDS kullanılır; `FOR ALL ENTRIES` son çaredir. Çok tablolu/toplamalı karmaşık sorgu HANA'lı sistemde CDS view'a taşınır (`cds.md` §7).
6. `SELECT SINGLE` tam anahtarla kullanılır; tam anahtar yoksa `SELECT ... UP TO 1 ROWS` + `ORDER BY`.
7. `SELECT SINGLE` / `SELECT` sonrasında `sy-subrc` kontrol edilir.
8. Kullanıcı girdisinden dinamik `WHERE` kurulursa `cl_abap_dyn_prg` ile kaçış yapılır (`AbapRules/security.md`).
9. Released CDS görünümleri (S/4: `I_*`) varsa doğrudan tablo yerine tercih edilir; ECC'de doğrudan tablo kullanılır.
10. `CLIENT SPECIFIED` / `USING CLIENT` kullanılmaz (gerekçesi planda yazılmadıkça).
11. Yazma işlemleri (`INSERT/UPDATE/MODIFY/DELETE`) yalnızca Z tablolarına; standart tablolara doğrudan yazma onay gerektirir (`AgentRules/developer.md` §4).

## İç tablolar

1. Anahtarla tek satır okuma → `HASHED TABLE ... WITH UNIQUE KEY`.
2. `LOOP ... WHERE` ve aralık okuma → `SORTED TABLE`.
3. `READ TABLE ... BINARY SEARCH` "ilk kayıt" garantisi vermez; ilk kayıt gerekiyorsa sıralı tabloda `LOOP ... WHERE ... EXIT`.
4. Toplu işlem: `MODIFY ... TRANSPORTING ... WHERE`, `DELETE ... WHERE`.
5. `LOOP ... INTO` yerine `ASSIGNING FIELD-SYMBOL( )` (satır değişecekse veya geniş satırsa).
6. İç içe `LOOP` kaçınılmazsa iç tablo `SORTED`/`HASHED` olur ve iç döngü `WHERE` ile daraltılır.

## Doğru örnek

```abap
SELECT aufnr, werks, auart
  FROM aufk
  WHERE aufnr IN @s_aufnr
  INTO TABLE @DATA(lt_aufk).

IF lt_aufk IS NOT INITIAL.
  SELECT aufnr, rueck, gmnga
    FROM afko
    FOR ALL ENTRIES IN @lt_aufk
    WHERE aufnr = @lt_aufk-aufnr
    INTO TABLE @DATA(lt_afko).
ENDIF.

DATA lt_afko_h TYPE HASHED TABLE OF ty_afko WITH UNIQUE KEY aufnr.
lt_afko_h = CORRESPONDING #( lt_afko ).
```

## Yanlış örnek

```abap
LOOP AT lt_aufk INTO DATA(ls_aufk).
  SELECT SINGLE * FROM afko INTO @DATA(ls_afko) WHERE aufnr = @ls_aufk-aufnr.
ENDLOOP.
```
