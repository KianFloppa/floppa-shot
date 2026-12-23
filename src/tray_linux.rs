//! Linux: the tray icon, with the same menu as on Windows (linuxtray.rs, traymenu_linux.rs).
//!
//! On Linux the desktop itself starts Floppa Shot for each screenshot and it closes again afterwards, so nothing of the
//! app is there to hold an icon. The icon is therefore its own small process (`floppa-shot --tray`) without any window:
//! it only waits, and starts Floppa Shot for whatever is clicked.
use crate::linuxtray::{self, Click};
use crate::traymenu::Item;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

fn exe() -> Option<PathBuf> {
    // after an update Linux calls the running file "... (deleted)": the new one is at the same place without that
    let e = std::env::current_exe().ok()?.display().to_string();
    Some(PathBuf::from(e.strip_suffix(" (deleted)").unwrap_or(&e)))
}

fn start(args: &[&str]) {
    let Some(e) = exe() else { return };
    if let Ok(mut c) = Command::new(e).args(args).stdin(Stdio::null()).spawn() {
        std::thread::spawn(move || c.wait());
    }
}

/// Makes sure the icon is there (a second tray process sees the first one and quits).
pub fn ensure() {
    start(&["--tray"]);
}

/// `floppa-shot --tray`
pub fn run() {
    // one icon: the lock goes away with the process
    let _ = std::fs::create_dir_all(crate::settings::config_dir());
    let Ok(lock) = std::fs::File::create(crate::settings::config_dir().join("tray.lock")) else { return };
    if rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err() {
        return;
    }
    let Ok(img) = image::load_from_memory(crate::ICON_PNG) else { return };
    let img = image::imageops::resize(&img.to_rgba8(), 64, 64, image::imageops::FilterType::Lanczos3);
    // the same words and order as on Windows (app.rs, make_tray)
    let items = || {
        vec![
            Item { label: "New Screenshot".into(), line_above: false },
            Item { label: "New Screen Recording".into(), line_above: false },
            Item { label: "Show Floppa Shot".into(), line_above: false },
            Item { label: "Check For Updates".into(), line_above: true },
            Item { label: "Exit".into(), line_above: false },
        ]
    };
    let on = |c| match c {
        Click::Left | Click::Item(2) => start(&[]),
        Click::Item(0) => start(&["--capture"]),
        Click::Item(1) => start(&["--record"]),
        Click::Item(3) => start(&["--check-updates"]),
        Click::Item(_) => {
            crate::ipc::send_to_running(&[PathBuf::from("::quit")]);
            std::process::exit(0);
        }
    };
    let Some(_tray) = linuxtray::start("floppa-shot", "Floppa Shot", img.into_raw(), 64, 64, Arc::new(items), Arc::new(on)) else { return };
    // a new version (its own update or the system's): go on as that one
    let stamp = || exe().and_then(|e| std::fs::metadata(e).ok()).and_then(|m| m.modified().ok());
    let mine = stamp();
    loop {
        std::thread::sleep(Duration::from_secs(20));
        let now = stamp();
        if now.is_some() && now != mine {
            drop(lock);
            ensure();
            return;
        }
        if !crate::settings::Settings::load().tray_icon {
            return; // switched off in the settings
        }
    }
}
