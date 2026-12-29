//! Floppa Shot - a fast screenshot tool for Windows and Linux, a Snipping Tool replacement without bloat.
//!
//! The app keeps one tiny invisible window alive (so it can react instantly); the capture overlay,
//! the editor and the "copied" popup are separate windows opened only when needed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod diag;
mod editor;
mod fonts;
#[cfg(windows)]
mod hotkey;
mod ipc;
#[cfg(target_os = "linux")]
mod clipboard_linux;
#[cfg(target_os = "linux")]
mod linuxtray;
mod ocr;
mod record;
mod settings;
mod system;
#[allow(dead_code)]
mod traymenu;
#[cfg(target_os = "linux")]
mod toast_linux;
#[cfg(target_os = "linux")]
mod tray_linux;
#[cfg(target_os = "linux")]
mod traymenu_linux;
mod update;

use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon256.png");

#[derive(Clone, Debug, Default)]
pub struct Args {
    /// start quietly in the tray (Windows autostart)
    pub background: bool,
    /// take a screenshot right away
    pub capture: bool,
    /// open this picture in the editor
    pub open: Option<PathBuf>,
    pub updated: bool,
    /// open the settings and look for a new version (the tray menu on Linux)
    pub check_updates: bool,
    /// automated test: take a screenshot through the normal path, cut a fixed area, save it here, quit
    pub selftest: Option<PathBuf>,
    /// pick an area and record it
    pub record: bool,
    /// automated test: record 3 seconds of the screen into this file, quit
    pub rectest: Option<PathBuf>,
}

