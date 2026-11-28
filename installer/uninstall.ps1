<#
  Removes farmwhenIdontplay. Your settings in %APPDATA%\farmwhenIdontplay are kept unless -RemoveData is given.
#>
param(
  [string]$StartMenuDir = (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'),
  [string]$DesktopDir = [Environment]::GetFolderPath('Desktop'),
  [switch]$RemoveData
)
$ErrorActionPreference = 'SilentlyContinue'
$name = 'farmwhenIdontplay'
$installDir = Split-Path -Parent $MyInvocation.MyCommand.Path

Get-Process 'farmwhenidontplay' | Stop-Process -Force
Start-Sleep -Milliseconds 500

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name $name
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name" -Recurse
Remove-Item (Join-Path $StartMenuDir "$name.lnk")
Remove-Item (Join-Path $DesktopDir "$name.lnk")
if ($RemoveData) { Remove-Item (Join-Path $env:APPDATA $name) -Recurse -Force }

# this script lives in the install folder, so delete the folder after the shell has exited
$cmd = "ping 127.0.0.1 -n 2 >nul & rmdir /s /q `"$installDir`""
Start-Process cmd.exe -ArgumentList "/c $cmd" -WindowStyle Hidden
Write-Host 'Uninstalled.'
