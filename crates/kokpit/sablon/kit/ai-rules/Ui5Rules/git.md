---
description: UI5 uygulama depolarında git kullanımı
roles: [ui5-geliştirme, inceleme, dokümantasyon]
applies_to: [ui5]
---

# Git (UI5 uygulamaları)

Kurallar `AgentRules/developer.md` §12'dedir. UI5'e özel ekler:

1. Her uygulama klasörü ayrı bir git deposudur; workspace kökü değildir. Komut: `git -C <uygulama> <komut>`.
2. İşe başlamadan `git -C <uygulama> status`. Çalışma alanında başkasına ait değişiklik varsa dokunulmaz; dönüşte listelenir.
3. Commit zamanı:
   - Review gereken işte review bittikten (Kritik bulgular düzeltildikten) sonra.
   - Küçük işte (review atlanan) iş bitince hemen.
4. Yalnızca ajanın değiştirdiği dosyalar tek tek `git -C <uygulama> add <dosya>` ile eklenir.
5. Commit mesajı **tek satır açıklama**dır; önek ve gövde yok: `git -C <uygulama> commit -m "Bildirim ekranına termin tarihi kontrolü eklendi"`.
6. `metadata.xml` güncellemesi ayrı commit: `metadata.xml güncellendi (ZPM_BKM_SRV)`.
7. `push` ve geri alma komutları (`checkout`, `restore`, `reset`, `revert`, `stash`, `clean`) yalnızca kullanıcı onayıyla.
8. `dist/`, `node_modules/`, `.env` commit edilmez (uygulamanın `.gitignore`'u yoksa dönüşte belirtilir).
9. `app-sync` skill'i ile yapılan webapp değişikliği commit edilmez; kullanıcı karar verir.
