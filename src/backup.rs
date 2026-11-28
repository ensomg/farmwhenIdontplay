//! Settings backup / restore (secrets are never exported or imported).
use crate::store::Config;
use std::path::PathBuf;

fn path() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE").ok_or("USERPROFILE is not set")?;
    Ok(PathBuf::from(home).join("Documents").join("farmwhenIdontplay-backup.json"))
}

pub fn export(cfg: &Config) -> Result<PathBuf, String> {
    let mut c = cfg.clone();
    c.pass_blob = Default::default();
    c.token_blob = Default::default();
    c.pin_hash = Default::default();
    c.pin_salt = Default::default();
    for a in c.accounts.iter_mut() {
        a.token_blob = Default::default();
    }
    let json = serde_json::to_string_pretty(&c).map_err(|e| format!("Could not serialize settings: {e}"))?;
    let p = path()?;
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&p, json).map_err(|e| format!("Could not write {}: {e}", p.display()))?;
    Ok(p)
}

pub fn import(cfg: &mut Config) -> Result<(), String> {
    let p = path()?;
    let text = std::fs::read_to_string(&p).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("Backup file not found: {}", p.display())
        } else {
            format!("Could not read {}: {e}", p.display())
        }
    })?;
    let mut new: Config = serde_json::from_str(&text).map_err(|e| format!("Invalid backup file: {e}"))?;
    // Keep current login state and secrets.
    new.account = std::mem::take(&mut cfg.account);
    new.pass_blob = std::mem::take(&mut cfg.pass_blob);
    new.token_blob = std::mem::take(&mut cfg.token_blob);
    new.pin_hash = std::mem::take(&mut cfg.pin_hash);
    new.pin_salt = std::mem::take(&mut cfg.pin_salt);
    // Accounts: only merge games/names into accounts that exist locally.
    let imported = std::mem::take(&mut new.accounts);
    let mut merged = std::mem::take(&mut cfg.accounts);
    for m in merged.iter_mut() {
        if let Some(i) = imported.iter().find(|i| i.account.eq_ignore_ascii_case(&m.account)) {
            m.games = i.games.clone();
            m.name = i.name.clone();
        }
    }
    new.accounts = merged;
    *cfg = new;
    Ok(())
}
