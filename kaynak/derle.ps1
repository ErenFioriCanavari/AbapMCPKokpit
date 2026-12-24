# SAP Kokpit'i derler ve çalıştırılabilir dosyaları _kokpit\bin klasörüne koyar.
# Kullanım:  powershell -ExecutionPolicy Bypass -File derle.ps1
# Gerekenler: Rust (rustup) ve Microsoft C++ Build Tools.
$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$kaynak = $PSScriptRoot
$bin = Join-Path (Split-Path $kaynak -Parent) 'bin'
$target = 'C:\Users\TeamPro 26\AppData\Local\SAP-Kokpit\target\release'   # .cargo\config.toml ile aynı

Push-Location $kaynak
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'Derleme başarısız.' }
} finally { Pop-Location }

New-Item -ItemType Directory -Force $bin | Out-Null
$kopyalar = @{ 'kokpit.exe' = 'Kokpit.exe'; 'vsp-baslat.exe' = 'vsp-baslat.exe' }
foreach ($k in $kopyalar.Keys) {
    $hedef = Join-Path $bin $kopyalar[$k]
    if (Test-Path $hedef) {
        # Çalışan bir exe'nin üzerine yazılamaz ama adı değiştirilebilir: eskisini kenara al.
        $eski = "$hedef.eski"
        Remove-Item $eski -Force -ErrorAction SilentlyContinue
        try { Rename-Item $hedef $eski -ErrorAction Stop } catch { throw "$($kopyalar[$k]) değiştirilemedi: $_" }
    }
    Copy-Item (Join-Path $target $k) $hedef
    Write-Host "Güncellendi: bin\$($kopyalar[$k])" -ForegroundColor Green
}
# Artık kullanılmayan eski kopyaları temizlemeyi dene (hâlâ çalışıyorsa sonra silinir).
Get-ChildItem $bin -Filter '*.eski' | ForEach-Object { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue }
Write-Host 'Bitti. Açık Kokpit penceresini kapatıp yeniden açın; açık Claude oturumları eski başlatıcıyla çalışmaya devam eder.'
