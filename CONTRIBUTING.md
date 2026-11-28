# Contributing

Thanks for helping out!

## Setup
See *Build from source* in the [README](README.md). The UI lives in `web/`, the native app in `src/`.

## Guidelines
- Keep PRs small and focused; describe what and why.
- Run `cargo build --release` and `cd web && npm run build` before opening a PR.
- Don't add telemetry or network calls other than to Steam.
- Never commit credentials, session files or personal Steam data.

## Translations
Translation files are in `i18n/` (one JSON per language, keyed like `en.json`). Copy `en.json`, translate every string keeping placeholders such as `{n}` and `{name}` intact, and open a PR.

## Reporting bugs
Use the issue templates. Include app version, Windows version and the activity log (remove personal info).
