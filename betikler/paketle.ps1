# Sürümü test eder, derler ve imzasız paketi hazırlar. yayinla.ps1 ve GitHub'daki yayın (.github\workflows\yayin.yml) çağırır.
# Sürüm numarası Cargo.toml'dan, not verilmezse docs\surum-notlari.md dosyasından okunur.
param([string]$Not = '', [Parameter(Mandatory)][string]$Sunucu, [string]$Cikti = '')

$ErrorActionPreference = 'Stop'
$kok = Split-Path $PSScriptRoot -Parent
$utf8 = New-Object Text.UTF8Encoding $false
$Surum = [regex]::Match([IO.File]::ReadAllText((Join-Path $kok 'Cargo.toml')), '(?m)^version = "([^"]+)"').Groups[1].Value
$cikti = if ($Cikti) { $Cikti } else { Join-Path $env:LOCALAPPDATA "SAP-Kokpit\surum\v$Surum" }
if (-not $Not) {
    $notlar = [IO.File]::ReadAllText((Join-Path $kok 'docs\surum-notlari.md')).Replace("`r", '')
    $Not = [regex]::Match($notlar, "(?ms)^## $([regex]::Escape($Surum))\n(.*?)(?=^## |\z)").Groups[1].Value.Trim()
    if (-not $Not) { throw "docs\surum-notlari.md içinde '## $Surum' bölümü yok veya boş." }
}
# 1.7.0 ve öncesinde güncelleme penceresi kaydırılamıyor: uzun not, Güncelle butonunu ekranın dışına iter.
if ($Not.Length -gt 600 -or ($Not -split "`n").Count -gt 10) { throw 'Sürüm notu en çok 10 satır ve 600 karakter olmalı; ayrıntıyı GitHub sürüm sayfasına yazın.' }

# --- Test ve derleme ---
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
if (-not (Test-Path (Join-Path $Sunucu 'package.json'))) { throw "sap-adt sunucu deposu bulunamadı: $Sunucu" }
# Önce ekranlar: birkaç saniye sürer, bozuksa uzun testler beklenmez.
foreach ($b in 'dil-denetle.mjs', 'ekran-dene.mjs') {
    node (Join-Path $PSScriptRoot $b)
    if ($LASTEXITCODE -ne 0) { throw "$b sorun buldu, sürüm hazırlanmadı." }
}
Push-Location $Sunucu
try {
    if (git status --porcelain) { throw "$Sunucu içinde commit edilmemiş değişiklik var." }
    # Yayınlanan paket sonradan aynısıyla üretilebilsin: sunucunun hangi commit'ten geldiği kayıtlıdır.
    $beklenen = ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'sunucu.json')) | ConvertFrom-Json).commit
    $bu = git rev-parse HEAD
    if ($bu -ne $beklenen) { throw "sap-adt sunucusu $bu commit'inde, betikler\sunucu.json $beklenen istiyor. Yeni sunucu yayınlanacaksa önce onu GitHub'a gönderip sunucu.json dosyasını güncelleyin." }
    npm test
    if ($LASTEXITCODE -ne 0) { throw 'sap-adt sunucu testleri başarısız, sürüm hazırlanmadı.' }
    npm run -s bundle
    if ($LASTEXITCODE -ne 0) { throw 'sap-adt sunucu paketi oluşturulamadı.' }
} finally { Pop-Location }
New-Item -ItemType Directory -Force $cikti | Out-Null
& (Join-Path $PSScriptRoot 'derle.ps1') -Sunucu $Sunucu -Cikti $cikti
Push-Location $kok
try {
    cargo test --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Testler başarısız, sürüm hazırlanmadı.' }
} finally { Pop-Location }

# --- Paket ---
# Kurulum dosyası yeni kullanıcılar ve 1.8.0 sonrası içindir. Diğer üçünü 1.7 ve öncesinin güncelleyicisi ister;
# o Kokpit yenilenince kurulumu tamamlamayı önerir.
$dosyalar = [ordered]@{}
foreach ($d in 'SAP-Kokpit-Setup.exe', 'Kokpit.exe', 'vsp-baslat.exe', 'sap-adt-mcp.mjs') {
    $hedef = Join-Path $cikti $d
    $kaynak = if ($d -like '*.mjs') { Join-Path $Sunucu "dist\$d" } else { Join-Path $env:LOCALAPPDATA "SAP-Kokpit\target\release\$d" }
    if ($d -ne 'SAP-Kokpit-Setup.exe') { Copy-Item $kaynak $hedef -Force }
    # Kişisel klasör yolu herkese açık dosyaya girmesin.
    $icerik = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($hedef))
    if ($icerik.Contains($env:USERPROFILE) -or $icerik.Contains($env:USERPROFILE.Replace('\', '/'))) { throw "$d içinde kişisel klasör yolu var, yayınlanmamalı." }
    $dosyalar[$d] = (Get-FileHash $hedef -Algorithm SHA256).Hash.ToLower()
}
$json = [ordered]@{ surum = $Surum; notlar = $Not; dosyalar = $dosyalar } | ConvertTo-Json
[IO.File]::WriteAllText((Join-Path $cikti 'surum.json'), $json, $utf8)
Write-Host "Paket hazır, imzasız: $cikti" -ForegroundColor Green
