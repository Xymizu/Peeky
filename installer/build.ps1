param([string]$Version = "0.1.0")

$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$makensis = Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"
if (-not (Test-Path $makensis)) {
    throw "NSIS tidak ditemukan: install NSIS dulu (winget install NSIS.NSIS)."
}

Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release gagal" }
    New-Item -ItemType Directory -Force dist | Out-Null
    Push-Location $PSScriptRoot
    try {
        & $makensis "/DVERSION=$Version" "peeky.nsi"
        if ($LASTEXITCODE -ne 0) { throw "makensis gagal" }
    } finally {
        Pop-Location
    }
    Write-Host "Installer: $(Join-Path $root "dist\Peeky-Setup-$Version.exe")"
} finally {
    Pop-Location
}
