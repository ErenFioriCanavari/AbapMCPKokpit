# SAP Kokpit: çalışma kuralları

## Her geliştirmeden önce: yerel depo GitHub ile güncel mi?

Kod taramaya veya değiştirmeye başlamadan önce **mutlaka** denetle:

1. `git fetch --prune`, ardından `git status -sb`.
2. Yerel dal gerideyse ve çalışma alanı temizse `git pull --ff-only` ile güncelle; taramaya ancak ondan sonra başla.
3. Kaydedilmemiş değişiklik varsa veya dallar ayrışmışsa hiçbir şeyi silme, üzerine yazma; durumu kullanıcıya söyle ve nasıl ilerleneceğini sor.
4. GitHub'a ulaşılamıyorsa bunu kullanıcıya söyle; kodun güncel olduğunu varsayma.
