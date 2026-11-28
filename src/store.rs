use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use steam_vent::auth::GuardDataStore;

pub fn dir() -> PathBuf {
    let p = PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("farmwhenIdontplay");
    let _ = std::fs::create_dir_all(&p);
    p
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Profile {
    pub name: String,
    pub games: Vec<u32>,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct AccountEntry {
    #[serde(default = "yes")]
    pub farm: bool, // farm this account in the background
    pub account: String,
    pub token_blob: String,
    pub games: Vec<u32>,
    pub name: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Config {
    pub account: String,
    pub pass_blob: String,  // DPAPI protected, hex
    pub token_blob: String, // DPAPI protected refresh token, hex
    pub custom_name: String,
    pub games: Vec<u32>,
    pub auto_resume: bool,
    pub cards_mode: bool,
    pub auto_packages: bool,
    pub remember: bool,
    pub always: bool,
    pub autostart: bool,
    pub boot_visible: bool, // show the window on boot instead of tray-only
    pub keep_awake: bool,
    pub exit_on_close: bool,
    pub resume_launch: bool,
    pub notify_off: bool,
    pub hotkey_off: bool,
    pub sched_on: bool,
    pub sched_start: u16, // minutes from midnight
    pub sched_end: u16,
    pub stop_after: u32, // minutes, 0 = off
    pub cards_then_hours: bool,
    pub auto_accept: bool,
    pub friend_limit: u32, // per day, 0 = default 30
    pub friend_day: i64,
    pub friend_sent: u32,
    pub lang: String,
    pub pin_hash: String,
    pub pin_salt: String,
    pub invisible: bool,   // appear offline (invisible) while farming
    pub promo_watch: bool, // hourly check for new free-to-keep promotions
    pub seen_promos: Vec<u32>,
    pub auto_reply: bool,
    pub reply_text: String,
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: u32,
    pub win_h: u32,
    pub win_max: bool,
    pub i18n: HashMap<String, String>, // native-side UI strings (tray, notifications) in the chosen language
    pub profiles: Vec<Profile>,
    pub accounts: Vec<AccountEntry>,
    pub stats: HashMap<u32, u64>, // total idled seconds per game
    pub days: HashMap<String, u64>, // day number -> game-seconds
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(dir().join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string(self) {
            let _ = std::fs::write(dir().join("config.json"), s);
        }
    }
}

pub fn set_autostart(on: bool, visible: bool) {
    use std::os::windows::process::CommandExt;
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut c = std::process::Command::new("reg");
    if on {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let cmd = if visible { format!("\"{exe}\"") } else { format!("\"{exe}\" --tray") };
        c.args(["add", KEY, "/v", "farmwhenIdontplay", "/t", "REG_SZ", "/d", &cmd, "/f"]);
    } else {
        c.args(["delete", KEY, "/v", "farmwhenIdontplay", "/f"]);
    }
    let _ = c.creation_flags(0x0800_0000).output();
}

// ---- DPAPI ----
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};

pub fn protect(data: &[u8]) -> String {
    unsafe {
        let inb = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        if CryptProtectData(&inb, None, None, None, None, 0, &mut out).is_err() {
            return String::new();
        }
        let s = std::slice::from_raw_parts(out.pbData, out.cbData as usize);
        let hex = s.iter().map(|b| format!("{b:02x}")).collect();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        hex
    }
}

pub fn unprotect(hex: &str) -> Option<Vec<u8>> {
    if hex.is_empty() || hex.len() % 2 != 0 {
        return None;
    }
    let mut bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16))
        .collect::<Result<_, _>>()
        .ok()?;
    unsafe {
        let inb = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&inb, None, None, None, None, 0, &mut out).ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(v)
    }
}

/// Steam Guard machine token store, encrypted with DPAPI.
pub struct GuardStore;

impl GuardStore {
    fn load_map() -> HashMap<String, String> {
        std::fs::read_to_string(dir().join("guard.bin"))
            .ok()
            .and_then(|h| unprotect(h.trim()))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}

impl GuardDataStore for GuardStore {
    type Err = std::io::Error;
    async fn store(&mut self, account: &str, machine_token: String) -> Result<(), Self::Err> {
        let mut m = Self::load_map();
        m.insert(account.to_string(), machine_token);
        let blob = protect(&serde_json::to_vec(&m).unwrap_or_default());
        std::fs::write(dir().join("guard.bin"), blob)
    }
    async fn load(&mut self, account: &str) -> Result<Option<String>, Self::Err> {
        Ok(Self::load_map().get(account).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip() {
        let enc = protect(b"refresh-token-123");
        assert!(!enc.is_empty() && !enc.contains("refresh"));
        assert_eq!(unprotect(&enc).unwrap(), b"refresh-token-123");
        assert!(unprotect("zz").is_none() && unprotect("").is_none());
    }

    #[test]
    fn old_config_files_still_load_with_defaults() {
        let c: Config = serde_json::from_str(r#"{"account":"bob","games":[730,570]}"#).unwrap();
        assert_eq!(c.account, "bob");
        assert_eq!(c.games, vec![730, 570]);
        assert!(!c.always && !c.notify_off && c.pin_hash.is_empty() && c.profiles.is_empty());
    }

    #[test]
    fn config_roundtrips() {
        let mut c = Config::default();
        c.games = vec![1, 2, 3];
        c.profiles.push(Profile { name: "Night".into(), games: vec![5] });
        c.stats.insert(730, 99);
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.games, vec![1, 2, 3]);
        assert_eq!(back.profiles[0].name, "Night");
        assert_eq!(back.stats[&730], 99);
    }

    /// Touches HKCU\...\Run briefly: cargo test autostart_registry -- --ignored
    #[test]
    #[ignore]
    fn autostart_registry_roundtrip() {
        let query = || std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "farmwhenIdontplay"])
            .output().unwrap();
        set_autostart(true, false);
        let out = String::from_utf8_lossy(&query().stdout).to_string();
        println!("{out}");
        let ok_tray = out.contains("--tray");
        set_autostart(true, true);
        let out2 = String::from_utf8_lossy(&query().stdout).to_string();
        let ok_visible = out2.contains("farmwhenidontplay") && !out2.contains("--tray");
        set_autostart(false, false);
        let gone = !query().status.success();
        assert!(ok_tray, "hidden autostart entry missing: {out}");
        assert!(ok_visible, "visible autostart entry wrong: {out2}");
        assert!(gone, "autostart entry was not removed");
    }
}
