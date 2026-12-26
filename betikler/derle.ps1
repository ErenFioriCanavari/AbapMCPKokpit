# SAP Kokpit'i derler ve çalıştırılabilir dosyaları _kokpit\bin klasörüne koyar.
# Kullanım:  powershell -ExecutionPolicy Bypass -File betikler\derle.ps1
# Gerekenler: Rust (rustup) ve Microsoft C++ Build Tools.
# -Bin: başka bir klasöre kurmak için (ör. deneme).
# -Sunucu: sap-adt-mcp-tp deposu; içindeki dist\sap-adt-mcp.mjs de kurulur (önce orada: npm run bundle).
param(
    [string]$Bin = (Join-Path (Split-Path $PSScriptRoot -Parent) 'bin'),
    [string]$Sunucu = (Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) 'sap-adt-mcp-tp')
)

$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$kok = Split-Path $PSScriptRoot -Parent
$target = Join-Path $env:LOCALAPPDATA 'SAP-Kokpit\target'

# Derleme çıktısı birkaç GB tutar, OneDrive'a senkronize olmasın. Yol bilgisayara özel olduğu için
# .cargo\config.toml burada üretilir (git'e girmez); böylece cargo elle çalıştırılınca da aynı yer kullanılır.
# crt-static: exe, Visual C++ paketi olmayan bilgisayarda da açılsın. remap: kişisel klasör yolu exe'ye girmesin.
$ayar = Join-Path $kok '.cargo\config.toml'
New-Item -ItemType Directory -Force (Split-Path $ayar) | Out-Null
[IO.File]::WriteAllText($ayar, "# derle.ps1 tarafından üretilir.`n[build]`ntarget-dir = `"$($target.Replace('\', '/'))`"`n[target.x86_64-pc-windows-msvc]`nrustflags = ['-Ctarget-feature=+crt-static', '--remap-path-prefix=$env:USERPROFILE=~', '--remap-path-prefix=$kok=kokpit']`n")

# sap-adt sunucu paketi ayrı bir depoda üretilir. Kokpit'teki kural listesi onunla aynı olmalı.
$paket = Join-Path $Sunucu 'dist\sap-adt-mcp.mjs'
if (Test-Path $paket) {
    Copy-Item (Join-Path $Sunucu 'dist\rules-catalog.json') (Join-Path $kok 'crates\kokpit\sablon\rules-catalog.json') -Force
} else { Write-Warning "sap-adt sunucu paketi yok, kurulmayacak: $paket" }

Push-Location $kok
try {
    cargo build --release --locked --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'Derleme başarısız.' }
} finally { Pop-Location }

New-Item -ItemType Directory -Force $Bin | Out-Null
$zaman = Get-Date -Format 'yyyyMMdd-HHmmss'
$kaynak = [ordered]@{ 'Kokpit.exe' = "$target\release\Kokpit.exe"; 'vsp-baslat.exe' = "$target\release\vsp-baslat.exe" }
if (Test-Path $paket) { $kaynak['sap-adt-mcp.mjs'] = $paket }
$dosyalar = @($kaynak.Keys)

# Önce hepsini yanına kopyala: kopyalama başarısız olursa çalışan sürüme hiç dokunulmamış olur.
foreach ($ad in $dosyalar) {
    Copy-Item $kaynak[$ad] (Join-Path $Bin "$ad.yeni") -Force
}

foreach ($ad in $dosyalar) {
    $hedef = Join-Path $Bin $ad
    $yeni = "$hedef.yeni"
    if (-not (Test-Path $hedef)) {
        Rename-Item $yeni $ad
        Write-Host "Kuruldu: $ad" -ForegroundColor Green
        continue
    }
    if ((Get-FileHash $hedef).Hash -eq (Get-FileHash $yeni).Hash) {
        Remove-Item $yeni -Force
        Write-Host "Değişmedi: $ad"
        continue
    }
    # Çalışan bir exe'nin üzerine yazılamaz ama adı değiştirilebilir. Ad zaman damgalıdır:
    # önceki .eski dosyası hâlâ çalışıyor olabilir.
    $eskiAd = "$ad.$zaman.eski"
    Rename-Item $hedef $eskiAd
    try {
        Rename-Item $yeni $ad
    } catch {
        Rename-Item (Join-Path $Bin $eskiAd) $ad
        throw "$ad değiştirilemedi, eski sürüm geri kondu: $_"
    }
    Write-Host "Güncellendi: $ad (önceki sürüm: $eskiAd)" -ForegroundColor Green
}

# Her exe'nin son önceki sürümü geri dönüş için kalır; daha eskileri silinir (çalışan varsa sonraki derlemede).
foreach ($ad in $dosyalar) {
    Get-ChildItem $Bin -Filter "$ad.*.eski" | Sort-Object Name -Descending | Select-Object -Skip 1 |
        ForEach-Object { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue }
}
Write-Host 'Bitti. Açık Kokpit penceresini kapatıp yeniden açın; açık Claude oturumları eski başlatıcıyla çalışmaya devam eder.'
