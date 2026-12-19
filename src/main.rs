//! Floppa Shot - a fast screenshot tool for Windows and Linux, a Snipping Tool replacement without bloat.
//!
//! The app keeps one tiny invisible window alive (so it can react instantly); the capture overlay,
//! the editor and the "copied" popup are separate windows opened only when needed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod editor;
mod fonts;
#[cfg(windows)]
mod hotkey;
mod ipc;
mod ocr;
mod settings;
mod system;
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
    /// automated test: take a screenshot through the normal path, cut a fixed area, save it here, quit
    pub selftest: Option<PathBuf>,
}

fn main() {
    let mut args = Args::default();
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        match a.to_string_lossy().as_ref() {
            "--background" => args.background = true,
            "--capture" | "/clip" => args.capture = true,
            "--updated" => args.updated = true,
            "--selftest" => args.selftest = it.next().map(PathBuf::from),
            "--uninstall" => {
                let _ = system::uninstall();
                return;
            }
            #[cfg(windows)]
            "--watchtest" => {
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

    // one copy at a time: a second start hands its job to the running one
    if args.selftest.is_none() {
        let msg = if args.capture {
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

    let icon = {
        let img = image::load_from_memory(ICON_PNG).map(|i| i.to_rgba8()).ok();
        img.map(|i| std::sync::Arc::new(eframe::egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }))
    };
    // The root window is a 1x1 transparent, click-through window: it keeps the app awake and quick.
    let mut vp = eframe::egui::ViewportBuilder::default()
        .with_title("Floppa Shot service")
        .with_app_id("floppa-shot")
        .with_inner_size([1.0, 1.0])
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
    let options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    let selftest = args.selftest.clone();
    let res = eframe::run_native("Floppa Shot", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))));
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
