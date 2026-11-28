//! File log + diagnostics.
use std::io::Write;
use std::path::PathBuf;

const MAX_BYTES: u64 = 512 * 1024;

fn file() -> PathBuf {
    crate::store::dir().join("app.log")
}

fn stamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn log(line: &str) {
    let _ = std::panic::catch_unwind(|| {
        let p = file();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if std::fs::metadata(&p).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
            let _ = std::fs::rename(&p, p.with_file_name("app.log.old"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = f.write_all(format!("{}  {}\n", stamp(), line).as_bytes());
        }
    });
}

pub fn tail(n: usize) -> String {
    let text = std::fs::read(file()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn redact(line: &str) -> String {
    let low = line.to_ascii_lowercase();
    if low.contains("token") || low.contains("password") {
        let at = ["token", "password"].iter().filter_map(|k| low.find(k)).min().unwrap_or(0);
        // keep the timestamp/prefix up to the keyword, hide whatever follows
        let rest = &line[at..];
        let kw_end = rest.find(|c: char| c == ':' || c == '=' || c == ' ').unwrap_or(rest.len());
        return format!("{}{} [redacted]", &line[..at], &rest[..kw_end]);
    }
    line.to_string()
}

fn windows_version() -> String {
    // `ver` prints e.g. "Microsoft Windows [Version 10.0.26100.1]"
    std::process::Command::new("cmd")
        .args(["/C", "ver"])
        .creation_flags_hidden()
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Windows".into())
}

trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
impl Hidden for std::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}

pub fn bundle() -> String {
    let log: Vec<String> = tail(200).lines().map(redact).collect();
    format!(
        "farmwhenIdontplay diagnostics\nVersion: {}\nOS: {}\n\n--- last log lines ---\n{}\n",
        env!("CARGO_PKG_VERSION"),
        windows_version(),
        log.join("\n")
    )
}
