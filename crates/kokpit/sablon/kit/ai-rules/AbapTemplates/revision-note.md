---
description: Var olan nesnede yapılan değişiklik için revizyon notu
roles: [abap-geliştirme, inceleme]
applies_to: [ecc, s4]
enforced_by: [REVISION_NOTE]
---

# Revizyon Notu

Var olan bir nesnede (başkasının veya önceden yazılmış) değişiklik yapıldığında, değiştirilen bloğun hemen üstüne eklenir:

```abap
* Tarih: <GG.AA.YYYY> Kullanıcı Adı: <GELİŞTİRİCİ> Açıklama: <kısa açıklama>
```

Örnek:

```abap
* Tarih: 23.11.2026 Kullanıcı Adı: AYILMAZ Açıklama: İş yeri kontrolü eklendi
  IF ls_crhd IS INITIAL.
```

## Kurallar

1. Aynı işte aynı nesnede birden çok blok değişiyorsa her blok için aynı not tekrarlanır.
2. Bu oturumda ajanın kendisinin yeni oluşturduğu nesneye revizyon notu eklenmez.
3. Silinen kod yorum satırına alınmaz; silinir (geçmiş sürüm geçmişindedir). Silme yapılan yere revizyon notu eklenir.
4. Kullanıcı Adı alanı sabittir.
5. Source-based sınıfta (ADT) METHOD satırının dışına yorum satırı kaydedilemez ("The class contains unknown comments which can't be stored"). Bu durumda revizyon notu değiştirilen METHOD'un hemen altına yazılır.
