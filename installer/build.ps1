# Compile BoxStreamz en release puis fabrique l'installateur dans dist/.
#   pwsh installer/build.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value
# Dossier de compilation court (les chemins Windows trop longs font échouer certaines crates).
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $env:USERPROFILE 'bx-target' }

cargo build --release
if ($LASTEXITCODE) { throw "cargo build a échoué" }

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\boxstreamz.exe') dist\boxstreamz.exe -Force
$ico = Get-ChildItem (Join-Path $env:CARGO_TARGET_DIR 'release\build') -Recurse -Filter boxstreamz.ico |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
Copy-Item $ico.FullName dist\boxstreamz.ico -Force

$iscc = @(
  (Get-Command iscc -ErrorAction SilentlyContinue).Source,
  "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
  "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 introuvable (winget install JRSoftware.InnoSetup)" }

& $iscc "/DAppVersion=$version" installer\boxstreamz.iss
if ($LASTEXITCODE) { throw "ISCC a échoué" }
Get-Item "dist\BoxStreamz-Setup-$version.exe"
