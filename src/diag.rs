//! A short log of what happens on each key press, so a missed press can be traced on the user's own PC.
//! Written to %APPDATA%\FloppaShot\keys-log.txt (kept under 300 KB: the older half is dropped).

use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

pub fn log(msg: impl AsRef<str>) {
    let _g = LOCK.lock();
    let dir = crate::settings::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("keys-log.txt");
    if std::fs::metadata(&path).map(|m| m.len() > 300_000).unwrap_or(false) {
        if let Ok(s) = std::fs::read_to_string(&path) {
            let half = s.len() / 2;
            let cut = s[half..].find('\n').map(|i| half + i + 1).unwrap_or(half);
            let _ = std::fs::write(&path, &s[cut..]);
        }
    }
    let t = chrono::Local::now().format("%H:%M:%S%.3f");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{t} {}", msg.as_ref());
    }
}
