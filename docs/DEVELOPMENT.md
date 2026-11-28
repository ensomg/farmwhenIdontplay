# Development notes

## Architecture
- **Core** (`src/core.rs`): one single-threaded tokio loop. The account shown in the UI is the *active* account;
  every other saved account is a background `Worker` (`src/workers.rs`) with its own Steam session and game list,
  so any number of accounts can farm at the same time. All games of a session go out in one message.
- **UI** (`web/app`): Next.js static export embedded with rust-embed, talking to the core over wry IPC.
- **Custom title**: Steam only honours the fixed non-Steam game id (`NON_STEAM_ID`) plus `game_extra_info`.
- **Web features** (card scan, inventory) need a *web* access token minted from the stored refresh token
  (`web_cookie`); the refresh token itself is not accepted as a `steamLoginSecure` cookie.

## Tests
```powershell
cargo test                               # unit tests: parsers, schedule, accounts, workers, PIN, backup, config
cargo test -- --ignored --nocapture      # live checks against Steam using the session saved by the app
```
Useful live tests: `live_qr_challenge_and_poll`, `live_saved_session_shows_custom_name`, `live_web_features`,
`live_worker_pipeline_with_two_parallel_sessions`, `live_hours_actually_register` (plays one free game for ~4 min),
`live_friend_request_reports_steams_answer` (uses a non-existent name, nobody is contacted),
`live_own_persona_state` (what Steam itself reports as this account's current game).

The **debug** build supports `FWIDP_EVAL=<path>`: JS written to `<path>.in` runs in the real WebView and the JSON
result appears in `<path>.out`. It is compiled out of release builds and was used for end-to-end tests of the
native IPC, settings persistence, PIN, backup, mini window and startup entry.

## Gotchas
- Steam shows one in-game title per account: another session farming the same account wins the profile display.
- Undecorated windows are not clamped by the OS, so the minimum window size is enforced in `src/main.rs`.
- `web/export` must exist before `cargo build` (run `npm run build` in `web/` first).
