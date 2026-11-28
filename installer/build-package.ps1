<#
  Builds dist\farmwhenIdontplay-<version>.zip containing the exe, install.ps1 and uninstall.ps1.
  Run `cargo build --release` first.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\farmwhenidontplay.exe'
if (-not (Test-Path $exe)) { throw 'Build the release exe first: cargo build --release' }
$ver = ((Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value)
$stage = Join-Path $root 'dist\stage'
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
Copy-Item (Join-Path $PSScriptRoot 'install.ps1') $stage
Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $stage
@"
farmwhenIdontplay $ver
1. Extract this folder anywhere.
2. Right-click install.ps1 > Run with PowerShell (or: powershell -ExecutionPolicy Bypass -File install.ps1 -StartWithWindows -DesktopShortcut).
Uninstall from Windows Settings > Apps, or run uninstall.ps1 from the install folder.
The exe is not code-signed, so Windows SmartScreen may warn on first run.
"@ | Set-Content (Join-Path $stage 'README.txt')
$zip = Join-Path $root "dist\farmwhenIdontplay-$ver.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
Remove-Item $stage -Recurse -Force
Write-Host "Created $zip"
