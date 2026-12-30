# GitHub'dan yayın için bir kerelik kurulum. Deponun sahibi kendi bilgisayarında çalıştırır:
#   powershell -ExecutionPolicy Bypass -File betikler\yayin-anahtari.ps1
# 1. "yayin" ortamını kurar: yalnızca main dalı kullanabilir ve her yayını onaylayanlardan biri kabul etmelidir.
# 2. Yeni imza anahtarını üretip doğrudan GitHub'a gizli değer olarak koyar. Özel anahtar ekrana veya dosyaya yazılmaz.
# 3. Açık anahtarı crates\kokpit\imza.pub dosyasına ekler; bu değişiklik commit edilip main dalına alınır.
# -Onaylayan: yayını onaylayabilecek GitHub hesapları (en çok 6).   -Yenile: var olan anahtarın yerine yenisini koyar.
param([string[]]$Onaylayan = @('ErenFioriCanavari', 'mucahid-erdogan', 'ozturkberk', 'coraspirin'), [switch]$Yenile)

$ErrorActionPreference = 'Stop'
$depo = 'ErenFioriCanavari/AbapMCPKokpit'
$pub = Join-Path (Split-Path $PSScriptRoot -Parent) 'crates\kokpit\imza.pub'
$OutputEncoding = [Text.Encoding]::ASCII

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { throw 'GitHub CLI yok. Kurmak için: winget install GitHub.cli   Sonra: gh auth login' }
if ((gh api "repos/$depo" -q .permissions.admin) -ne 'true') { throw "Bu hesap $depo deposunun yöneticisi değil. Depo sahibinin hesabıyla 'gh auth login' yapın." }

$kisiler = @($Onaylayan | ForEach-Object {
    $id = gh api "users/$_" -q .id
    if ($LASTEXITCODE -ne 0) { throw "GitHub hesabı bulunamadı: $_" }
    @{ type = 'User'; id = [long]$id }
})
$ortam = @{ wait_timer = 0; prevent_self_review = $false; reviewers = $kisiler; deployment_branch_policy = @{ protected_branches = $false; custom_branch_policies = $true } }
$ortam | ConvertTo-Json -Depth 5 | gh api -X PUT "repos/$depo/environments/yayin" --input - --silent
if ($LASTEXITCODE -ne 0) { throw 'yayin ortamı kurulamadı.' }
$dallar = @(gh api "repos/$depo/environments/yayin/deployment-branch-policies" -q '.branch_policies[].name')
if ($dallar -notcontains 'main') {
    gh api -X POST "repos/$depo/environments/yayin/deployment-branch-policies" -f name=main --silent
    if ($LASTEXITCODE -ne 0) { throw 'yayin ortamı main dalıyla sınırlanamadı.' }
}
Write-Host "yayin ortamı hazır. Onaylayanlar: $($Onaylayan -join ', ')" -ForegroundColor Green

$var = @(gh secret list --repo $depo --env yayin --json name -q '.[].name') -contains 'IMZA_ANAHTARI'
if ($LASTEXITCODE -ne 0) { throw 'Gizli değerler okunamadı.' }
if ($var -and -not $Yenile) { Write-Host 'İmza anahtarı zaten var, değiştirilmedi. Yenisi için: -Yenile'; return }

$p = New-Object Security.Cryptography.CngKeyCreationParameters
$p.ExportPolicy = [Security.Cryptography.CngExportPolicies]::AllowPlaintextExport
# Adsız anahtar Windows deposuna kaydedilmez, yalnızca bu pencerenin belleğindedir. $null olmaz: PowerShell onu boş ada çevirir, anahtar diske yazılır.
$anahtar = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $p)
$acik = -join ($anahtar.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob) | ForEach-Object { $_.ToString('x2') })
[Convert]::ToBase64String($anahtar.Export([Security.Cryptography.CngKeyBlobFormat]::Pkcs8PrivateBlob)) | gh secret set IMZA_ANAHTARI --repo $depo --env yayin
if ($LASTEXITCODE -ne 0) { throw "Anahtar GitHub'a konamadı; imza.pub değişmedi." }
$anahtar.Dispose()

$satirlar = @([IO.File]::ReadAllLines($pub).Trim() | Where-Object { $_ }) + $acik
[IO.File]::WriteAllText($pub, ($satirlar -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
Write-Host 'Anahtar GitHub''da. Şimdi crates\kokpit\imza.pub değişikliğini commit edip main dalına alın.' -ForegroundColor Green
Write-Host 'İlk GitHub yayınından önce bu değişikliği içeren bir sürüm, eski anahtarın olduğu bilgisayardan yayinla.ps1 ile yayınlanmalı.'
