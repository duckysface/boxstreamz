# Compile BoxStreamz en release, puis l'installateur (setup/) qui l'embarque.
#   pwsh installer/build.ps1      -> dist/BoxStreamz-Setup-<version>.exe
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
$out = Get-ChildItem (Join-Path $env:CARGO_TARGET_DIR 'release\build') -Directory -Filter 'boxstreamz-*' |
  Where-Object { Test-Path (Join-Path $_.FullName 'out\logo_256.rgba') } |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $out) { throw "icône compilée introuvable" }
Copy-Item (Join-Path $out.FullName 'out\boxstreamz.ico') dist\boxstreamz.ico -Force
Copy-Item (Join-Path $out.FullName 'out\logo_256.rgba') dist\logo_256.rgba -Force

$env:BOXSTREAMZ_EXE = (Resolve-Path dist\boxstreamz.exe).Path
$env:BOXSTREAMZ_ICO = (Resolve-Path dist\boxstreamz.ico).Path
$env:BOXSTREAMZ_RGBA = (Resolve-Path dist\logo_256.rgba).Path
cargo build --release --manifest-path setup/Cargo.toml
if ($LASTEXITCODE) { throw "compilation de l'installateur échouée" }

$setup = "dist\BoxStreamz-Setup-$version.exe"
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\boxstreamz-setup.exe') $setup -Force
Get-Item $setup
