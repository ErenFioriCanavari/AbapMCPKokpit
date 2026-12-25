# Bu klasördeki .env dosyasını yükleyip Claude Code'u başlatır.
# Değişkenler yalnızca bu sürece (ve alt süreçlerine) aktarılır, kalıcı olarak kaydedilmez.
$envFile = Join-Path $PSScriptRoot '.env'
if (-not (Test-Path $envFile)) {
    Write-Error ".env bulunamadi: $envFile"
    exit 1
}

foreach ($line in Get-Content $envFile -Encoding UTF8) {
    $line = $line.Trim()
    if ($line -eq '' -or $line.StartsWith('#')) { continue }
    $idx = $line.IndexOf('=')
    if ($idx -lt 1) { continue }
    $name  = $line.Substring(0, $idx).Trim()
    $value = $line.Substring($idx + 1).Trim().Trim('"')
    Set-Item -Path "Env:$name" -Value $value
}

Set-Location $PSScriptRoot
claude @args
