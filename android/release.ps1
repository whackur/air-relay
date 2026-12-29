$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Check-Exit { if ($LASTEXITCODE -ne 0) { throw "Command failed ($LASTEXITCODE)" } }
$env:JAVA_HOME = Split-Path (Split-Path (Get-Command javac.exe).Source)
& python.exe tests/contract.py
Check-Exit
& python.exe test.py
Check-Exit
& .\gradlew.bat --project-cache-dir build/cache :app:assembleRelease
Check-Exit
$inputApk = 'build/app/outputs/apk/release/app-release-unsigned.apk'
if (!(Test-Path $inputApk)) { throw 'Release APK not found' }
$dir = Join-Path $env:LOCALAPPDATA 'AirRelayAndroidSigning'
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
if (!(Test-Path $dir)) {
    $private = New-Object Security.AccessControl.DirectorySecurity
    $private.SetAccessRuleProtection($true,$false)
    $private.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
    [IO.Directory]::CreateDirectory($dir,$private) | Out-Null
}
$acl = Get-Acl $dir
$rules = $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
if (!$acl.AreAccessRulesProtected -or $rules.Count -ne 1 -or $rules[0].IdentityReference -ne $sid -or ((Get-Item $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Unsafe signing directory' }
$key = Join-Path $dir 'release.p12'
$secret = Join-Path $dir 'password.dpapi'
Add-Type -AssemblyName System.Security
$scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
$first = !(Test-Path $key)
if ($first -and !(Test-Path $secret)) {
    $bytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    [IO.File]::WriteAllBytes($secret,[Security.Cryptography.ProtectedData]::Protect($bytes,$null,$scope))
} elseif ($first -or !(Test-Path $secret)) { throw 'Incomplete signing identity; restore from backup' }
$signer = Join-Path $env:ANDROID_HOME 'build-tools\36.0.0\lib\apksigner.jar'
try {
    $env:AIRRELAY_APK_PASS = [Convert]::ToBase64String([Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($secret),$null,$scope))
    if ($first) {
        & keytool.exe -genkeypair -alias airrelay -keystore $key -storetype PKCS12 -storepass:env AIRRELAY_APK_PASS -keyalg RSA -keysize 3072 -validity 15000 -dname 'CN=Air Relay Android'
        Check-Exit
    }
    & java.exe -jar $signer sign --ks $key --ks-pass env:AIRRELAY_APK_PASS --v4-signing-enabled false --out build/AirRelay.apk $inputApk
    Check-Exit
} finally { Remove-Item Env:AIRRELAY_APK_PASS -ErrorAction SilentlyContinue }
& java.exe -jar $signer verify --verbose --print-certs build/AirRelay.apk
Check-Exit
