# .ai-state

Ajanların çalışma alanı (SAP Kokpit oluşturur):

- `transport.json` — seçili transport request (sap-developer yazar)
- `tmp/<uygulama>/` — app-sync geçici indirmeleri (iş bitince silinir)
- `backups/<uygulama>/` — app-sync öncesi webapp yedeği (uygulama başına tek yedek)
- `apps/<uygulama>.md` — uygulama ayrıntıları (script → backend, deploy hedefi); SAP Kokpit üretir, ajanlar yalnızca okur

Elle düzenlemeye gerek yoktur. Kimlik bilgisi bu klasöre yazılmaz.
