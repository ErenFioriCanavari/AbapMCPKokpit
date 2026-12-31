# Sürüm notları

Kokpit'in güncelleme penceresinde ve GitHub sürüm sayfasında görünen metin. Her sürümün bir `## <sürüm>` bölümü olur: en çok 10 satır ve 600 karakter.

## 1.22.0
- Ayarlar > Plugin ve skiller: hepsi tek yerden, tüm müşteriler için açılıp kapatılır; "Tümünü kapat" düğmesi
- DİKKAT: Plugin ve skill'ler artık varsayılan kapalı. Müşteride seçim yapmadıklarınız ilk açılışta kapanır; dosyalar silinmez, Ayarlar'dan açılır
- Sonradan kurulanlar da kendiliğinden kapanır
- Kurallar: plugin veya skill çelişirse Kokpit kuralları geçerlidir
- Kokpit skill'iyle aynı adlı kişisel skill varsa uyarı verilir

## 1.21.0
- Belgeler ağacı SE80 düzeninde: include'lar programının, fonksiyon modülleri grubunun altında
- SAP'den al: include ana programıyla birlikte gelir; paket adıyla da aranır
- Plugin ve skill'ler Ayarlar > Genel'den tüm müşterilerde varsayılan kapatılabilir; müşteride "Tümünü kapat" düğmesi
- Kullanımda yeni token ile önbellekten okunan ayrı gösterilir
- Sayfalar 1920 piksele kadar yayılır

## 1.20.2
Deneme sürümü: GitHub üzerinden yayın ve otomatik güncelleme deneniyor. Programda işlev değişikliği yok.

## 1.20.1
- ADT'si olmayan sistemler (ör. ECC 6.0) eklenebilir: Sistem ekle > Bağlantı türü > ADT'siz (SOAP-RFC, salt okunur)
- Bu sistemlerde program, fonksiyon, sınıf ve tablo okunur; SAP'ye yazılmaz, değişikliği siz yapıştırırsınız
- Reddedilen giriş uyarısı hangi client olduğunu da söyler
