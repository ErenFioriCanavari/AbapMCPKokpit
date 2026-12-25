# MCP Ana Klasörü

Genel kurallar (tüm müşteriler): @GENEL_KURALLAR.md

Bu klasörün altındaki her klasör bir müşteri / SAP sistemidir. `_` ile başlayan klasörler müşteri değildir; `_kokpit`, SAP Kokpit uygulamasıdır.

- Bir VS Code penceresinde yalnızca tek bir müşteri klasörü açılır.
- Bir müşterinin dosyalarını, bağlantısını veya kodunu başka bir müşteri klasörüne taşıma ya da kopyalama.
- Yeni sistem, client, paket, renk ve şifre SAP Kokpit'ten yönetilir.
- Şifreler Windows kasasındadır. Şifreyi hiçbir dosyaya (`.env`, `.mcp.json`) yazma, sohbette isteme. Kayıt yoksa kullanıcıyı SAP Kokpit'teki **Şifre gir** butonuna yönlendir.
