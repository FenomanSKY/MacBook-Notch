# [Diubah oleh Gemini - 2026-12-10] Skrip pemaketan rilis MacBook Notch v2.0.0 (Portable ZIP + Installer NSIS + SHA256SUMS)
param(
    [string]$Version = "2.0.0"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$RelDir = Join-Path $Root "target\release"
$DistDir = Join-Path $Root "dist"
$StageDir = Join-Path $DistDir ("MacBook-Notch-v" + $Version + "-win64")
$ZipPath = Join-Path $DistDir ("MacBook-Notch-v" + $Version + "-win64-portable.zip")
$SetupPath = Join-Path $DistDir ("MacBook-Notch-" + $Version + "-x64-setup.exe")
$SumPath = Join-Path $DistDir "SHA256SUMS.txt"

$MainExe = Join-Path $RelDir "macbook-notch.exe"
$GuardExe = Join-Path $RelDir "macbook-notch-guard.exe"

if (-not (Test-Path $MainExe)) {
    throw "macbook-notch.exe belum dibangun. Jalankan 'cargo build --release --workspace' terlebih dahulu."
}
if (-not (Test-Path $GuardExe)) {
    throw "macbook-notch-guard.exe belum dibangun. Jalankan 'cargo build --release --workspace' terlebih dahulu."
}

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
if (Test-Path $SetupPath) { Remove-Item -Force $SetupPath }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item $MainExe (Join-Path $StageDir "macbook-notch.exe")
Copy-Item $GuardExe (Join-Path $StageDir "macbook-notch-guard.exe")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $StageDir "LICENSE")
Copy-Item (Join-Path $Root "README.md") (Join-Path $StageDir "README.md")

Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal

# Bangun installer NSIS (.exe) jika makensis tersedia (termasuk cache lokal Tauri NSIS)
$makensis = @(
    (Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    (Join-Path $env:LOCALAPPDATA "tauri\NSIS\makensis.exe"),
    "C:\Program Files (x86)\NSIS\makensis.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

$hashTargets = @($MainExe, $GuardExe, $ZipPath)
if ($makensis) {
    $nsi = Join-Path $PSScriptRoot "installer.nsi"
    & $makensis "/DVERSION=$Version" "/DSTAGE_DIR=$StageDir" "/DOUT_FILE=$SetupPath" $nsi
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $SetupPath)) {
        throw "NSIS makensis gagal membangun $SetupPath"
    }
    $hashTargets += $SetupPath
    $setupSizeKb = [math]::Round((Get-Item $SetupPath).Length / 1KB, 1)
    Write-Output ("INSTALLER: {0} ({1} KB)" -f $SetupPath, $setupSizeKb)
}

$hashes = $hashTargets | ForEach-Object {
    $h = Get-FileHash -Algorithm SHA256 -Path $_
    "{0}  {1}" -f $h.Hash.ToLowerInvariant(), (Split-Path -Leaf $_)
}
Set-Content -Path $SumPath -Value $hashes -Encoding ASCII

$zipSizeKb = [math]::Round((Get-Item $ZipPath).Length / 1KB, 1)
Write-Output ("PORTABLE:  {0} ({1} KB)" -f $ZipPath, $zipSizeKb)
Get-Content $SumPath
