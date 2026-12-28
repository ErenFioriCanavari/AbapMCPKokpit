# Renksiz VS Code, tüm paketler, plugin ve skill anahtarları (onaylandı)

**Neden:** VS Code pencereleri istenirse boyanmasın; paket kısıtı istenmeyen müşteride liste zorunlu olmasın; bir plugin müşteri kurallarını ve ajanları ezebiliyor, müşteri bazında kapatılabilsin.

## 1. Renk
- Ayarlar > Genel: "VS Code pencerelerini müşteri rengine boya" (varsayılan açık, bütün müşteriler).
- Kapalı: başlık/durum çubuğu renk anahtarları workspace dosyalarından kaldırılır, yenilere yazılmaz. Başka ayara dokunulmaz.
- Renk workspace ayarında `sapKokpit.color` olarak da saklanır; Kokpit onu kullanır, anahtar açılınca geri yazılır.

## 2. Tüm paketler
- Bağlantı kartındaki "İzinli paketler" satırında ve yeni sistem penceresinde seçenek; seçiliyken paket kutusu pasif. Açarken onay istenir.
- vsp: `--allowed-packages` kaldırılır. sap-adt: `packages.allow = ["*"]` (müşterinin bütün bağlantıları). Public Cloud: yok.
- Salt okunur ve diğer kurallar aynen geçerli.

## 3. Plugin ve skiller sekmesi
- Müşteri sayfasında; plugin listesi (skill/ajan/hook sayısıyla), kişisel ve klasör skill'leri.
- Yazılan yer: müşteri `.claude/settings.local.json` (`enabledPlugins`, `skillOverrides`), önce yedek.
- Plugin skill'i tek başına kapatılamaz. claude.ai'den eşitlenen tekil skill'ler kapanmıyorsa "buradan kapatılamaz" görünür.
- Doğrulanacak: kapalı plugin'in hook'u çalışmıyor.

## Yaklaşımlar
Her madde için tek makul yol görüldü (Claude Code'un kendi ayar dosyası; sunucuların mevcut paket ayarı).
