# Yeni sürümü yayına hazırlar: derler, imzalar ve GitHub'a yüklenecek dosyaları tek klasöre koyar.
# Kullanım:  powershell -ExecutionPolicy Bypass -File betikler\yayinla.ps1 -Surum 1.2.0 -Not "Neler değişti"
# Bu, elle yayındır ve yalnızca imza anahtarının olduğu bilgisayarda çalışır. Olağan yol GitHub'dadır: .github\workflows\yayin.yml
# Hiçbir şeyi kendisi yayınlamaz. GitHub CLI (gh) kurulu ve giriş yapılmışsa dosyaları taslak sürüme yükler;
# değilse GitHub sayfasını ve dosya klasörünü açar.
# -YalnizAnahtar: derlemeden, yalnızca imza anahtarını oluşturur (ilk kurulum).
# -Not verilmezse docs\surum-notlari.md içindeki bölüm kullanılır.
# -Sunucu: sap-adt-mcp-tp deposu; tek dosyalık sunucu paketi oradan üretilip sürüme eklenir.
param([string]$Surum, [string]$Not = '', [switch]$YalnizAnahtar, [switch]$SayfaAcma,
    [string]$Sunucu = (Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) 'sap-adt-mcp-tp'))

$ErrorActionPreference = 'Stop'
$kok = Split-Path $PSScriptRoot -Parent
$depo = 'https://github.com/ErenFioriCanavari/AbapMCPKokpit'
$utf8 = New-Object Text.UTF8Encoding $false

# --- İmza anahtarı ---
# Özel anahtar yalnızca bu Windows kullanıcısının anahtar deposundadır ve dışa aktarılamaz; dosyaya yazılmaz.
# Uygulamanın içine yalnızca açık anahtar (crates\kokpit\imza.pub) girer.
$ad = 'SAP-Kokpit-Imza'
$pub = Join-Path $kok 'crates\kokpit\imza.pub'
if (-not [Security.Cryptography.CngKey]::Exists($ad)) {
    if (Test-Path $pub) {
        throw "Bu bilgisayarda imza anahtarı yok, ama crates\kokpit\imza.pub var. Yayın, anahtarın olduğu bilgisayardan yapılmalı. Anahtar kaybolduysa imza.pub silinip yenisi oluşturulur; o zaman herkes yeni sürümü bir kez elle indirir."
    }
    [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, $ad).Dispose()
    Write-Host 'İmza anahtarı oluşturuldu.' -ForegroundColor Green
}
$anahtar = [Security.Cryptography.CngKey]::Open($ad)
$acik = -join ($anahtar.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob) | ForEach-Object { $_.ToString('x2') })
if (-not (Test-Path $pub)) { [IO.File]::WriteAllText($pub, $acik, $utf8) }
elseif ([IO.File]::ReadAllLines($pub).Trim() -notcontains $acik) { throw 'crates\kokpit\imza.pub içinde bu bilgisayardaki imza anahtarı yok.' }
if ($YalnizAnahtar) { return }

# --- Sürüm numarası ---
# 1.7.0 ve öncesinde güncelleme penceresi kaydırılamıyor: uzun not, Güncelle butonunu ekranın dışına iter.
if ($Not.Length -gt 600 -or ($Not -split "`n").Count -gt 10) { throw '-Not en çok 10 satır ve 600 karakter olmalı; ayrıntıyı GitHub sürüm sayfasına yazın.' }
if ($Surum -notmatch '^\d+\.\d+\.\d+$') { throw 'Sürüm 1.2.0 biçiminde olmalı.' }
$cargo = Join-Path $kok 'Cargo.toml'
$metin = [IO.File]::ReadAllText($cargo)
$eski = [regex]::Match($metin, '(?m)^version = "([^"]+)"').Groups[1].Value
if ([version]$Surum -lt [version]$eski) { throw "Sürüm $eski sürümünden küçük olamaz." }
if ($Surum -ne $eski) {
    [IO.File]::WriteAllText($cargo, $metin.Replace("version = `"$eski`"", "version = `"$Surum`""), $utf8)
    $kilit = Join-Path $kok 'Cargo.lock'
    $k = [IO.File]::ReadAllText($kilit)
    foreach ($p in 'kasa', 'kokpit', 'rfc', 'vsp-baslat') {
        $k = [regex]::Replace($k, "(name = `"$p`"\r?\nversion = `")[^`"]+", "`${1}$Surum")
    }
    [IO.File]::WriteAllText($kilit, $k, $utf8)
}

# --- Test, derleme ve paket ---
& (Join-Path $PSScriptRoot 'paketle.ps1') -Not $Not -Sunucu $Sunucu
$cikti = Join-Path $env:LOCALAPPDATA "SAP-Kokpit\surum\v$Surum"

# --- İmza ---
$bayt = [IO.File]::ReadAllBytes((Join-Path $cikti 'surum.json'))
$Not = ($utf8.GetString($bayt) | ConvertFrom-Json).notlar
$imzaci = New-Object Security.Cryptography.ECDsaCng $anahtar
$imzaci.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
$imza = $imzaci.SignData($bayt)
if (-not $imzaci.VerifyData($bayt, $imza)) { throw 'İmza doğrulanamadı.' }
[IO.File]::WriteAllText((Join-Path $cikti 'surum.json.imza'), (-join ($imza | ForEach-Object { $_.ToString('x2') })), $utf8)

# Paketi, kullanıcıların Kokpit'inin yapacağı biçimde doğrula.
$env:KOKPIT_PAKET = $cikti
Push-Location $kok
try {
    cargo test --release --locked -p kokpit paket_dogrulanir -- --ignored
    if ($LASTEXITCODE -ne 0) { throw 'Paket doğrulanamadı, yayınlamayın.' }
} finally { Pop-Location; Remove-Item Env:KOKPIT_PAKET }

Write-Host "`nHazır: $cikti" -ForegroundColor Green
Write-Host "1. Değişiklikleri commit'leyip GitHub'a gönderin."
if (-not $SayfaAcma -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $notDosya = Join-Path $env:TEMP "kokpit-not-$Surum.txt"
    [IO.File]::WriteAllText($notDosya, $Not, $utf8)
    $yuklenecek = 'SAP-Kokpit-Setup.exe', 'Kokpit.exe', 'vsp-baslat.exe', 'sap-adt-mcp.mjs', 'surum.json', 'surum.json.imza' | ForEach-Object { Join-Path $cikti $_ }
    gh release create "v$Surum" @yuklenecek --repo ($depo -replace '^https://github.com/', '') --target main --title $Surum --notes-file $notDosya --draft
    $yuklendi = $LASTEXITCODE -eq 0
    Remove-Item $notDosya
    if ($yuklendi) {
        Write-Host "2. Taslak hazır ve dosyalar yüklendi. Açılan sayfada v$Surum taslağını açıp 'Publish release' deyin."
        Start-Process "$depo/releases"
        return
    }
    Write-Host 'gh ile yüklenemedi; elle yükleyin.' -ForegroundColor Yellow
}
Write-Host "2. Açılan sayfaya klasördeki 6 dosyanın hepsini sürükleyin ve 'Publish release' deyin. Etiket (v$Surum) değişmemeli."
if (-not $SayfaAcma) {
    Start-Process "$depo/releases/new?tag=v$Surum&title=$Surum&body=$([Uri]::EscapeDataString($Not))"
    Start-Process explorer.exe $cikti
}
