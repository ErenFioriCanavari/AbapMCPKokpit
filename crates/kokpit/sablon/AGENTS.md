<!-- KOKPIT:KOK - SAP Kokpit ana klasörü bu satırdan tanır, silmeyin -->
# MCP Ana Klasörü

Bu klasörün altındaki her klasör bir müşteri / SAP sistemidir. `_` ile başlayan klasörler müşteri değildir; `_kokpit`, SAP Kokpit'in ayarları ve yedekleridir.

- Müşteri işinde önce o müşterinin klasöründeki `AGENTS.md` okunur; uyulacak kural dosyalarının yolları oradadır.
- Bir pencerede yalnızca tek bir müşteri klasörü açılır.
- Bir müşterinin dosyaları, bağlantısı veya kodu başka bir müşteri klasörüne taşınmaz, kopyalanmaz.
- Yeni sistem, client, paket, renk ve şifre SAP Kokpit'ten yönetilir.
- Şifreler Windows kasasındadır. Şifre hiçbir dosyaya (`.env`, `.mcp.json`) yazılmaz, sohbette istenmez. Kayıt yoksa kullanıcı SAP Kokpit'teki **Şifre gir** butonuna yönlendirilir.
