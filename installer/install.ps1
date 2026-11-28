<#
  farmwhenIdontplay installer (no third-party tools needed).
  Per-user install: copies the exe, adds a Start-menu shortcut, optional desktop shortcut and
  "start with Windows", and registers an entry in Apps & features so it can be uninstalled.

  Usage:  powershell -ExecutionPolicy Bypass -File install.ps1 [-StartWithWindows] [-DesktopShortcut] [-NoLaunch]
#>
param(
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\farmwhenIdontplay'),
  [string]$StartMenuDir = (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'),
  [string]$DesktopDir = [Environment]::GetFolderPath('Desktop'),
  [switch]$StartWithWindows,
  [switch]$DesktopShortcut,
  [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'
$name = 'farmwhenIdontplay'
$exeName = 'farmwhenidontplay.exe'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$srcExe = Join-Path $here $exeName
if (-not (Test-Path $srcExe)) { $srcExe = Join-Path $here '..\target\release\farmwhenidontplay.exe' }
if (-not (Test-Path $srcExe)) { throw "Cannot find $exeName next to the installer." }

# close a running copy so the file can be replaced
Get-Process ($exeName -replace '\.exe$') -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

New-Item -ItemType Directory -Force $InstallDir | Out-Null
Copy-Item $srcExe (Join-Path $InstallDir $exeName) -Force
Copy-Item (Join-Path $here 'uninstall.ps1') (Join-Path $InstallDir 'uninstall.ps1') -Force
$exe = Join-Path $InstallDir $exeName

function New-Shortcut($path) {
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
  $s.TargetPath = $exe
  $s.WorkingDirectory = $InstallDir
  $s.IconLocation = "$exe,0"
  $s.Description = $name
  $s.Save()
}
New-Item -ItemType Directory -Force $StartMenuDir | Out-Null
New-Shortcut (Join-Path $StartMenuDir "$name.lnk")
if ($DesktopShortcut) { New-Shortcut (Join-Path $DesktopDir "$name.lnk") }

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ($StartWithWindows) { Set-ItemProperty -Path $run -Name $name -Value "`"$exe`" --tray" }

# Apps & features entry
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
New-Item -Path $key -Force | Out-Null
$ver = (Get-Item $exe).VersionInfo.ProductVersion
Set-ItemProperty $key DisplayName $name
Set-ItemProperty $key DisplayVersion $(if ($ver) { $ver } else { '0.1.0' })
Set-ItemProperty $key Publisher $name
Set-ItemProperty $key InstallLocation $InstallDir
Set-ItemProperty $key DisplayIcon $exe
Set-ItemProperty $key UninstallString "powershell -ExecutionPolicy Bypass -File `"$(Join-Path $InstallDir 'uninstall.ps1')`" -StartMenuDir `"$StartMenuDir`" -DesktopDir `"$DesktopDir`""
Set-ItemProperty $key NoModify 1 -Type DWord
Set-ItemProperty $key NoRepair 1 -Type DWord

Write-Host "Installed to $InstallDir"
if (-not $NoLaunch) { Start-Process $exe }
