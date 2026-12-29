$ErrorActionPreference = 'Stop'
$homeDir = Join-Path $env:USERPROFILE '.air-relay'
New-Item -ItemType Directory -Force $homeDir | Out-Null
$key = Join-Path $homeDir 'pc.key'
$cert = Join-Path $homeDir 'pc-cert.pem'
$asset = Join-Path $PSScriptRoot 'pc-cert.pem'
if (!(Test-Path $key) -and !(Test-Path $cert) -and !(Test-Path $asset)) {
    & openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout $key -out $cert -days 3650 -subj '/CN=Air Relay' -addext 'subjectAltName=DNS:air-relay.local'
    if ($LASTEXITCODE) { throw 'Certificate generation failed' }
}
if (!(Test-Path $key) -or !(Test-Path $cert)) { throw 'Incomplete identity. Restore your local key and certificate.' }
if (Test-Path $asset) {
    if ((Get-FileHash $cert).Hash -ne (Get-FileHash $asset).Hash) { throw 'Different PC identity. Refusing to overwrite.' }
} else { Copy-Item $cert $asset }
Write-Output 'Air Relay PC identity ready.'
