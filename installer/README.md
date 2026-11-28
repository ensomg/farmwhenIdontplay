# farmwhenIdontplay Windows installer

Script: `farmwhenIdontplay.iss` (Inno Setup 6). Installs per-user (no admin rights) to `%LOCALAPPDATA%\Programs\farmwhenIdontplay`.

## Prerequisites
- Build the release exe first: `target\release\farmwhenidontplay.exe`
- Install Inno Setup 6 (not installed on this machine at time of writing).

## Compile
Default install path is `C:\Program Files (x86)\Inno Setup 6\ISCC.exe`:

```
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" "D:\Projeler\farmwhenIdontplay\installer\farmwhenIdontplay.iss"
```

Output: `installer\out\farmwhenIdontplay-setup-0.1.0.exe`

## Code signing (not signed)
The exe and the setup file are NOT code-signed. Windows SmartScreen may show an "unknown publisher" warning.

To sign with a certificate (.pfx or hardware token), after compiling:

```
signtool sign /fd sha256 /tr <timestamp-url> /td sha256 /f <cert.pfx> "D:\Projeler\farmwhenIdontplay\installer\out\farmwhenIdontplay-setup-0.1.0.exe"
```

Sign the exe as well, before compiling the installer, with the same command pointed at `target\release\farmwhenidontplay.exe`. Use a timestamp server from your certificate provider for `<timestamp-url>`. Keep certificate passwords out of scripts.
