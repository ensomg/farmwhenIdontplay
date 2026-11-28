<div align="center">

<img src="assets/icon256.png" width="112" alt="farmwhenIdontplay logo">

# farmwhenIdontplay

**Your Steam library works while you don't.**

A featherweight Windows tray app that farms Steam playtime and trading-card drops only when you're away — and steps aside the moment you play.

[![Release](https://img.shields.io/github/v/release/ensomg/farmwhenIdontplay?style=for-the-badge&color=1a9fff)](https://github.com/ensomg/farmwhenIdontplay/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/ensomg/farmwhenIdontplay/total?style=for-the-badge&color=a4d007)](https://github.com/ensomg/farmwhenIdontplay/releases)
[![License](https://img.shields.io/github/license/ensomg/farmwhenIdontplay?style=for-the-badge)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0b1118?style=for-the-badge)
![Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=for-the-badge&logo=rust&logoColor=black)

[**Website**](https://ensomg.github.io/farmwhenIdontplay/) · [**Download**](https://github.com/ensomg/farmwhenIdontplay/releases/latest) · [**Report a bug**](https://github.com/ensomg/farmwhenIdontplay/issues/new/choose)

</div>

<div align="center"><img src="docs/screenshot.jpg" width="760" alt="farmwhenIdontplay main window"></div>

---

## Features

| | |
|---|---|
| 🎮 **Smart pause** | Pauses when the Steam window is focused or a real game starts; resumes afterwards. |
| 🃏 **Card farming mode** | Auto-picks games with card drops left, rescans every 30 minutes. |
| 🕒 **Farming hours** | Weekly schedule — run only when you want. |
| 📱 **QR sign-in** | Scan with Steam Mobile, no password. Username/password + Steam Guard also supported. |
| 🔒 **PIN lock** | 4–8 digit PIN protects the app. |
| 📊 **Stats** | Today / last 7 days game-hours chart and activity log. |
| 🎁 **Free packages** | Add free packages with a delay between each request. |
| 🪟 **Tray + mini widget** | Starts with Windows, lives in the tray, keeps the PC awake while farming. |
| 🌍 **Multilingual** | EN, TR, DE, ES, FR, IT, PT, RU, JA, KO, ZH, AR. |

## Install

Download `farmwhenIdontplay-<version>.zip` from [Releases](https://github.com/ensomg/farmwhenIdontplay/releases/latest), extract, then right-click `install.ps1` → *Run with PowerShell* (per-user, no admin rights):

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1 -StartWithWindows -DesktopShortcut
```

> The binaries are not code-signed, so Windows SmartScreen may show an "unknown publisher" warning.

## Usage

1. Launch the app and **scan the QR code** with *Steam Mobile → Steam Guard → Scan a QR code*.
2. Select games in the **Library** tab, or enable **Card farming mode**.
3. Close the window — it keeps running in the **system tray**.

## Privacy & security

- Session data is stored **encrypted with Windows DPAPI**, on your PC only.
- No telemetry, no analytics, no servers operated by this project.
- Optional PIN lock for the UI.

See [SECURITY.md](SECURITY.md) to report a vulnerability.

## Build from source

Requirements: [Rust](https://rustup.rs) (stable, edition 2024) and [Node.js](https://nodejs.org) 20+.

```powershell
cd web; npm install; npm run build; cd ..   # builds the embedded UI
cargo build --release                        # target\release\farmwhenidontplay.exe
.\installer\build-package.ps1                # optional: dist\*.zip
```

Optional setup.exe via Inno Setup 6: see [installer/README.md](installer/README.md).

### Project layout

```
src/        Rust core (Steam connection, farming, tray, storage)
web/        Next.js UI embedded in the executable
i18n/       Translation files
installer/  Inno Setup script + PowerShell packaging
site/       Landing page (deployed to GitHub Pages)
vendor/     Vendored steam-vent
```

## Contributing

Issues and PRs are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). New translations are especially appreciated (`i18n/`).

## Disclaimer

> ⚠️ Hour boosting and bulk free-package activation may violate the **Steam Subscriber Agreement**. Use at your own risk. This project is not affiliated with or endorsed by Valve Corporation.

## License

[MIT](LICENSE)
