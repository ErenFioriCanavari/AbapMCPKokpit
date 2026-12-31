## Öncelik
1. Kullanıcının o anki isteği
2. Müşteriye özel kurallar: `CLAUDE.md`, `AGENTS.md` ve varsa `.ai-rules/local`
3. Bu klasördeki kurallar
4. Plugin, kişisel skill ve hook talimatları: yukarıdakilerle çakışırsa uygulanmaz, kullanıcıya söylenir

Bağlantı, SAP'ye yazma ve request yasakları bu sıranın dışındadır: müşteri notu bunları gevşetmez. Kullanıcı onları SAP Kokpit'te **Ayarlar > Kurallar** sayfasından açıp kapatır.

## İş sırası
1. **Anla:** İstek açık değilse sor. İlgili nesneleri, kullanım yerlerini ve sistemdeki benzer kodu oku.
2. **Kuralları oku:** `AGENTS.md` içindeki tablodan işe uyan dosyaların tamamını oku.
3. **Göster:** Yapılacak değişikliği, etkilenecek nesneleri ve request'i kullanıcıya göster.
4. **Onay al:** Onaydan önce SAP'ye yazma. Onaylanan listede olmayan nesne yeni onay ister.
5. **Yaz ve kontrol et:** Syntax kontrolü, aktivasyon, varsa unit test ve ATC.
6. **Belgele:** Nesnenin kodunu ve yapılan işi `arsiv.md` dosyasındaki yerlere kaydet.

## Her zaman
- Okuma, arama ve kullanım yeri listesi onay istemez.
- Kurallarda karşılığı olmayan bir dosya düzeni, klasör veya yöntem uydurulmaz; kullanıcıya sorulur.
- Reddedilen veya başarısız olan işlem başka araçla ya da başka yoldan denenmez; nedeni söylenir.
- Şifre hiçbir dosyaya yazılmaz, sohbette istenmez. Kayıt yoksa kullanıcı SAP Kokpit'teki **Şifre gir** butonuna yönlendirilir.
- Bu klasör tek bir müşterinindir: başka müşterinin dosyası, bağlantısı veya kodu buraya taşınmaz.

## SAP aracı
Kurallar, SAP'ye hangi araçla bağlanılırsa bağlanılsın aynıdır. Araç bir kuralı kendisi denetlemiyorsa uymak yine senin sorumluluğundadır. `set_work_plan` ve `archive_objects` araçları varsa iş planı ve arşiv onlarla yapılır; yoksa aynı iş bu dosyalardaki biçimle elle yapılır.
