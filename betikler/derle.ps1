# SAP Kokpit'i derler ve kurulum dosyasını (SAP-Kokpit-Setup.exe) üretir.
# Kullanım:  powershell -ExecutionPolicy Bypass -File betikler\derle.ps1
# Gerekenler: Rust (rustup), Microsoft C++ Build Tools ve Inno Setup 6 (winget install JRSoftware.InnoSetup).
# -Cikti: kurulum dosyasının konacağı klasör.
# -Sunucu: sap-adt-mcp-tp deposu; içindeki dist\sap-adt-mcp.mjs pakete girer (önce orada: npm run bundle).
param(
    [string]$Cikti = (Join-Path $env:LOCALAPPDATA 'SAP-Kokpit\kurulum'),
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

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 bulunamadı. Kurmak için: winget install JRSoftware.InnoSetup' }

# sap-adt sunucu paketi ayrı bir depoda üretilir. Kokpit'teki kural listesi onunla aynı olmalı.
$paket = Join-Path $Sunucu 'dist\sap-adt-mcp.mjs'
if (-not (Test-Path $paket)) { throw "sap-adt sunucu paketi yok: $paket (orada: npm run bundle)" }
Copy-Item (Join-Path $Sunucu 'dist\rules-catalog.json') (Join-Path $kok 'crates\kokpit\sablon\rules-catalog.json') -Force

# vsp.exe kendi sayfasından bir kez indirilir; adresi ve özeti Kokpit'in bildiğiyle aynıdır.
$kod = [IO.File]::ReadAllText((Join-Path $kok 'crates\kokpit\src\guncelle.rs'))
$vspUrl = [regex]::Match($kod, 'const VSP_URL: &str = "([^"]+)"').Groups[1].Value
$vspOzet = [regex]::Match($kod, 'const VSP_SHA256: &str = "([^"]+)"').Groups[1].Value
$vspSurum = [regex]::Match($vspUrl, '/download/(v[^/]+)/').Groups[1].Value
if (-not $vspSurum -or $vspOzet.Length -ne 64) { throw 'vsp adresi veya özeti guncelle.rs içinde bulunamadı.' }
$vsp = Join-Path $env:LOCALAPPDATA "SAP-Kokpit\vsp\$vspSurum"
New-Item -ItemType Directory -Force $vsp | Out-Null
$vspExe = Join-Path $vsp 'vsp.exe'
if (-not (Test-Path $vspExe) -or (Get-FileHash $vspExe).Hash -ne $vspOzet) {
    & "$env:SystemRoot\System32\curl.exe" -sSfL --proto '=https' --ssl-revoke-best-effort -o $vspExe $vspUrl
    if ($LASTEXITCODE -ne 0 -or (Get-FileHash $vspExe).Hash -ne $vspOzet) { Remove-Item $vspExe -ErrorAction SilentlyContinue; throw 'vsp.exe indirilemedi veya beklenen dosya değil.' }
}
if (-not (Test-Path (Join-Path $vsp 'LICENSE'))) {
    & "$env:SystemRoot\System32\curl.exe" -sSfL --proto '=https' --ssl-revoke-best-effort -o (Join-Path $vsp 'LICENSE') "https://raw.githubusercontent.com/oisee/vibing-steampunk/$vspSurum/LICENSE"
    if ($LASTEXITCODE -ne 0) { throw 'vsp lisansı indirilemedi.' }
}

Push-Location $kok
try {
    cargo build --release --locked --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'Derleme başarısız.' }
} finally { Pop-Location }

$surum = [regex]::Match([IO.File]::ReadAllText((Join-Path $kok 'Cargo.toml')), '(?m)^version = "([^"]+)"').Groups[1].Value
New-Item -ItemType Directory -Force $Cikti | Out-Null
& $iscc /Q "/DSurum=$surum" "/DKok=$kok" "/DDerleme=$target\release" "/DSunucu=$(Split-Path $paket)" "/DVsp=$vsp" "/DCikti=$Cikti" (Join-Path $PSScriptRoot 'kurulum.iss')
if ($LASTEXITCODE -ne 0) { throw 'Kurulum dosyası oluşturulamadı.' }
Write-Host "Hazır: $(Join-Path $Cikti 'SAP-Kokpit-Setup.exe') ($surum)" -ForegroundColor Green