fn main() {
    let mut args = Args::default();
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        match a.to_string_lossy().as_ref() {
            "--background" => args.background = true,
            "--capture" | "/clip" => args.capture = true,
            "--record" => args.record = true,
            "--rectest" => args.rectest = it.next().map(PathBuf::from),
            "--updated" => args.updated = true,
            "--check-updates" => args.check_updates = true,
            #[cfg(target_os = "linux")]
            "--tray" => {
                tray_linux::run();
                return;
            }
            #[cfg(target_os = "linux")]
            "--hold-clipboard" => {
                clipboard_linux::hold(&it.next().map(|k| k.to_string_lossy().to_string()).unwrap_or_default());
                return;
            }
            #[cfg(target_os = "linux")]
            "--popuptest" => {
                // automated test: copies a picture like a screenshot and shows the popup, without any window
                let Ok(img) = image::open(PathBuf::from(it.next().unwrap_or_default())) else { return };
                let img = img.to_rgba8();
                let copied = clipboard_linux::Holder::default().image(&img);
                let card = toast_linux::Card { thumb: image::imageops::thumbnail(&img, 330, 330 * img.height() / img.width().max(1)), title: "Copied and saved".into(), sub: "Click to mark it up or copy the text".into(), folder: true };
                let (tx, rx) = std::sync::mpsc::channel();
                let h = toast_linux::show(card, 6, move || drop(tx.send(())));
                let _ = rx.recv();
                println!("popuptest: copied={copied} place={} end={:?}", toast_linux::supported(), h.result());
                return;
            }
            #[cfg(target_os = "linux")]
            "--save-clipboard" => {
                // automated test: the picture in the clipboard as a file
                match clipboard_linux::save_current(&PathBuf::from(it.next().unwrap_or_default())) {
                    Ok((w, h)) => println!("clipboard: {w}x{h}"),
                    Err(e) => println!("clipboard: {e}"),
                }
                return;
            }
            "--selftest" => args.selftest = it.next().map(PathBuf::from),
            "--uninstall" => {
                let _ = system::uninstall();
                return;
            }
            #[cfg(windows)]
            "--standin" => {
                // CI only: a copy named ScreenClippingHost.exe stands in for Windows' capture screen
                std::thread::sleep(std::time::Duration::from_secs(60));
                return;
            }
            #[cfg(windows)]
            "--watchtest" => {
                if let Some(n) = it.next() {
                    let _ = hotkey::WATCH_NAME.set(n.to_string_lossy().to_ascii_lowercase());
                }
                // waits for a freshly started ScreenClippingHost.exe, closes it, reports success
                hotkey::start_watch(|| {
                    let _ = std::fs::write("watchtest.txt", "ok");
                    std::process::exit(0);
                });
                std::thread::sleep(std::time::Duration::from_secs(30));
                let _ = std::fs::write("watchtest.txt", "failed");
                std::process::exit(1);
            }
            #[cfg(windows)]
            "--hooktest" => {
                let ok = hotkey::selftest();
                let _ = std::fs::write("hooktest.txt", if ok { "ok" } else { "failed" });
                std::process::exit(if ok { 0 } else { 1 });
            }
            #[cfg(windows)]
            "--traymenutest" => {
                // CI only: opens the tray menu at the bottom right with the mouse over the first item, for a screenshot
                use std::sync::Arc;
                use traymenu::Item;
                let items = ["New Screenshot", "New Screen Recording", "Show Floppa Shot", "Check For Updates", "Exit"]
                    .iter()
                    .enumerate()
                    .map(|(i, l)| Item { label: l.to_string(), line_above: i == 3 })
                    .collect();
                traymenu::show(1700, 1000, items, Arc::new(|_| {}));
                std::thread::sleep(std::time::Duration::from_secs(8));
                return;
            }
            "--version" => {
                println!("Floppa Shot {VERSION}");
                return;
            }
            // Windows' own capture link, redirected to Floppa Shot
            other if other.to_ascii_lowercase().starts_with("ms-screenclip:") => args.capture = true,
            other if !other.starts_with("--") => args.open = Some(PathBuf::from(a)),
            _ => {}
        }
    }
    update::cleanup();
    if let Some(p) = args.rectest.clone() {
        // records the screen for 3 seconds without any window, then checks the file
        let area = capture::grab().map(|s| s.monitor).unwrap_or_default();
        let area = capture::PRect { x: area.x + 10, y: area.y + 10, w: 640, h: 360 };
        let r = record::start(area, p.clone(), 30, true);
        std::thread::sleep(std::time::Duration::from_secs(3));
        match r.stop() {
            Ok(f) => {
                let n = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
                println!("rectest: {} bytes in {}", n, f.display());
                std::process::exit(if n > 2_000 { 0 } else { 1 });
            }
            Err(e) => {
                eprintln!("rectest: {e}");
                let _ = std::fs::write(p.with_extension("err"), e);
                std::process::exit(1);
            }
        }
    }

    // one copy at a time: a second start hands its job to the running one
    if args.selftest.is_none() {
        #[cfg(target_os = "linux")]
        if settings::Settings::load().tray_icon {
            tray_linux::ensure();
        }
        let msg = if args.check_updates {
            vec![PathBuf::from("::updates")]
        } else if args.record {
            vec![PathBuf::from("::record")]
        } else if args.capture {
            vec![PathBuf::from("::capture")]
        } else if let Some(p) = &args.open {
            vec![p.clone()]
        } else if args.background {
            vec![PathBuf::from("::background")]
        } else {
            vec![PathBuf::from("::focus")]
        };
        if ipc::send_to_running(&msg) {
            return;
        }
    }

    #[cfg(target_os = "linux")]
    if args.selftest.is_none() && !system::status().installed {
        linuxtray::window_icon("floppa-shot", "Floppa Shot", ICON_PNG); // the taskbar icon of a copy that isn't installed
    }
    let icon = {
        let img = image::load_from_memory(ICON_PNG).map(|i| i.to_rgba8()).ok();
        img.map(|i| std::sync::Arc::new(eframe::egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }))
    };
    // The root window is a 1x1 transparent, click-through window: it keeps the app awake and quick.
    let mut vp = eframe::egui::ViewportBuilder::default()
        .with_title("Floppa Shot service")
        .with_app_id("floppa-shot")
        // Wayland refuses a window under 2 wide (the app then does not start at all)
        .with_inner_size(if cfg!(windows) { [1.0, 1.0] } else { [2.0, 2.0] })
        .with_position([0.0, 0.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(false);
    if let Some(i) = icon {
        vp = vp.with_icon(i);
    }
    // without Wayland the graphics card draws (window/)
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && system::graphics_memory_is_low() {
        // Nothing runs in this process yet, so nobody else reads the environment
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
        eprintln!("the graphics card's memory is nearly full: drawing with the processor this time");
    }
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    let selftest = args.selftest.clone();
    let res = floppa_window::open("Floppa Shot", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))));
    ipc::clear();
    if let Err(e) = res {
        // a windowed app has no console: leave the reason in a file
        let msg = format!("Floppa Shot couldn't start: {e}\n");
        eprint!("{msg}");
        let _ = std::fs::create_dir_all(settings::config_dir());
        let _ = std::fs::write(settings::config_dir().join("last-error.txt"), &msg);
        if let Some(p) = selftest {
            let _ = std::fs::write(p.with_extension("err"), &msg);
        }
        std::process::exit(1);
    }
}
