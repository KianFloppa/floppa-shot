//! The windows: capture overlay (frozen screen, pick an area), the "copied" popup, and the main window
//! (home with history, editor, settings).

use crate::capture::{self, PRect, Shot};
use crate::editor::{self, Doc, Kind, Mark, Tool};
use crate::settings::{Mode, Settings};
use crate::{system, update};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, CornerRadius, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui,
    ViewportBuilder, ViewportCommand, ViewportId,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ACCENT: Color32 = Color32::from_rgb(0xE0, 0x6C, 0x4C);
const OVERLAY_TITLE: &str = "Floppa Shot capture";
const COLORS: [[u8; 4]; 7] = [
    [0xE0, 0x45, 0x45, 255],
    [0xF5, 0xA5, 0x24, 255],
    [0xF2, 0xD7, 0x3A, 255],
    [0x3C, 0xB3, 0x71, 255],
    [0x3B, 0x82, 0xF6, 255],
    [0x11, 0x11, 0x14, 255],
    [0xFF, 0xFF, 0xFF, 255],
];

/// Things other threads (keys, tray, second start) ask for.
#[derive(Clone)]
enum Req {
    Capture,
    Shot(Arc<Shot>),
    Failed(String),
    Home,
    Open(PathBuf),
    Quit,
    /// Win+Shift+R, the tray or "Record": pick an area to record (or stop a running recording)
    Record,
    /// all screens in one picture
    AllShot(Arc<RgbaImage>),
    /// tray menu: Check For Updates (opens Settings, where the answer shows)
    CheckUpdates,
}

/// A screen recording: picked area, then Start, a short countdown, recording, saving.
struct RecSession {
    /// desktop pixels
    area: PRect,
    monitor: PRect,
    thumb: RgbaImage,
    state: RecState,
    sound: bool,
    frames: u32,
    placed: bool,
    border_placed: bool,
}

enum RecState {
    Ready,
    Countdown(Instant),
    Recording(crate::record::Recorder),
    Saving(Receiver<Result<PathBuf, String>>),
}

/// "All screens" mode, read by the key threads
static ALL_SCREENS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Overlay {
    /// this capture's own number: its window gets its own name, so a capture opened right after the last one
    /// never mixes up its window with the old one that is still closing
    n: u64,
    shot: Arc<Shot>,
    tex: Option<egui::TextureHandle>,
    mode: Mode,
    drag: Option<(Pos2, Pos2)>,
    path: Vec<Pos2>,
    placed: bool,
    opened: Instant,
    frames: u32,
    /// picking an area to record instead of a screenshot
    record: bool,
    /// the area picked (picture pixels)
    picked: Option<PRect>,
}

struct Toast {
    thumb: Option<egui::TextureHandle>,
    img: Arc<RgbaImage>,
    path: Option<PathBuf>,
    shown: Instant,
    monitor: PRect,
    placed: bool,
    text: String,
    frames: u32,
    /// a saved screen recording: clicking opens it
    video: Option<PathBuf>,
    /// Wayland: the popup as a layer surface, bottom right (toast_linux.rs)
    #[cfg(target_os = "linux")]
    native: Option<crate::toast_linux::Handle>,
}

struct EditorView {
    doc: Doc,
    path: Option<PathBuf>,
    tex: Option<(u64, egui::TextureHandle)>,
    tool: Tool,
    drawing: Option<Mark>,
    drag: Option<(f32, f32)>,
    ocr: Option<Receiver<Result<String, String>>>,
    ocr_text: Option<Result<String, String>>,
    saved_rev: u64,
    /// None = fit the window; else screen points per picture pixel
    zoom: Option<f32>,
    /// where the picture's middle sits, relative to the middle of the canvas
    pan: egui::Vec2,
    /// zoom asked for by the toolbar or keys: "fit", or a factor
    zoom_req: Option<f32>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Home,
    Editor,
    Settings,
}

pub struct App {
    settings: Settings,
    inbox: Arc<Mutex<Vec<Req>>>,
    overlay: Option<Overlay>,
    toast: Option<Toast>,
    main_open: bool,
    page: Page,
    editor: Option<EditorView>,
    /// a delayed capture: when to take it
    capture_at: Option<Instant>,
    #[cfg(not(target_os = "linux"))]
    clipboard: Option<arboard::Clipboard>,
    #[cfg(target_os = "linux")]
    clipboard: crate::clipboard_linux::Holder,
    message: Option<(String, Instant)>,
    history: Vec<PathBuf>,
    history_tex: Vec<(PathBuf, egui::TextureHandle)>,
    status: system::Status,
    background: bool,
    selftest: Option<PathBuf>,
    /// screenshots the selftest still takes, back to back
    selftest_left: u32,
    overlay_seq: u64,
    egui_ctx: egui::Context,
    selftest_started: Instant,
    upd: Option<update::Info>,
    /// installs by itself, without a restart
    upd_quiet: Option<(update::Info, Receiver<Result<(), String>>)>,
    upd_rx: Option<Receiver<Result<update::Info, String>>>,
    upd_installing: Option<Receiver<Result<PathBuf, String>>>,
    upd_manual: bool,
    upd_message: Option<String>,
    snipping_tool: Option<bool>,
    told_background: bool,
    reopen_after: bool,
    /// frames drawn in the main window since it opened (it's shown after the first one)
    main_frames: u32,
    /// a screenshot is being taken on another thread
    waiting: bool,
    /// the next screenshot is for picking a recording area
    record_next: bool,
    rec: Option<RecSession>,
    /// take an all-screens picture once the overlay is gone
    all_pending: bool,
    screens: i32,
    #[cfg(windows)]
    _tray: Option<tray_icon::TrayIcon>,
}

fn push(inbox: &Arc<Mutex<Vec<Req>>>, ctx: &egui::Context, r: Req) {
    inbox.lock().unwrap().push(r);
    ctx.request_repaint();
}

/// Takes the screenshot on the calling thread (so it's taken the moment the key is pressed) and hands it over.
fn capture_now(inbox: &Arc<Mutex<Vec<Req>>>, ctx: &egui::Context) {
    if ALL_SCREENS.load(std::sync::atomic::Ordering::Relaxed) {
        let r = match capture::grab_all() {
            Ok(i) => Req::AllShot(Arc::new(i)),
            Err(e) => Req::Failed(e),
        };
        push(inbox, ctx, r);
        return;
    }
    let t = Instant::now();
    let r = match capture::grab() {
        Ok(s) => Req::Shot(Arc::new(s)),
        Err(e) => Req::Failed(e),
    };
    crate::diag::log(format!("capture: picture taken in {} ms ({})", t.elapsed().as_millis(), if matches!(r, Req::Shot(_)) { "ok" } else { "failed" }));
    push(inbox, ctx, r);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: crate::Args) -> App {
        let ctx = cc.egui_ctx.clone();
        let mut defs = crate::fonts::definitions("");
        crate::fonts::add_fallbacks(&ctx, &mut defs);
        ctx.set_fonts(defs);
        ctx.set_theme(egui::Theme::Dark);
        let settings = Settings::load();
        ALL_SCREENS.store(settings.mode == Mode::AllScreens, std::sync::atomic::Ordering::Relaxed);
        let inbox: Arc<Mutex<Vec<Req>>> = Arc::new(Mutex::new(Vec::new()));

        // second starts hand their job over
        {
            let (inbox2, ctx2) = (inbox.clone(), ctx.clone());
            let raw: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
            let raw2 = raw.clone();
            crate::ipc::listen(raw, move || {
                let items: Vec<PathBuf> = raw2.lock().unwrap().drain(..).collect();
                for p in items {
                    let s = p.to_string_lossy().to_string();
                    match s.as_str() {
                        "::capture" => {
                            #[cfg(target_os = "linux")]
                            crate::toast_linux::hide_all();
                            capture_now(&inbox2, &ctx2)
                        }
                        "::record" => push(&inbox2, &ctx2, Req::Record),
                        "::background" => {}
                        "::updates" => push(&inbox2, &ctx2, Req::CheckUpdates),
                        "::quit" => push(&inbox2, &ctx2, Req::Quit),
                        "::focus" => push(&inbox2, &ctx2, Req::Home),
                        _ => push(&inbox2, &ctx2, Req::Open(p)),
                    }
                }
            });
        }

        #[cfg(windows)]
        let tray = {
            crate::hotkey::PRINT_SCREEN.store(settings.print_screen, std::sync::atomic::Ordering::Relaxed);
            crate::hotkey::WIN_SHIFT_S.store(settings.win_shift_s, std::sync::atomic::Ordering::Relaxed);
            crate::hotkey::WIN_SHIFT_R.store(settings.win_shift_r, std::sync::atomic::Ordering::Relaxed);
            {
                let (inbox4, ctx4) = (inbox.clone(), ctx.clone());
                crate::hotkey::on_record(move || push(&inbox4, &ctx4, Req::Record));
            }
            let (inbox2, ctx2) = (inbox.clone(), ctx.clone());
            crate::hotkey::start(move || capture_now(&inbox2, &ctx2));
            crate::hotkey::REPLACE_WINDOWS_CAPTURE.store(settings.replace_windows_capture, std::sync::atomic::Ordering::Relaxed);
            let (inbox3, ctx3) = (inbox.clone(), ctx.clone());
            if args.selftest.is_none() {
                crate::hotkey::start_watch(move || capture_now(&inbox3, &ctx3));
            }
            make_tray(&inbox, &ctx)
        };

        let mut app = App {
            settings,
            inbox,
            overlay: None,
            toast: None,
            main_open: false,
            page: Page::Home,
            editor: None,
            capture_at: None,
            #[cfg(not(target_os = "linux"))]
            clipboard: arboard::Clipboard::new().ok(),
            #[cfg(target_os = "linux")]
            clipboard: Default::default(),
            message: None,
            history: Vec::new(),
            history_tex: Vec::new(),
            status: system::status(),
            background: args.background,
            selftest: args.selftest.clone(),
            selftest_left: 3,
            overlay_seq: 0,
            egui_ctx: ctx.clone(),
            selftest_started: Instant::now(),
            upd: None,
            upd_quiet: None,
            upd_rx: None,
            upd_installing: None,
            upd_manual: false,
            upd_message: None,
            snipping_tool: None,
            told_background: false,
            reopen_after: false,
            main_frames: 0,
            waiting: args.capture || args.selftest.is_some(),
            record_next: false,
            rec: None,
            all_pending: false,
            screens: capture::screen_count(),
            #[cfg(windows)]
            _tray: tray,
        };
        app.load_history();
        // an earlier test version registered Windows' capture link; Windows ignores that, so it's removed
        #[cfg(windows)]
        if args.selftest.is_none() {
            let _ = system::set_screenclip_handler(false);
        }
        #[cfg(windows)]
        if app.settings.print_screen && app.status.windows_print_screen && args.selftest.is_none() {
            // otherwise Windows grabs Print Screen before Floppa Shot sees it
            let _ = system::set_windows_print_screen(false);
            app.status = system::status();
        }
        #[cfg(windows)]
        if app.settings.keep_snipping_tool_removed && args.selftest.is_none() {
            std::thread::spawn(|| {
                if system::snipping_tool_installed() {
                    let _ = system::remove_snipping_tool();
                }
            });
        }
        if args.selftest.is_some() {
            // the test goes through the same path as the keys, from another thread
            let (inbox2, ctx2) = (app.inbox.clone(), ctx.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                capture_now(&inbox2, &ctx2);
            });
        } else if args.check_updates {
            push(&app.inbox, &ctx, Req::CheckUpdates);
        } else if args.record {
            push(&app.inbox, &ctx, Req::Record);
        } else if args.capture {
            let (inbox2, ctx2) = (app.inbox.clone(), ctx.clone());
            std::thread::spawn(move || capture_now(&inbox2, &ctx2));
        } else if let Some(p) = args.open {
            app.open_file(&p);
        } else if !args.background {
            app.main_open = true;
        }
        if args.updated {
            app.flash(format!("Updated to Floppa Shot {}.", crate::VERSION));
        }
        if app.settings.auto_update() && args.selftest.is_none() && !packaged() {
            let now = chrono::Utc::now().timestamp();
            if !args.check_updates && now - app.settings.last_update_check > 20 * 3600 {
                app.settings.last_update_check = now;
                app.settings.save();
                let (tx, rx) = channel();
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(update::check());
                    ctx2.request_repaint();
                });
                app.upd_rx = Some(rx);
            }
        }
        app
    }

    fn flash(&mut self, m: String) {
        self.message = Some((m, Instant::now()));
    }

    fn load_history(&mut self) {
        let dir = self.settings.save_dir();
        let mut v: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("png") || x.eq_ignore_ascii_case("jpg")).unwrap_or(false))
                    .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        self.history = v.into_iter().take(24).map(|x| x.1).collect();
        self.history_tex.clear();
    }

    fn open_file(&mut self, p: &PathBuf) {
        match image::open(p) {
            Ok(i) => {
                self.editor = Some(new_editor(i.to_rgba8(), Some(p.clone())));
                self.page = Page::Editor;
                self.main_open = true;
            }
            Err(e) => self.flash(format!("Couldn't open {}: {e}", p.display())),
        }
    }

    #[cfg(target_os = "linux")]
    fn copy_image(&mut self, img: &RgbaImage) -> bool {
        self.clipboard.image(img)
    }

    #[cfg(not(target_os = "linux"))]
    fn copy_image(&mut self, img: &RgbaImage) -> bool {
        let data = arboard::ImageData { width: img.width() as usize, height: img.height() as usize, bytes: std::borrow::Cow::Borrowed(img.as_raw()) };
        match self.clipboard.as_mut() {
            Some(c) => c.set_image(data).is_ok(),
            None => false,
        }
    }

    /// A screenshot was cut: copy it, save it, then show the popup or the editor.
    fn deliver(&mut self, img: RgbaImage, monitor: PRect) {
        if let Some(p) = self.selftest.clone() {
            self.selftest_left = self.selftest_left.saturating_sub(1);
            println!("selftest: screenshot {} done", 3 - self.selftest_left);
            if self.selftest_left == 0 {
                let _ = img.save(&p);
                println!("selftest: saved {}x{} to {}", img.width(), img.height(), p.display());
                std::process::exit(0);
            }
            // the next one right away, like pressing the key again straight after
            self.waiting = true;
            let (inbox, ctx2) = (self.inbox.clone(), self.egui_ctx.clone());
            std::thread::spawn(move || capture_now(&inbox, &ctx2));
            return;
        }
        let copied = self.settings.copy_to_clipboard && self.copy_image(&img);
        let mut path = None;
        if self.settings.auto_save {
            let dir = self.settings.save_dir();
            let _ = std::fs::create_dir_all(&dir);
            let name = chrono::Local::now().format("Screenshot %Y-%m-%d %H%M%S").to_string();
            let mut p = dir.join(format!("{name}.png"));
            let mut n = 2;
            while p.exists() {
                p = dir.join(format!("{name} ({n}).png"));
                n += 1;
            }
            match img.save(&p) {
                Ok(()) => path = Some(p),
                Err(e) => self.flash(format!("Couldn't save the screenshot: {e}")),
            }
            self.load_history();
        }
        if self.settings.open_editor || self.main_open {
            self.editor = Some(new_editor(img, path));
            self.page = Page::Editor;
            self.main_open = true;
        } else {
            let text = match (copied, &path) {
                (true, Some(_)) => "Copied and saved",
                (true, None) => "Copied to the clipboard",
                (false, Some(_)) => "Saved",
                (false, None) => "Screenshot taken",
            };
            self.toast = Some(Toast { thumb: None, img: Arc::new(img), path, shown: Instant::now(), monitor, placed: false, text: text.into(), frames: 0, video: None, #[cfg(target_os = "linux")] native: None });
        }
    }

    fn start_capture(&mut self, ctx: &egui::Context) {
        // our own windows shouldn't end up in the picture: close them, then take it a moment later
        let was_open = self.main_open;
        self.main_open = false;
        self.main_frames = 0;
        self.toast = None;
        self.reopen_after = was_open;
        let wait = if was_open { 250 } else { 0 } + self.settings.delay as u64 * 1000;
        self.capture_at = Some(Instant::now() + Duration::from_millis(wait));
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

// small extra state that doesn't need its own struct
impl App {
    /// "Check now" in Settings and Check For Updates in the tray menu: the answer shows in Settings.
    fn check_updates_now(&mut self, ctx: &egui::Context) {
        if packaged() {
            self.upd_message = Some("Updates come with \"Update FloppaOS\".".into());
            return;
        }
        if self.upd_rx.is_some() {
            return;
        }
        self.upd_manual = true;
        self.upd_message = None;
        self.settings.last_update_check = chrono::Utc::now().timestamp();
        let (tx, rx) = channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
            ctx2.request_repaint();
        });
        self.upd_rx = Some(rx);
    }

    /// The first start: may the app update itself? Until it is answered nothing is looked for.
    fn ask_updates(&mut self, ctx: &egui::Context) {
        if !self.settings.ask_updates() || packaged() {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("ask-updates")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new("Allow automatic updates?").size(18.0).strong());
            ui.add_space(6.0);
            ui.label("Yes: Floppa Shot looks for a new version once a day and installs it by itself. It counts from the next start, nothing closes while you use it.");
            ui.add_space(4.0);
            ui.label("No: it never looks. You click Check now in the settings, see what is new, and decide.");
            ui.add_space(4.0);
            ui.label(RichText::new("Every update is checked before it replaces anything. You can change this any time in the settings.").weak().small());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new("Yes, update automatically").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    answer = Some(true);
                }
                if ui.button("No, I update myself").clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.settings.check_updates = yes;
            self.settings.updates_asked = true;
            self.settings.save();
            if yes {
                self.check_updates_now(ctx);
                self.upd_manual = false;
            }
        }
    }

    fn take_requests(&mut self, ctx: &egui::Context) {
        let reqs: Vec<Req> = self.inbox.lock().unwrap().drain(..).collect();
        for r in reqs {
            match r {
                Req::Capture => self.start_capture(ctx),
                Req::Shot(s) => {
                    crate::diag::log(format!("app: picture arrived; capture screen already open={} popup={} main window={}", self.overlay.is_some(), self.toast.is_some(), self.main_open));
                    self.waiting = false;
                    let record = std::mem::take(&mut self.record_next);
                    if self.overlay.is_none() {
                        self.toast = None;
                        let mut mode = self.settings.mode;
                        if record && matches!(mode, Mode::Freehand | Mode::AllScreens) || !record && mode == Mode::AllScreens {
                            mode = Mode::Rectangle;
                        }
                        self.overlay_seq += 1;
                        self.overlay = Some(Overlay { n: self.overlay_seq, shot: s, tex: None, mode, drag: None, path: Vec::new(), placed: false, opened: Instant::now(), frames: 0, record, picked: None });
                    }
                }
                Req::AllShot(img) => {
                    self.waiting = false;
                    let monitor = capture::grab().map(|s| s.monitor).unwrap_or(PRect { x: 0, y: 0, w: 1920, h: 1080 });
                    self.deliver((*img).clone(), monitor);
                    if self.reopen_after {
                        self.main_open = true;
                        self.reopen_after = false;
                    }
                }
                Req::Record => {
                    if let Some(r) = &self.rec {
                        // the key again: stop (or cancel before it started)
                        if matches!(r.state, RecState::Recording(_)) {
                            self.stop_recording(ctx);
                        } else if !matches!(r.state, RecState::Saving(_)) {
                            self.rec = None;
                        }
                    } else if self.overlay.is_none() && !self.waiting {
                        let was_open = self.main_open;
                        self.main_open = false;
                        self.main_frames = 0;
                        self.toast = None;
                        self.reopen_after = was_open;
                        self.record_next = true;
                        self.waiting = true;
                        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
                        let wait = if was_open { 250 } else { 0 };
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(wait));
                            let r = match capture::grab() {
                                Ok(s) => Req::Shot(Arc::new(s)),
                                Err(e) => Req::Failed(e),
                            };
                            push(&inbox, &ctx2, r);
                        });
                    }
                }
                Req::Failed(e) => {
                    self.waiting = false;
                    self.main_open = true;
                    self.flash(format!("The screenshot didn't work: {e}"));
                }
                Req::Home => {
                    self.main_open = true;
                    if self.page == Page::Settings {
                        self.page = Page::Home;
                    }
                    ctx.send_viewport_cmd_to(main_id(), ViewportCommand::Focus);
                }
                Req::Open(p) => self.open_file(&p),
                Req::Quit => ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close),
                Req::CheckUpdates => {
                    self.main_open = true;
                    self.page = Page::Settings;
                    ctx.send_viewport_cmd_to(main_id(), ViewportCommand::Focus);
                    self.check_updates_now(ctx);
                }
            }
        }
    }
}

fn main_id() -> ViewportId {
    ViewportId::from_hash_of("floppa-shot-main")
}

fn new_editor(img: RgbaImage, path: Option<PathBuf>) -> EditorView {
    EditorView { doc: Doc::new(img), path, tex: None, tool: Tool::Pen, drawing: None, drag: None, ocr: None, ocr_text: None, saved_rev: 0, zoom: None, pan: egui::Vec2::ZERO, zoom_req: None }
}

#[cfg(windows)]
fn make_tray(inbox: &Arc<Mutex<Vec<Req>>>, ctx: &egui::Context) -> Option<tray_icon::TrayIcon> {
    use crate::traymenu::Item;
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let img = image::load_from_memory(crate::ICON_PNG).ok()?.to_rgba8();
    let small = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    let icon = tray_icon::Icon::from_rgba(small.into_raw(), 32, 32).ok()?;
    // right click: the app's own dark menu, the same look, words and order as Floppa StreamChat's
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => push(&inbox, &ctx, Req::Home),
        TrayIconEvent::Click { button: MouseButton::Right, button_state: MouseButtonState::Up, position, .. } => {
            let items = vec![
                Item { label: "New Screenshot".into(), line_above: false },
                Item { label: "New Screen Recording".into(), line_above: false },
                Item { label: "Show Floppa Shot".into(), line_above: false },
                Item { label: "Check For Updates".into(), line_above: true },
                Item { label: "Exit".into(), line_above: false },
            ];
            let (inbox, ctx) = (inbox.clone(), ctx.clone());
            crate::traymenu::show(
                position.x as i32,
                position.y as i32,
                items,
                Arc::new(move |i| {
                    let r = match i {
                        0 => Req::Capture,
                        1 => Req::Record,
                        2 => Req::Home,
                        3 => Req::CheckUpdates,
                        _ => Req::Quit,
                    };
                    push(&inbox, &ctx, r);
                }),
            );
        }
        _ => {}
    }));
    TrayIconBuilder::new().with_icon(icon).with_tooltip("Floppa Shot: Print Screen to take a screenshot").build().ok()
}

/// Windows: put a window exactly over a monitor (physical pixels) and in front, with keyboard focus.
#[cfg(windows)]
fn place_window(title: &str, r: PRect, topmost: bool, focus: bool) -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = FindWindowW(std::ptr::null(), t.as_ptr());
        if h.is_null() {
            return false;
        }
        let after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        SetWindowPos(h, after, r.x, r.y, r.w, r.h, SWP_SHOWWINDOW | if focus { 0 } else { SWP_NOACTIVATE });
        if focus {
            // Windows only lets the app that has the foreground hand it on: borrow it for a moment
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let me = GetCurrentThreadId();
            if fg_thread != 0 && fg_thread != me {
                windows_sys::Win32::System::Threading::AttachThreadInput(me, fg_thread, 1);
                SetForegroundWindow(h);
                windows_sys::Win32::System::Threading::AttachThreadInput(me, fg_thread, 0);
            } else {
                SetForegroundWindow(h);
            }
        }
        true
    }
}

fn tex_from(ctx: &egui::Context, name: &str, img: &RgbaImage) -> egui::TextureHandle {
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    ctx.load_texture(name, ci, egui::TextureOptions::LINEAR)
}

/// Where a picture of size `img` fits inside `area`, keeping its shape (never larger than 1:1 in pixels).
fn fit(area: Rect, img: [f32; 2], ppp: f32) -> Rect {
    let s = (area.width() / img[0]).min(area.height() / img[1]).min(1.0 / ppp);
    Rect::from_center_size(area.center(), vec2(img[0] * s, img[1] * s))
}

fn color32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0] // the root window stays invisible
    }

    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.take_requests(&ctx);

        if let Some(t) = self.capture_at {
            let now = Instant::now();
            if now >= t {
                self.capture_at = None;
                self.waiting = true;
                let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
                std::thread::spawn(move || capture_now(&inbox, &ctx2));
            } else {
                ctx.request_repaint_after(t - now);
            }
        }

        // updates
        if let Some(rx) = &self.upd_rx {
            if let Ok(r) = rx.try_recv() {
                self.upd_rx = None;
                let manual = std::mem::take(&mut self.upd_manual);
                match r {
                    Ok(info) if update::newer(&info.version, crate::VERSION) && !manual && self.settings.auto_update() => {
                        let (tx, rx) = channel();
                        let (i, c) = (info.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(update::install(&i).map(|_| ()));
                            c.request_repaint();
                        });
                        self.upd_quiet = Some((info, rx));
                    }
                    Ok(info) if update::newer(&info.version, crate::VERSION) => {
                        if manual || info.version != self.settings.skipped_version {
                            self.upd_message = None;
                            self.upd = Some(info);
                        }
                    }
                    Ok(_) => {
                        if manual {
                            self.upd_message = Some(format!("You have the newest version ({}).", crate::VERSION));
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.upd_message = Some(format!("Couldn't check for updates: {e}"));
                        }
                    }
                }
            }
        }
        if let Some(Ok(r)) = self.upd_quiet.as_ref().map(|q| q.1.try_recv()) {
            let (info, _) = self.upd_quiet.take().unwrap();
            match r {
                Ok(()) => self.flash(format!("Version {} is in place. It counts from the next start", info.version)),
                // by itself it didn't work: the bar offers it
                Err(_) => self.upd = Some(info),
            }
        }
        if let Some(rx) = &self.upd_installing {
            if let Ok(r) = rx.try_recv() {
                self.upd_installing = None;
                match r {
                    Ok(exe) => {
                        let _ = std::process::Command::new(exe).arg("--updated").spawn();
                        crate::ipc::clear();
                        std::process::exit(0);
                    }
                    Err(e) => self.flash(e),
                }
            }
        }

        if self.overlay.is_some() {
            self.overlay_viewport(&ctx);
        }
        if self.toast.is_some() {
            self.toast_viewport(&ctx);
        }
        if self.rec.is_some() {
            self.rec_viewports(&ctx);
        }
        if self.main_open {
            self.main_viewport(&ctx);
        }
        // without the keys or a window there is nothing left to do (Linux, or keys switched off)
        let keys_on = cfg!(windows) && (self.settings.print_screen || self.settings.win_shift_s);
        let keys_on = keys_on || cfg!(windows) && self.settings.win_shift_r;
        let busy = self.rec.is_some() || self.overlay.is_some() || self.toast.is_some() || self.main_open || self.capture_at.is_some() || self.waiting || self.upd_installing.is_some();
        if !busy && !keys_on && self.selftest.is_none() {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
        if self.selftest.is_some() && self.selftest_started.elapsed() > Duration::from_secs(40) {
            eprintln!("selftest: timed out");
            std::process::exit(2);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // quitting (tray menu, sign-out) while recording: finish the video file first, or it won't play
        if let Some(r) = self.rec.take() {
            match r.state {
                RecState::Recording(rec) => {
                    let _ = rec.stop();
                }
                RecState::Saving(rx) => {
                    let _ = rx.recv_timeout(Duration::from_secs(20));
                }
                _ => {}
            }
        }
        self.settings.save();
        crate::ipc::clear();
    }
}

// ---------------------------------------------------------------- capture overlay

impl App {
    fn overlay_viewport(&mut self, ctx: &egui::Context) {
        let ov = self.overlay.as_ref().unwrap();
        let m = ov.shot.monitor;
        let title = format!("{OVERLAY_TITLE} {}", ov.n);
        let n = ov.n;
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
        // windows start hidden and appear once their first picture is drawn (no white flash)
        let vb = ViewportBuilder::default()
            .with_visible(false)
            .with_title(title.clone())
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false);
        // Wayland ignores window positions, so fullscreen is the only way to cover the screen. The window must
        // stay resizable there: KWin does not make a fixed-size window fullscreen (the picture got squashed).
        let vb = if cfg!(windows) {
            vb.with_resizable(false)
                .with_position([m.x as f32 / ppp, m.y as f32 / ppp])
                .with_inner_size([m.w as f32 / ppp, m.h as f32 / ppp])
        } else {
            vb.with_fullscreen(true)
        };
        let mut done: Option<Option<RgbaImage>> = None;
        let id = ViewportId::from_hash_of(("floppa-shot-overlay", n));
        ctx.show_viewport_immediate(id, vb, |ui, _class| {
            let ctx = ui.ctx().clone();
            done = self.overlay_ui(ui, &ctx, &title);
        });
        if let Some(r) = done {
            let ov = self.overlay.take().unwrap();
            crate::diag::log(format!("app: capture screen {} closed ({})", ov.n, if r.is_some() { "area picked" } else { "cancelled" }));
            #[cfg(windows)]
            crate::hotkey::keys_reset();
            let monitor = ov.shot.monitor;
            if self.all_pending {
                self.all_pending = false;
                self.waiting = true;
                let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(200));
                    let r = match capture::grab_all() {
                        Ok(i) => Req::AllShot(Arc::new(i)),
                        Err(e) => Req::Failed(e),
                    };
                    push(&inbox, &ctx2, r);
                });
                return;
            }
            match (r, ov.record, ov.picked) {
                (Some(img), true, Some(p)) => {
                    if p.w >= 16 && p.h >= 16 {
                        let area = PRect { x: monitor.x + p.x, y: monitor.y + p.y, w: p.w, h: p.h };
                        self.rec = Some(RecSession { area, monitor, thumb: img, state: RecState::Ready, sound: self.settings.record_sound, frames: 0, placed: false, border_placed: false });
                    } else {
                        self.flash("That area is too small to record.".into());
                        self.main_open = self.reopen_after;
                    }
                }
                (Some(img), false, _) => self.deliver(img, monitor),
                _ => {
                    if self.reopen_after {
                        self.main_open = true;
                    }
                }
            }
            if self.rec.is_none() {
                self.reopen_after = false;
            }
        }
    }

    /// Returns Some(Some(picture)) when an area was picked, Some(None) when cancelled.
    fn overlay_ui(&mut self, root: &mut Ui, ctx: &egui::Context, title: &str) -> Option<Option<RgbaImage>> {
        let ov = self.overlay.as_mut().unwrap();
        ov.frames += 1;
        if ov.frames >= 2 && !ov.placed {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            #[cfg(windows)]
            {
                ov.placed = place_window(title, ov.shot.monitor, true, true);
                if ov.placed || ov.frames % 60 == 0 {
                    crate::diag::log(format!("app: capture screen {} shown={} after {} ms", ov.n, ov.placed, ov.opened.elapsed().as_millis()));
                }
            }
            #[cfg(not(windows))]
            {
                ov.placed = true;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        if !ov.placed {
            ctx.request_repaint();
        }
        if ov.tex.is_none() {
            ov.tex = Some(tex_from(ctx, "frozen", &ov.shot.img));
        }
        let img_w = ov.shot.img.width() as f32;
        // never stretch the picture: keep its shape, even if the window is not (yet) the size of the screen
        let area = root.max_rect();
        let shape = vec2(img_w, ov.shot.img.height() as f32);
        let full = if cfg!(windows) {
            area
        } else {
            Rect::from_center_size(area.center(), shape * (area.width() / shape.x).min(area.height() / shape.y))
        };
        let sx = img_w / full.width().max(1.0);
        let to_img = |p: Pos2| ((p.x - full.left()) * sx, (p.y - full.top()) * sx);
        let to_screen = |r: PRect| Rect::from_min_size(pos2(full.left() + r.x as f32 / sx, full.top() + r.y as f32 / sx), vec2(r.w as f32 / sx, r.h as f32 / sx));
        let painter = root.painter().clone();
        let tex_id = ov.tex.as_ref().unwrap().id();
        // the frozen screen, darkened; the picked part is drawn again at full brightness further down
        painter.image(tex_id, full, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_gray(125));

        let resp = root.interact(full, root.scope_id().with("pick"), Sense::click_and_drag());
        let pointer = ctx.pointer_hover_pos();
        let mut result: Option<Option<RgbaImage>> = None;
        if ctx.input(|i| i.key_pressed(Key::Escape)) || resp.secondary_clicked() {
            return Some(None);
        }
        // a selftest picks a fixed area as soon as the overlay is up
        // (only once its own window is really on screen, so a capture screen that never shows fails the test)
        if self.selftest.is_some() && ov.placed && ov.frames >= 4 && ov.opened.elapsed() > Duration::from_millis(300) {
            return Some(capture::crop(&ov.shot.img, PRect { x: 10, y: 10, w: 200, h: 120 }));
        }

        let dim = Color32::from_black_alpha(110);
        let mut sel_rect: Option<Rect> = None;
        match ov.mode {
            Mode::Rectangle => {
                if resp.drag_started() {
                    if let Some(p) = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                        ov.drag = Some((p, p));
                    }
                }
                if let (Some(d), Some(p)) = (&mut ov.drag, resp.interact_pointer_pos()) {
                    d.1 = p;
                }
                sel_rect = ov.drag.map(|(a, b)| Rect::from_two_pos(a, b));
                if resp.drag_stopped() {
                    if let Some(r) = sel_rect {
                        if r.width() >= 3.0 && r.height() >= 3.0 {
                            let (x0, y0) = to_img(r.min);
                            let (x1, y1) = to_img(r.max);
                            let pr = PRect { x: x0.round() as i32, y: y0.round() as i32, w: (x1 - x0).round() as i32, h: (y1 - y0).round() as i32 };
                            ov.picked = Some(pr);
                            result = Some(capture::crop(&ov.shot.img, pr));
                        }
                    }
                    ov.drag = None;
                }
            }
            Mode::Window => {
                let hit = pointer.and_then(|p| {
                    let (ix, iy) = to_img(p);
                    ov.shot.windows.iter().find(|(r, _)| (ix as i32) >= r.x && (ix as i32) < r.x + r.w && (iy as i32) >= r.y && (iy as i32) < r.y + r.h).map(|w| w.0)
                });
                // nothing under the pointer: the whole screen
                let target = hit.unwrap_or(PRect { x: 0, y: 0, w: ov.shot.img.width() as i32, h: ov.shot.img.height() as i32 });
                sel_rect = Some(to_screen(target));
                if resp.clicked() {
                    ov.picked = Some(target);
                    result = Some(capture::crop(&ov.shot.img, target));
                }
            }
            Mode::FullScreen => {
                sel_rect = Some(full);
                if resp.clicked() {
                    ov.picked = Some(PRect { x: 0, y: 0, w: ov.shot.img.width() as i32, h: ov.shot.img.height() as i32 });
                    result = Some(Some(ov.shot.img.clone()));
                }
            }
            Mode::AllScreens => {}
            Mode::Freehand => {
                if resp.drag_started() {
                    ov.path.clear();
                }
                if resp.dragged() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        if ov.path.last().map(|l| l.distance(p) > 2.0).unwrap_or(true) {
                            ov.path.push(p);
                        }
                    }
                }
                if resp.drag_stopped() && ov.path.len() > 4 {
                    let pts: Vec<(f32, f32)> = ov.path.iter().map(|p| to_img(*p)).collect();
                    result = Some(freehand_cut(&ov.shot.img, &pts));
                    ov.path.clear();
                }
                if ov.path.len() > 1 {
                    let mut b = Rect::NOTHING;
                    for p in &ov.path {
                        b.extend_with(*p);
                    }
                    sel_rect = Some(b);
                }
            }
        }

        // the chosen part at full brightness
        let uv = |r: Rect| Rect::from_min_max(pos2((r.left() - full.left()) / full.width(), (r.top() - full.top()) / full.height()), pos2((r.right() - full.left()) / full.width(), (r.bottom() - full.top()) / full.height()));
        let _ = dim;
        match sel_rect {
            Some(r) if ov.mode != Mode::Freehand => {
                let r = r.intersect(full);
                if r.width() > 0.0 && r.height() > 0.0 {
                    painter.image(tex_id, r, uv(r), Color32::WHITE);
                }
                painter.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
                let (w, h) = ((r.width() * sx).round(), (r.height() * sx).round());
                let label = format!("{w:.0} x {h:.0}");
                let lp = pos2(r.left(), if r.top() > full.top() + 30.0 { r.top() - 26.0 } else { r.bottom() + 6.0 });
                let g = painter.layout_no_wrap(label, FontId::proportional(13.0), Color32::WHITE);
                painter.rect_filled(Rect::from_min_size(lp, g.size() + vec2(12.0, 6.0)), 4.0, Color32::from_rgb(20, 20, 22));
                painter.galley(lp + vec2(6.0, 3.0), g, Color32::WHITE);
            }
            _ => {
                if ov.path.len() > 2 {
                    // inside of the freehand shape, bright
                    let mesh_pts = ov.path.clone();
                    let mut mesh = egui::Mesh::with_texture(tex_id);
                    let c = mesh_pts.iter().fold(Pos2::ZERO, |a, p| a + p.to_vec2()) / mesh_pts.len() as f32;
                    let vtx = |m: &mut egui::Mesh, p: Pos2| {
                        m.vertices.push(egui::epaint::Vertex { pos: p, uv: pos2((p.x - full.left()) / full.width(), (p.y - full.top()) / full.height()), color: Color32::WHITE });
                    };
                    vtx(&mut mesh, c);
                    for p in &mesh_pts {
                        vtx(&mut mesh, *p);
                    }
                    let n = mesh_pts.len() as u32;
                    for i in 0..n {
                        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
                    }
                    painter.add(egui::Shape::mesh(mesh));
                }
                if ov.path.len() > 1 {
                    painter.add(egui::Shape::line(ov.path.clone(), Stroke::new(2.0, Color32::WHITE)));
                }
            }
        }
        // crosshair lines while picking a rectangle
        if ov.mode == Mode::Rectangle && ov.drag.is_none() {
            if let Some(p) = pointer {
                let s = Stroke::new(1.0, Color32::from_white_alpha(120));
                painter.hline(full.x_range(), p.y, s);
                painter.vline(p.x, full.y_range(), s);
            }
        }

        // toolbar at the top
        let record = ov.record;
        let show_all = !record && self.screens > 1;
        let bar_w = if record { 470.0 } else if show_all { 576.0 } else { 470.0 };
        let bar = Rect::from_min_size(pos2(full.center().x - bar_w / 2.0, full.top() + 14.0), vec2(bar_w, 44.0));
        let mut new_mode = None;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("ov-bar")).fixed_pos(bar.min).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_rgb(0x24, 0x26, 0x2B)).corner_radius(10.0).inner_margin(Margin::same(6)).stroke(Stroke::new(1.0, Color32::from_gray(60))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if record {
                        ui.add_sized(vec2(92.0, 30.0), egui::Label::new(RichText::new("Record:").strong().color(Color32::WHITE)));
                    }
                    let mut modes = vec![(Mode::Rectangle, "Rectangle"), (Mode::Window, "Window"), (Mode::FullScreen, "Full screen")];
                    if !record {
                        modes.push((Mode::Freehand, "Freehand"));
                    }
                    if show_all {
                        modes.push((Mode::AllScreens, "All screens"));
                    }
                    for (m, l) in modes {
                        let on = ov.mode == m;
                        let b = Button::new(RichText::new(l).color(if on { Color32::WHITE } else { Color32::from_gray(200) })).fill(if on { ACCENT } else { Color32::TRANSPARENT }).min_size(vec2(90.0, 30.0));
                        if ui.add(b).clicked() {
                            new_mode = Some(m);
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add(Button::new("Cancel").min_size(vec2(64.0, 30.0))).on_hover_text("Esc").clicked() {
                        cancel = true;
                    }
                });
            });
        });
        if let Some(m) = new_mode {
            ov.mode = m;
            ov.drag = None;
            ov.path.clear();
            if !record {
                self.settings.mode = m;
                self.settings.save();
                ALL_SCREENS.store(m == Mode::AllScreens, std::sync::atomic::Ordering::Relaxed);
            }
            if m == Mode::AllScreens {
                // the overlay closes first, then all screens are taken without it
                self.all_pending = true;
                return Some(None);
            }
            if m == Mode::FullScreen {
                let ov = self.overlay.as_mut().unwrap();
                ov.picked = Some(PRect { x: 0, y: 0, w: ov.shot.img.width() as i32, h: ov.shot.img.height() as i32 });
                return Some(Some(ov.shot.img.clone()));
            }
        }
        if cancel {
            return Some(None);
        }
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        if ov.mode == Mode::Window || ov.mode == Mode::Rectangle {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        result
    }
}

/// Freehand: everything outside the drawn shape becomes transparent; the picture is cut to the shape's box.
fn freehand_cut(img: &RgbaImage, pts: &[(f32, f32)]) -> Option<RgbaImage> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let r = PRect { x: x0.floor() as i32, y: y0.floor() as i32, w: (x1 - x0).ceil() as i32 + 1, h: (y1 - y0).ceil() as i32 + 1 };
    let mut out = capture::crop(img, r)?;
    let (ox, oy) = (r.x.max(0) as f32, r.y.max(0) as f32);
    let (w, h) = out.dimensions();
    let mut mask = tiny_skia::Pixmap::new(w, h)?;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(pts[0].0 - ox, pts[0].1 - oy);
    for p in &pts[1..] {
        pb.line_to(p.0 - ox, p.1 - oy);
    }
    pb.close();
    let path = pb.finish()?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    mask.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
    for (i, p) in out.pixels_mut().enumerate() {
        p.0[3] = mask.data()[i * 4 + 3];
    }
    Some(out)
}

// ---------------------------------------------------------------- "copied" popup

fn toast_sub(t: &Toast) -> &'static str {
    if t.video.is_some() {
        "Click to watch it"
    } else if t.path.is_none() && t.text.starts_with("Still here") {
        "Floppa Shot keeps running in the tray"
    } else {
        "Click to mark it up or copy the text"
    }
}

impl App {
    /// The popup as the desktop's own layer: only there it can be at the bottom right on Wayland.
    #[cfg(target_os = "linux")]
    fn toast_native(&mut self, ctx: &egui::Context) {
        let t = self.toast.as_mut().unwrap();
        let sub = toast_sub(t);
        let h = t.native.get_or_insert_with(|| {
            let (w0, h0) = (t.img.width().max(1) as f32, t.img.height().max(1) as f32);
            let k = (330.0 / w0).min(216.0 / h0).min(1.0);
            let card = crate::toast_linux::Card {
                thumb: image::imageops::thumbnail(&*t.img, ((w0 * k) as u32).max(1), ((h0 * k) as u32).max(1)),
                title: t.text.clone(),
                sub: sub.into(),
                folder: t.video.is_some() || t.path.is_some(),
            };
            let ctx = ctx.clone();
            crate::toast_linux::show(card, if t.video.is_some() { 10 } else { 6 }, move || ctx.request_repaint())
        });
        if let Some(hit) = h.result() {
            self.toast_action(hit as i32);
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn toast_viewport(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        if crate::toast_linux::supported() {
            return self.toast_native(ctx);
        }
        let t = self.toast.as_ref().unwrap();
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
        let (w, h) = (360.0, 92.0);
        let phys = PRect { x: t.monitor.x + t.monitor.w - ((w + 24.0) * ppp) as i32, y: t.monitor.y + t.monitor.h - ((h + 70.0) * ppp) as i32, w: (w * ppp) as i32, h: (h * ppp) as i32 };
        let vb = ViewportBuilder::default()
            .with_visible(false)
            .with_title("Floppa Shot")
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(false)
            .with_position([phys.x as f32 / ppp, phys.y as f32 / ppp])
            .with_inner_size([w, h]);
        let mut action = 0; // 1 = edit, 2 = close, 3 = show in folder
        ctx.show_viewport_immediate(ViewportId::from_hash_of("floppa-shot-toast"), vb, |ui, _| {
            let ctx = ui.ctx().clone();
            let t = self.toast.as_mut().unwrap();
            t.frames += 1;
            if t.frames >= 2 && !t.placed {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                #[cfg(windows)]
                {
                    t.placed = place_window("Floppa Shot", phys, true, false);
                }
                #[cfg(not(windows))]
                {
                    t.placed = true;
                }
            }
            if !t.placed {
                ctx.request_repaint();
            }
            if t.thumb.is_none() {
                // keep the picture's shape
                let (w0, h0) = (t.img.width().max(1) as f32, t.img.height().max(1) as f32);
                let k = (240.0 / w0).min(140.0 / h0).min(1.0);
                let th = image::imageops::thumbnail(&*t.img, ((w0 * k) as u32).max(1), ((h0 * k) as u32).max(1));
                t.thumb = Some(tex_from(&ctx, "toast", &th));
            }
            let full = ui.max_rect();
            let resp = ui.interact(full, ui.scope_id().with("toast"), Sense::click());
            let p = ui.painter();
            p.rect_filled(full, 10.0, Color32::from_rgb(0x24, 0x26, 0x2B));
            p.rect_stroke(full.shrink(0.5), 10.0, Stroke::new(1.0, Color32::from_gray(70)), egui::StrokeKind::Inside);
            let tex = t.thumb.as_ref().unwrap();
            let ir = fit(Rect::from_min_size(full.min + vec2(10.0, 10.0), vec2(110.0, h - 20.0)), tex.resolution_vec2().into(), 0.5);
            p.image(tex.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            p.text(pos2(full.left() + 134.0, full.top() + 22.0), Align2::LEFT_CENTER, &t.text, FontId::proportional(15.0), Color32::WHITE);
            let sub = toast_sub(t);
            p.text(pos2(full.left() + 134.0, full.top() + 46.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.5), Color32::from_gray(170));
            // "Show in folder" for a saved file (to upload or send it)
            let mut folder_clicked = false;
            if t.video.is_some() || t.path.is_some() {
                let fr = p.text(pos2(full.left() + 134.0, full.top() + 70.0), Align2::LEFT_CENTER, "Show in folder", FontId::proportional(12.5), ACCENT);
                let lr = ui.interact(fr.expand(4.0), ui.scope_id().with("folder"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if lr.hovered() {
                    ui.painter().line_segment([pos2(fr.left(), fr.bottom() + 1.0), pos2(fr.right(), fr.bottom() + 1.0)], Stroke::new(1.0, ACCENT));
                }
                folder_clicked = lr.clicked();
            }
            let close = Rect::from_center_size(pos2(full.right() - 16.0, full.top() + 16.0), vec2(20.0, 20.0));
            let cr = ui.interact(close, ui.scope_id().with("x"), Sense::click());
            let col = if cr.hovered() { Color32::WHITE } else { Color32::from_gray(150) };
            p.line_segment([close.shrink(5.0).left_top(), close.shrink(5.0).right_bottom()], Stroke::new(1.5, col));
            p.line_segment([close.shrink(5.0).right_top(), close.shrink(5.0).left_bottom()], Stroke::new(1.5, col));
            if cr.clicked() {
                action = 2;
            } else if folder_clicked {
                action = 3;
            } else if resp.clicked() {
                action = 1;
            }
            if resp.hovered() {
                t.shown = Instant::now();
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        });
        let t = self.toast.as_ref().unwrap();
        if action == 0 && t.shown.elapsed() > Duration::from_secs(if t.video.is_some() { 10 } else { 6 }) {
            action = 2;
        }
        self.toast_action(action);
    }

    /// 1 = edit (or watch), 2 = close, 3 = show in folder
    fn toast_action(&mut self, action: i32) {
        if action == 1 && self.toast.as_ref().map(|t| t.video.is_some()).unwrap_or(false) {
            let t = self.toast.take().unwrap();
            system::open_uri(&t.video.unwrap().display().to_string());
        } else if action == 1 {
            let t = self.toast.take().unwrap();
            self.editor = Some(new_editor((*t.img).clone(), t.path));
            self.page = Page::Editor;
            self.main_open = true;
        } else if action == 2 {
            self.toast = None;
        } else if action == 3 {
            let t = self.toast.take().unwrap();
            if let Some(f) = t.video.or(t.path) {
                system::show_in_folder(&f);
            }
        }
    }
}


// ---------------------------------------------------------------- screen recording

const REC_TITLE: &str = "Floppa Shot recording";
const REC_FRAME_TITLE: &str = "Floppa Shot recording frame";

/// Windows: keeps one of our windows out of every screenshot and recording (Windows 10 2004 and newer).
#[cfg(windows)]
fn exclude_from_capture(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = FindWindowW(std::ptr::null(), t.as_ptr());
        if !h.is_null() {
            SetWindowDisplayAffinity(h, 0x11 /* WDA_EXCLUDEFROMCAPTURE */);
        }
    }
}

fn fmt_time(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

impl App {
    fn stop_recording(&mut self, ctx: &egui::Context) {
        let Some(r) = self.rec.as_mut() else { return };
        if let RecState::Recording(_) = r.state {
            let RecState::Recording(rec) = std::mem::replace(&mut r.state, RecState::Ready) else { unreachable!() };
            let (tx, rx) = channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(rec.stop());
                ctx2.request_repaint();
            });
            r.state = RecState::Saving(rx);
        }
    }

    fn rec_viewports(&mut self, ctx: &egui::Context) {
        let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
        // finished saving?
        let mut done = None;
        if let Some(r) = &self.rec {
            if let RecState::Saving(rx) = &r.state {
                if let Ok(res) = rx.try_recv() {
                    done = Some(res);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
        }
        if let Some(res) = done {
            let r = self.rec.take().unwrap();
            match res {
                Ok(path) => {
                    self.toast = Some(Toast { thumb: None, img: Arc::new(r.thumb), path: None, shown: Instant::now(), monitor: r.monitor, placed: false, text: "Recording saved".into(), frames: 0, video: Some(path), #[cfg(target_os = "linux")] native: None });
                }
                Err(e) => {
                    self.main_open = true;
                    self.flash(format!("The recording didn't work: {e}"));
                }
            }
            if self.reopen_after {
                self.main_open = true;
                self.reopen_after = false;
            }
            return;
        }
        // the recording stopped on its own (an error): collect the reason
        let failed = matches!(&self.rec.as_ref().unwrap().state, RecState::Recording(x) if x.is_finished());
        if failed {
            self.stop_recording(ctx);
        }
        // countdown over: start
        let start_now = matches!(&self.rec.as_ref().unwrap().state, RecState::Countdown(t) if t.elapsed() >= Duration::from_secs(3));
        if start_now {
            let dir = self.settings.record_dir();
            let r = self.rec.as_mut().unwrap();
            let path = crate::record::new_path(&dir);
            r.state = RecState::Recording(crate::record::start(r.area, path, self.settings.record_fps, r.sound));
        }

        let r = self.rec.as_ref().unwrap();
        let (area, mon) = (r.area, r.monitor);
        let (recording, border_placed, sound0) = (matches!(r.state, RecState::Recording(_)), r.border_placed, r.sound);
        // a thin red frame just outside the recorded area
        let covers_screen = area.x <= mon.x + 2 && area.y <= mon.y + 2 && area.w >= mon.w - 4 && area.h >= mon.h - 4;
        if !covers_screen {
            let fr = PRect { x: area.x - 3, y: area.y - 3, w: area.w + 6, h: area.h + 6 };
            let vb = ViewportBuilder::default()
                .with_visible(false)
                .with_title(REC_FRAME_TITLE)
                .with_decorations(false)
                .with_transparent(true)
                .with_mouse_passthrough(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false)
                .with_active(false)
                .with_position([fr.x as f32 / ppp, fr.y as f32 / ppp])
                .with_inner_size([fr.w as f32 / ppp, fr.h as f32 / ppp]);
            let mut placed = border_placed;
            ctx.show_viewport_immediate(ViewportId::from_hash_of("floppa-shot-rec-frame"), vb, |ui, _| {
                let ctx = ui.ctx().clone();
                let full = ui.max_rect();
                let col = if recording { Color32::from_rgb(0xE5, 0x3E, 0x3E) } else { Color32::from_rgb(0xF0, 0xF0, 0xF0) };
                ui.painter().rect_stroke(full.shrink(1.0), 0.0, Stroke::new(2.0, col), egui::StrokeKind::Inside);
                if !placed {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    #[cfg(windows)]
                    {
                        placed = place_window(REC_FRAME_TITLE, fr, true, false);
                        exclude_from_capture(REC_FRAME_TITLE);
                    }
                    #[cfg(not(windows))]
                    {
                        placed = true;
                    }
                    ctx.request_repaint();
                }
            });
            self.rec.as_mut().unwrap().border_placed = placed;
        }

        // the control bar: above the area, else below it, else inside its top edge
        let (bw, bh) = (356.0f32, 48.0f32);
        let (pw, ph) = ((bw * ppp) as i32, (bh * ppp) as i32);
        let mut bx = area.x + area.w / 2 - pw / 2;
        bx = bx.clamp(mon.x + 8, (mon.x + mon.w - pw - 8).max(mon.x + 8));
        let by = if area.y - mon.y >= ph + 20 {
            area.y - ph - 12
        } else if mon.y + mon.h - (area.y + area.h) >= ph + 60 {
            area.y + area.h + 12
        } else {
            area.y + 12
        };
        let bar = PRect { x: bx, y: by, w: pw, h: ph };
        let vb = ViewportBuilder::default()
            .with_visible(false)
            .with_title(REC_TITLE)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_position([bar.x as f32 / ppp, bar.y as f32 / ppp])
            .with_inner_size([bw, bh]);
        let mut act = 0; // 1 start, 2 stop, 3 cancel
        let mut sound = sound0;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("floppa-shot-rec-bar"), vb, |ui, _| {
            let ctx = ui.ctx().clone();
            let r = self.rec.as_mut().unwrap();
            r.frames += 1;
            if r.frames >= 2 && !r.placed {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                #[cfg(windows)]
                {
                    r.placed = place_window(REC_TITLE, bar, true, true);
                    exclude_from_capture(REC_TITLE);
                }
                #[cfg(not(windows))]
                {
                    r.placed = true;
                }
            }
            let full = ui.max_rect();
            ui.painter().rect_filled(full, 10.0, Color32::from_rgb(0x24, 0x26, 0x2B));
            ui.painter().rect_stroke(full.shrink(0.5), 10.0, Stroke::new(1.0, Color32::from_gray(70)), egui::StrokeKind::Inside);
            let inner = full.shrink2(vec2(10.0, 8.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                match &r.state {
                    RecState::Ready => {
                        if ui.add(Button::new(RichText::new("Start recording").color(Color32::WHITE).strong()).fill(ACCENT).min_size(vec2(130.0, 30.0))).on_hover_text("Enter").clicked() || ctx.input(|i| i.key_pressed(Key::Enter)) {
                            act = 1;
                        }
                        ui.checkbox(&mut sound, "Sound").on_hover_text("Record what your PC plays");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Button::new("Cancel").min_size(vec2(70.0, 30.0))).on_hover_text("Esc").clicked() {
                                act = 3;
                            }
                        });
                    }
                    RecState::Countdown(t) => {
                        let left = 3u64.saturating_sub(t.elapsed().as_secs());
                        ui.label(RichText::new(format!("Starting in {left}")).size(16.0).strong().color(Color32::WHITE));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Button::new("Cancel").min_size(vec2(70.0, 30.0))).on_hover_text("Esc").clicked() {
                                act = 3;
                            }
                        });
                        ctx.request_repaint_after(Duration::from_millis(100));
                    }
                    RecState::Recording(rec) => {
                        let (dot, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        // the dot blinks gently
                        let on = rec.started.elapsed().as_millis() % 1200 < 800;
                        ui.painter().circle_filled(dot.center(), 6.0, if on { Color32::from_rgb(0xE5, 0x3E, 0x3E) } else { Color32::from_rgb(0x7A, 0x2A, 0x2A) });
                        ui.label(RichText::new(fmt_time(rec.started.elapsed())).size(16.0).monospace().color(Color32::WHITE));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Button::new(RichText::new("Stop").color(Color32::WHITE).strong()).fill(Color32::from_rgb(0xC9, 0x35, 0x35)).min_size(vec2(80.0, 30.0))).on_hover_text("Win+Shift+R again also stops").clicked() {
                                act = 2;
                            }
                        });
                        ctx.request_repaint_after(Duration::from_millis(200));
                    }
                    RecState::Saving(_) => {
                        ui.spinner();
                        ui.label(RichText::new("Saving the video...").color(Color32::WHITE));
                    }
                }
            });
            if ctx.input(|i| i.key_pressed(Key::Escape)) && matches!(r.state, RecState::Ready | RecState::Countdown(_)) {
                act = 3;
            }
            if !r.placed {
                ctx.request_repaint();
            }
        });
        let r = self.rec.as_mut().unwrap();
        r.sound = sound;
        if sound != self.settings.record_sound {
            self.settings.record_sound = sound;
            self.settings.save();
        }
        match act {
            1 => r.state = RecState::Countdown(Instant::now()),
            2 => self.stop_recording(ctx),
            3 => {
                self.rec = None;
                if self.reopen_after {
                    self.main_open = true;
                    self.reopen_after = false;
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- main window

impl App {
    fn main_viewport(&mut self, ctx: &egui::Context) {
        let vb = ViewportBuilder::default().with_visible(false).with_title("Floppa Shot").with_app_id("floppa-shot").with_inner_size([1000.0, 680.0]).with_min_inner_size([560.0, 380.0]).with_icon({
            let i = image::load_from_memory(crate::ICON_PNG).map(|i| i.to_rgba8()).unwrap_or_default();
            Arc::new(egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() })
        });
        let mut close = false;
        self.main_frames += 1;
        let show_now = self.main_frames == 2;
        ctx.show_viewport_immediate(main_id(), vb, |ui, _| {
            let ctx = ui.ctx().clone();
            if show_now {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            } else if self.main_frames < 2 {
                ctx.request_repaint();
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            self.main_ui(ui, &ctx);
        });
        if close {
            self.main_open = false;
            self.main_frames = 0;
            self.finish_editor();
            if cfg!(windows) && (self.settings.print_screen || self.settings.win_shift_s) && !self.told_background {
                self.told_background = true;
                // the toast tells the user once that the keys keep working
                if self.toast.is_none() {
                    let img = Arc::new(image::load_from_memory(crate::ICON_PNG).map(|i| i.to_rgba8()).unwrap_or_default());
                    let monitor = capture::grab().map(|s| s.monitor).unwrap_or(PRect { x: 0, y: 0, w: 1920, h: 1080 });
                    self.toast = Some(Toast { thumb: None, img, path: None, shown: Instant::now(), monitor, placed: false, text: "Still here: press Print Screen".into(), frames: 0, video: None, #[cfg(target_os = "linux")] native: None });
                }
            }
        }
    }

    /// Leaving the editor: edits go into the saved file (if it was saved automatically).
    fn finish_editor(&mut self) {
        if let Some(ed) = &mut self.editor {
            if ed.doc.rev != ed.saved_rev {
                if let Some(p) = &ed.path {
                    if p.starts_with(self.settings.save_dir()) {
                        let _ = ed.doc.flatten().save(p);
                        ed.saved_rev = ed.doc.rev;
                    }
                }
            }
        }
        self.load_history();
    }

    fn main_ui(&mut self, root: &mut Ui, ctx: &egui::Context) {
        let bg = Color32::from_rgb(0x1B, 0x1C, 0x20);
        // top bar
        egui::Panel::top("bar").frame(egui::Frame::new().fill(Color32::from_rgb(0x24, 0x26, 0x2B)).inner_margin(Margin::symmetric(10, 8))).show(root, |ui| {
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new("New screenshot").color(Color32::WHITE).strong()).fill(ACCENT).min_size(vec2(130.0, 30.0))).on_hover_text("Ctrl+N or Print Screen").clicked() {
                    self.finish_editor();
                    self.start_capture(ctx);
                }
                if ui.add(Button::new("Record screen").min_size(vec2(110.0, 30.0))).on_hover_text(if cfg!(windows) { "Win+Shift+R" } else { "Pick an area and record it as a video" }).clicked() {
                    self.finish_editor();
                    push(&self.inbox, ctx, Req::Record);
                }
                egui::ComboBox::from_id_salt("mode")
                    .selected_text(mode_name(self.settings.mode))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        let mut modes = vec![Mode::Rectangle, Mode::Window, Mode::FullScreen, Mode::Freehand];
                        if self.screens > 1 {
                            modes.push(Mode::AllScreens);
                        }
                        for m in modes {
                            if ui.selectable_value(&mut self.settings.mode, m, mode_name(m)).changed() {
                                ALL_SCREENS.store(m == Mode::AllScreens, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    });
                egui::ComboBox::from_id_salt("delay")
                    .selected_text(if self.settings.delay == 0 { "No delay".to_string() } else { format!("{} s delay", self.settings.delay) })
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for d in [0, 3, 5, 10] {
                            ui.selectable_value(&mut self.settings.delay, d, if d == 0 { "No delay".to_string() } else { format!("{d} seconds") });
                        }
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.selectable_label(self.page == Page::Settings, "Settings").clicked() {
                        self.page = if self.page == Page::Settings { if self.editor.is_some() { Page::Editor } else { Page::Home } } else { Page::Settings };
                        if self.page == Page::Settings {
                            self.status = system::status();
                        }
                    }
                    if self.editor.is_some() && ui.selectable_label(self.page == Page::Home, "History").clicked() {
                        self.finish_editor();
                        self.page = Page::Home;
                    }
                });
            });
        });
        self.ask_updates(&ctx);
        if let Some(info) = self.upd.clone() {
            egui::Panel::top("upd").frame(egui::Frame::new().fill(Color32::from_rgb(0x2A, 0x2C, 0x31)).inner_margin(Margin::symmetric(12, 6))).show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.upd_installing.is_some() {
                            ui.spinner();
                            ui.label("Updating...");
                        } else {
                            if ui.button("Not now").clicked() {
                                self.settings.skipped_version = info.version.clone();
                                self.upd = None;
                            }
                            if ui.add(Button::new(RichText::new("Update and restart").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                                let (tx, rx) = channel();
                                let inf = info.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(update::install(&inf));
                                });
                                self.upd_installing = Some(rx);
                            }
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label(RichText::new(format!("Update available: Floppa Shot {}", info.version)).strong());
                            if !info.notes.is_empty() {
                                ui.add(egui::Label::new(RichText::new("What's new").weak().underline()).sense(Sense::hover())).on_hover_text(info.notes.clone());
                            }
                        });
                    });
                });
            });
        }
        if let Some((m, t)) = &self.message {
            if t.elapsed() > Duration::from_secs(6) {
                self.message = None;
            } else {
                let m = m.clone();
                egui::Panel::bottom("msg").frame(egui::Frame::new().fill(Color32::from_rgb(0x2A, 0x2C, 0x31)).inner_margin(Margin::symmetric(12, 6))).show(root, |ui| {
                    ui.label(m);
                });
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::N)) {
            self.finish_editor();
            self.start_capture(ctx);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg)).show(root, |ui| match self.page {
            Page::Home => self.home_ui(ui, ctx),
            Page::Editor => self.editor_ui(ui, ctx),
            Page::Settings => self.settings_ui(ui),
        });
    }

    fn home_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.history.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(if cfg!(windows) { "Press Print Screen or Win+Shift+S, or click New screenshot. Win+Shift+R records the screen." } else { "Click New screenshot, or bind floppa-shot --capture to a key." }).size(16.0).weak());
            });
            return;
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("Recent screenshots").strong().size(16.0));
            if ui.link(self.settings.save_dir().display().to_string()).on_hover_text("Open the folder").clicked() {
                let d = self.settings.save_dir();
                let _ = std::fs::create_dir_all(&d);
                system::open_uri(&d.display().to_string());
            }
        });
        ui.add_space(6.0);
        if self.history_tex.len() < self.history.len() {
            // one thumbnail per frame keeps the window quick
            let p = self.history[self.history_tex.len()].clone();
            let tex = image::open(&p).ok().map(|i| {
                let t = i.thumbnail(320, 200).to_rgba8();
                tex_from(ctx, &p.display().to_string(), &t)
            });
            if let Some(t) = tex {
                self.history_tex.push((p, t));
            } else {
                self.history.retain(|x| *x != p);
            }
            ctx.request_repaint();
        }
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let tile = vec2(220.0, 150.0);
            let cols = ((ui.available_width() - 20.0) / (tile.x + 12.0)).floor().max(1.0) as usize;
            egui::Grid::new("hist").spacing(vec2(12.0, 12.0)).min_col_width(tile.x).show(ui, |ui| {
                for (i, (p, t)) in self.history_tex.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(tile + vec2(0.0, 22.0), Sense::click());
                    let pic = Rect::from_min_size(r.min, tile);
                    ui.painter().rect_filled(pic, 8.0, if resp.hovered() { Color32::from_gray(52) } else { Color32::from_gray(40) });
                    let ir = fit(pic.shrink(6.0), t.resolution_vec2().into(), 0.5);
                    ui.painter().image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    ui.painter().text(pos2(r.left() + 4.0, pic.bottom() + 11.0), Align2::LEFT_CENTER, name.trim_start_matches("Screenshot "), FontId::proportional(12.0), Color32::from_gray(170));
                    if resp.clicked() {
                        open = Some(p.clone());
                    }
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(p) = open {
            self.open_file(&p);
        }
    }

    fn editor_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(ed) = self.editor.as_mut() else {
            self.page = Page::Home;
            return;
        };
        let mut copy = false;
        let mut save_as = false;
        // tools
        egui::Panel::top("tools").frame(egui::Frame::new().fill(Color32::from_rgb(0x20, 0x22, 0x26)).inner_margin(Margin::symmetric(10, 6))).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (t, l, k) in [
                    (Tool::Pen, "Pen", "P"),
                    (Tool::Highlighter, "Highlighter", "H"),
                    (Tool::Rect, "Box", "B"),
                    (Tool::Arrow, "Arrow", "A"),
                    (Tool::Blur, "Blur", "Hides passwords and names for good"),
                    (Tool::Eraser, "Eraser", "E: click a mark to remove it"),
                    (Tool::Crop, "Crop", "C"),
                ] {
                    if ui.selectable_label(ed.tool == t, l).on_hover_text(k).clicked() {
                        ed.tool = t;
                    }
                }
                ui.separator();
                for c in COLORS {
                    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 8.0, color32(c));
                    if self.settings.pen_color == c {
                        ui.painter().circle_stroke(r.center(), 10.0, Stroke::new(2.0, Color32::WHITE));
                    }
                    if resp.clicked() {
                        self.settings.pen_color = c;
                    }
                }
                ui.add(egui::Slider::new(&mut self.settings.pen_width, 1.0..=24.0).show_value(false)).on_hover_text("Line width");
                ui.separator();
                if ui.add_enabled(ed.doc.can_undo(), Button::new("Undo")).on_hover_text("Ctrl+Z").clicked() {
                    ed.doc.undo();
                }
                if ui.add_enabled(ed.doc.can_redo(), Button::new("Redo")).on_hover_text("Ctrl+Y").clicked() {
                    ed.doc.redo();
                }
                if ed.doc.crop.is_some() && ui.button("Undo crop").clicked() {
                    ed.doc.set_crop(None);
                }
                ui.separator();
                let reading = ed.ocr.is_some();
                if ui.add_enabled(!reading, Button::new(if reading { "Reading..." } else { "Copy text" })).on_hover_text("Reads the text in the screenshot").clicked() {
                    let img = ed.doc.flatten();
                    let (tx, rx) = channel();
                    let ctx2 = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::ocr::read_text(&img));
                        ctx2.request_repaint();
                    });
                    ed.ocr = Some(rx);
                }
                if ui.add(Button::new(RichText::new("Copy").color(Color32::WHITE)).fill(ACCENT)).on_hover_text("Ctrl+C").clicked() {
                    copy = true;
                }
                if ui.button("Save as").on_hover_text("Ctrl+S").clicked() {
                    save_as = true;
                }
                ui.separator();
                if ui.add(Button::new("-").min_size(vec2(26.0, 0.0))).on_hover_text("Zoom out (Ctrl+minus)").clicked() {
                    ed.zoom_req = Some(1.0 / 1.25);
                }
                let label = match ed.zoom {
                    None => "Fit".to_string(),
                    Some(z) => format!("{:.0}%", z * ctx.pixels_per_point() * 100.0),
                };
                if ui.add(Button::new(label).min_size(vec2(52.0, 0.0))).on_hover_text("Click: fit to the window (Ctrl+0). Ctrl+1: real size. Ctrl + mouse wheel zooms; the wheel or the middle mouse button moves around.").clicked() {
                    ed.zoom_req = Some(0.0);
                }
                if ui.add(Button::new("+").min_size(vec2(26.0, 0.0))).on_hover_text("Zoom in (Ctrl+plus)").clicked() {
                    ed.zoom_req = Some(1.25);
                }
            });
        });
        // keys
        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(Key::Z) {
                if i.modifiers.shift { ed.doc.redo() } else { ed.doc.undo() }
            }
            if i.modifiers.command && i.key_pressed(Key::Y) {
                ed.doc.redo();
            }
            if i.modifiers.command && (i.key_pressed(Key::Num0)) {
                ed.zoom_req = Some(0.0);
            }
            if i.modifiers.command && i.key_pressed(Key::Num1) {
                ed.zoom_req = Some(-1.0); // real size
            }
            if i.modifiers.command && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
                ed.zoom_req = Some(1.25);
            }
            if i.modifiers.command && i.key_pressed(Key::Minus) {
                ed.zoom_req = Some(1.0 / 1.25);
            }
            if !i.modifiers.command {
                for (k, t) in [(Key::P, Tool::Pen), (Key::H, Tool::Highlighter), (Key::B, Tool::Rect), (Key::A, Tool::Arrow), (Key::E, Tool::Eraser), (Key::C, Tool::Crop)] {
                    if i.key_pressed(k) {
                        ed.tool = t;
                    }
                }
            }
        });
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            save_as = true;
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            copy = true;
        }

        // text that was read
        if let Some(rx) = &ed.ocr {
            if let Ok(r) = rx.try_recv() {
                ed.ocr = None;
                if let Ok(t) = &r {
                    if !t.is_empty() {
                        #[cfg(target_os = "linux")]
                        self.clipboard.text(t);
                        #[cfg(not(target_os = "linux"))]
                        if let Some(c) = self.clipboard.as_mut() {
                            let _ = c.set_text(t.clone());
                        }
                    }
                }
                ed.ocr_text = Some(r);
            }
        }
        let mut close_text = false;
        if let Some(r) = &ed.ocr_text {
            egui::Panel::right("text").default_size(300.0).frame(egui::Frame::new().fill(Color32::from_rgb(0x22, 0x24, 0x28)).inner_margin(Margin::same(10))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Text in the screenshot").strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close_text = true;
                        }
                    });
                });
                match r {
                    Ok(t) if t.is_empty() => {
                        ui.label(RichText::new("No text found.").weak());
                    }
                    Ok(t) => {
                        ui.label(RichText::new("Copied to the clipboard. You can also select parts of it here.").weak().small());
                        let mut s = t.clone();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.add(egui::TextEdit::multiline(&mut s).desired_width(f32::INFINITY).desired_rows(20));
                        });
                    }
                    Err(e) => {
                        ui.label(RichText::new(e.clone()).color(Color32::from_rgb(0xE0, 0x70, 0x70)));
                    }
                }
            });
        }
        if close_text {
            ed.ocr_text = None;
        }

        // canvas
        let area = ui.available_rect_before_wrap().shrink(16.0);
        let ppp = ctx.pixels_per_point();
        let (iw, ih) = (ed.doc.base.width() as f32, ed.doc.base.height() as f32);
        let fit_s = fit(area, [iw, ih], ppp).width() / iw;
        // zoom: toolbar/keys, Ctrl+wheel (kept under the mouse), wheel and middle button move
        let hover = ctx.pointer_hover_pos().filter(|p| area.contains(*p));
        let old_s = ed.zoom.unwrap_or(fit_s);
        let mut new_s = old_s;
        let mut anchor = area.center();
        match ed.zoom_req.take() {
            Some(z) if z == 0.0 => {
                ed.zoom = None;
                ed.pan = egui::Vec2::ZERO;
                new_s = fit_s;
            }
            Some(z) if z < 0.0 => new_s = 1.0 / ppp,
            Some(z) => new_s = old_s * z,
            None => {}
        }
        if let Some(h) = hover {
            let zd = ctx.input(|i| i.zoom_delta());
            if zd != 1.0 {
                new_s = old_s * zd;
                anchor = h;
            }
        }
        let max_s = 16.0 / ppp;
        let min_s = fit_s.min(0.05);
        if new_s != old_s {
            new_s = new_s.clamp(min_s, max_s);
            // close to "fit" snaps back to fit
            if (new_s - fit_s).abs() / fit_s < 0.02 {
                ed.zoom = None;
                ed.pan = egui::Vec2::ZERO;
            } else {
                let c = area.center() + ed.pan;
                let ip = (anchor - c) / old_s; // picture point under the anchor (from the middle)
                ed.zoom = Some(new_s);
                ed.pan = (anchor - ip * new_s) - area.center();
            }
        }
        let s = ed.zoom.unwrap_or(fit_s);
        if ed.zoom.is_some() && hover.is_some() {
            let (scroll, mid) = ctx.input(|i| (i.smooth_scroll_delta, if i.pointer.middle_down() { i.pointer.delta() } else { egui::Vec2::ZERO }));
            if !ctx.input(|i| i.modifiers.command) {
                ed.pan += scroll;
            }
            ed.pan += mid;
        }
        // keep the picture on screen: centred when smaller than the canvas, edges covered when bigger
        let (pw, ph) = (iw * s, ih * s);
        let lim = |p: f32, size: f32, room: f32| if size <= room { 0.0 } else { p.clamp(-(size - room) / 2.0, (size - room) / 2.0) };
        ed.pan = vec2(lim(ed.pan.x, pw, area.width()), lim(ed.pan.y, ph, area.height()));
        let pic = Rect::from_center_size(area.center() + ed.pan, vec2(pw, ph));
        let to_img = |p: Pos2| ((p.x - pic.left()) / s, (p.y - pic.top()) / s);
        let to_scr = |p: (f32, f32)| pos2(pic.left() + p.0 * s, pic.top() + p.1 * s);
        let resp = ui.interact(pic.intersect(area.expand(16.0)), ui.scope_id().with("canvas"), Sense::click_and_drag());
        let painter = ui.painter_at(area.expand(16.0));
        let color = self.settings.pen_color;
        let width = self.settings.pen_width;

        // input
        let p_img = resp.interact_pointer_pos().map(to_img);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            // start exactly where the button went down, not where the drag was noticed
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()).map(to_img).or(p_img) {
                ed.drag = Some(p);
                ed.drawing = match ed.tool {
                    Tool::Pen => Some(Mark { kind: Kind::Pen(vec![p]), color, width }),
                    Tool::Highlighter => Some(Mark { kind: Kind::Highlight(vec![p]), color, width: width * 4.0 + 8.0 }),
                    Tool::Rect => Some(Mark { kind: Kind::Rect(p, p), color, width }),
                    Tool::Arrow => Some(Mark { kind: Kind::Arrow(p, p), color, width }),
                    Tool::Blur => Some(Mark { kind: Kind::Blur(p, p), color, width: 0.0 }),
                    _ => None,
                };
            }
        }
        if let (Some(m), Some(p)) = (&mut ed.drawing, p_img) {
            match &mut m.kind {
                Kind::Pen(v) | Kind::Highlight(v) => {
                    if v.last().map(|l| (l.0 - p.0).abs() + (l.1 - p.1).abs() > 1.0).unwrap_or(true) {
                        v.push(p);
                    }
                }
                Kind::Rect(_, b) | Kind::Arrow(_, b) | Kind::Blur(_, b) => *b = p,
            }
        }
        let mut crop_preview = None;
        if ed.tool == Tool::Crop {
            if let (Some(a), Some(p)) = (ed.drag, p_img) {
                crop_preview = Some((a, p));
            }
        }
        if resp.drag_stopped() {
            if let Some(m) = ed.drawing.take() {
                ed.doc.push(m);
                ctx.request_repaint();
            }
            if let Some((a, b)) = crop_preview.take() {
                let (x0, y0, x1, y1) = editor::norm(a, b);
                if x1 - x0 > 4.0 && y1 - y0 > 4.0 {
                    let cur = ed.doc.crop.unwrap_or(PRect { x: 0, y: 0, w: iw as i32, h: ih as i32 });
                    if let Some(c) = (PRect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 }).intersect(&cur) {
                        ed.doc.set_crop(Some(c));
                    }
                }
            }
            ed.drag = None;
            if self.settings.copy_to_clipboard {
                copy = true; // like the Snipping Tool: edits are copied right away
            }
        }
        if ed.tool == Tool::Eraser && (resp.clicked() || resp.dragged()) {
            if let Some(p) = p_img {
                if ed.doc.erase_at(p, 6.0 / s) && self.settings.copy_to_clipboard {
                    copy = true;
                }
            }
        }
        if resp.hovered() {
            ctx.set_cursor_icon(if ed.tool == Tool::Eraser { egui::CursorIcon::Default } else { egui::CursorIcon::Crosshair });
        }

        // the picture is only uploaded again when the blurred areas change
        let mut key: u64 = 1469598103934665603;
        for m in &ed.doc.marks {
            if let Kind::Blur(a, b) = m.kind {
                for v in [a.0, a.1, b.0, b.1] {
                    key = (key ^ v.to_bits() as u64).wrapping_mul(1099511628211);
                }
            }
        }
        if ed.tex.as_ref().map(|t| t.0) != Some(key) {
            let shown = ed.doc.blurred_base();
            ed.tex = Some((key, tex_from(ctx, "edit", &shown)));
        }
        painter.rect_filled(pic.expand(1.0), 0.0, Color32::from_gray(70));
        painter.image(ed.tex.as_ref().unwrap().1.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        // draw marks (and the one being drawn)
        let marks: Vec<&Mark> = ed.doc.marks.iter().chain(ed.drawing.iter()).collect();
        for m in marks {
            let st = Stroke::new(m.width * s, color32(m.color));
            match &m.kind {
                Kind::Pen(v) => {
                    let pts: Vec<Pos2> = v.iter().map(|p| to_scr(*p)).collect();
                    if pts.len() == 1 {
                        painter.circle_filled(pts[0], m.width * s / 2.0, color32(m.color));
                    } else {
                        painter.add(egui::Shape::line(pts, st));
                    }
                }
                Kind::Highlight(v) => {
                    let c = m.color;
                    let pts: Vec<Pos2> = v.iter().map(|p| to_scr(*p)).collect();
                    painter.add(egui::Shape::line(pts, Stroke::new(m.width * s, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 110))));
                }
                Kind::Rect(a, b) => {
                    painter.rect_stroke(Rect::from_two_pos(to_scr(*a), to_scr(*b)), 0.0, st, egui::StrokeKind::Middle);
                }
                Kind::Arrow(a, b) => {
                    for seg in editor::arrow_lines(*a, *b, m.width) {
                        painter.add(egui::Shape::line(seg.into_iter().map(to_scr).collect(), st));
                    }
                }
                Kind::Blur(a, b) => {
                    if ed.drawing.as_ref().map(|d| std::ptr::eq(d, m)).unwrap_or(false) {
                        painter.rect_filled(Rect::from_two_pos(to_scr(*a), to_scr(*b)), 0.0, Color32::from_gray(128).gamma_multiply(0.6));
                    }
                }
            }
        }
        // crop: darken what is cut away
        let crop_r = crop_preview
            .map(|(a, b)| {
                let (x0, y0, x1, y1) = editor::norm(a, b);
                Rect::from_min_max(to_scr((x0, y0)), to_scr((x1, y1)))
            })
            .or(ed.doc.crop.map(|c| Rect::from_min_size(to_scr((c.x as f32, c.y as f32)), vec2(c.w as f32 * s, c.h as f32 * s))));
        if let Some(r) = crop_r {
            let dim = Color32::from_black_alpha(160);
            painter.rect_filled(Rect::from_min_max(pic.min, pos2(pic.right(), r.top())), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(pic.left(), r.bottom()), pic.max), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(pic.left(), r.top()), pos2(r.left(), r.bottom())), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(r.right(), r.top()), pos2(pic.right(), r.bottom())), 0.0, dim);
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
        }

        if copy {
            let img = ed.doc.flatten();
            let ok = self.copy_image(&img);
            if !ctx.input(|i| i.pointer.any_down()) {
                if ok && !resp.drag_stopped() {
                    self.flash("Copied.".into());
                }
            }
        }
        if save_as {
            let ed = self.editor.as_mut().unwrap();
            let name = ed.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Screenshot.png".into());
            if let Some(p) = rfd::FileDialog::new().set_file_name(&name).add_filter("PNG picture", &["png"]).add_filter("JPEG picture", &["jpg", "jpeg"]).save_file() {
                let img = ed.doc.flatten();
                let r = if p.extension().map(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")).unwrap_or(false) {
                    image::DynamicImage::ImageRgba8(img).to_rgb8().save(&p)
                } else {
                    img.save(&p)
                };
                match r {
                    Ok(()) => {
                        ed.path = Some(p.clone());
                        ed.saved_rev = ed.doc.rev;
                        self.flash(format!("Saved {}", p.display()));
                    }
                    Err(e) => self.flash(format!("Couldn't save: {e}")),
                }
            }
        }
    }

    fn settings_ui(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    ui.set_max_width(640.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let section = |ui: &mut Ui, t: &str| {
                        ui.add_space(10.0);
                        ui.label(RichText::new(t).strong().size(17.0));
                    };
                    section(ui, "After a screenshot");
                    ui.checkbox(&mut self.settings.copy_to_clipboard, "Copy it to the clipboard (edits too)");
                    ui.checkbox(&mut self.settings.auto_save, "Save it automatically");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Folder: {}", self.settings.save_dir().display())).weak());
                        if ui.button("Change").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.settings.save_dir = Some(d);
                                self.load_history();
                            }
                        }
                    });
                    ui.checkbox(&mut self.settings.open_editor, "Open the editor right away (otherwise a small popup shows it)");

                    section(ui, "Screen recording");
                    ui.checkbox(&mut self.settings.record_sound, "Record what the PC plays (game and video sound)");
                    ui.horizontal(|ui| {
                        ui.label("Smoothness:");
                        for f in [30u32, 60] {
                            ui.selectable_value(&mut self.settings.record_fps, f, format!("{f} frames per second"));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Folder: {}", self.settings.record_dir().display())).weak());
                        if ui.button("Change").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.settings.record_dir = Some(d);
                            }
                        }
                        if ui.button("Open").clicked() {
                            let d = self.settings.record_dir();
                            let _ = std::fs::create_dir_all(&d);
                            system::open_uri(&d.display().to_string());
                        }
                    });
                    #[cfg(windows)]
                    ui.label(RichText::new("Videos are MP4 (H.264), made by your graphics card's own video encoder, so recording barely uses the CPU. The recording bar and frame never show up in the video.").weak().small());
                    #[cfg(not(windows))]
                    ui.label(RichText::new("Recording on Linux uses ffmpeg (X11). Install the ffmpeg package if it isn't there.").weak().small());

                    #[cfg(windows)]
                    {
                        section(ui, "Keys");
                        if ui.checkbox(&mut self.settings.print_screen, "Print Screen takes a screenshot with Floppa Shot").changed() {
                            crate::hotkey::PRINT_SCREEN.store(self.settings.print_screen, std::sync::atomic::Ordering::Relaxed);
                            if self.settings.print_screen {
                                let _ = system::set_windows_print_screen(false);
                                self.status = system::status();
                            }
                        }
                        if ui.checkbox(&mut self.settings.win_shift_s, "Win+Shift+S takes a screenshot with Floppa Shot").changed() {
                            crate::hotkey::WIN_SHIFT_S.store(self.settings.win_shift_s, std::sync::atomic::Ordering::Relaxed);
                        }
                        if ui.checkbox(&mut self.settings.win_shift_r, "Win+Shift+R starts a screen recording (press it again to stop)").changed() {
                            crate::hotkey::WIN_SHIFT_R.store(self.settings.win_shift_r, std::sync::atomic::Ordering::Relaxed);
                        }
                        if ui
                            .checkbox(&mut self.settings.replace_windows_capture, "If Windows opens its own screen capture anyway, close it and use Floppa Shot")
                            .on_hover_text("Some Windows versions open their capture screen before any app sees the key. Floppa Shot then closes it right away and opens its own.")
                            .changed()
                        {
                            crate::hotkey::REPLACE_WINDOWS_CAPTURE.store(self.settings.replace_windows_capture, std::sync::atomic::Ordering::Relaxed);
                        }
                        let seen = crate::hotkey::LAST_SEEN.load(std::sync::atomic::Ordering::Relaxed);
                        let seen_text = if seen == 0 {
                            "Floppa Shot hasn't seen Print Screen or Win+Shift+S since it started.".to_string()
                        } else {
                            let t = chrono::DateTime::from_timestamp(seen as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string()).unwrap_or_default();
                            format!("Floppa Shot last saw the key at {t}.")
                        };
                        ui.label(RichText::new(seen_text).weak().small());
                        ui.ctx().request_repaint_after(Duration::from_secs(1));
                        if (self.settings.print_screen || self.settings.win_shift_s) && !crate::hotkey::RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
                            ui.label(RichText::new("The key catcher isn't running, so Windows keeps the keys. Restart Floppa Shot; if it stays like this, the reason is in %APPDATA%\\FloppaShot\\last-error.txt.").color(Color32::from_rgb(0xE0, 0x70, 0x70)));
                        }
                        ui.label(RichText::new("Floppa Shot waits in the background (tray icon) so the keys work instantly. It uses almost no memory and no CPU while it waits.").weak().small());

                        section(ui, "Make it your screenshot tool");
                        let st = self.status.clone();
                        ui.horizontal(|ui| {
                            ui.label(if st.installed { "1. Installed (Start menu, Installed apps)." } else { "1. Install: Start menu entry, and uninstall like any app." });
                            if !st.running_installed && ui.button(if st.installed { "Update the installed copy" } else { "Install" }).clicked() {
                                match system::install() {
                                    Ok(()) => self.flash("Installed. Floppa Shot is in your Start menu now.".into()),
                                    Err(e) => self.flash(e),
                                }
                                self.status = system::status();
                            }
                        });
                        let mut auto = st.autostart;
                        if ui.checkbox(&mut auto, "2. Start with Windows (so Print Screen works right after you sign in)").changed() {
                            if let Err(e) = system::set_autostart(auto) {
                                self.flash(e);
                            }
                            self.settings.start_with_windows = auto;
                            self.status = system::status();
                        }
                        let mut win_ps = st.windows_print_screen;
                        if ui
                            .checkbox(&mut win_ps, "3. Also let Windows' own screen capture use Print Screen (leave this off; Windows applies it after you sign in again)")
                            .on_hover_text("When this is on, Windows opens its built-in screen capture on Print Screen before Floppa Shot can. Floppa Shot switches it off while its own Print Screen option is on.")
                            .changed()
                        {
                            if let Err(e) = system::set_windows_print_screen(win_ps) {
                                self.flash(e);
                            }
                            if win_ps && self.settings.print_screen {
                                self.flash("Print Screen now opens Windows' capture again, not Floppa Shot.".into());
                            }
                            self.status = system::status();
                        }
                        ui.horizontal(|ui| {
                            match self.snipping_tool {
                                None => {
                                    if ui.button("4. Check for the Windows Snipping Tool").clicked() {
                                        self.snipping_tool = Some(system::snipping_tool_installed());
                                    }
                                }
                                Some(true) => {
                                    ui.label("4. The Snipping Tool app is installed.");
                                    if ui.button("Remove it").on_hover_text("Uninstalls it for your user. You can get it back from the Microsoft Store any time.").clicked() {
                                        match system::remove_snipping_tool() {
                                            Ok(()) => {
                                                self.snipping_tool = Some(false);
                                                self.flash("The Snipping Tool was removed.".into());
                                            }
                                            Err(e) => self.flash(e),
                                        }
                                    }
                                }
                                Some(false) => {
                                    ui.label("4. The Snipping Tool app isn't installed.");
                                    if ui.button("Reinstall it").clicked() {
                                        self.settings.keep_snipping_tool_removed = false;
                                        system::reinstall_snipping_tool();
                                    }
                                }
                            }
                        });
                        let mut keep = self.settings.keep_snipping_tool_removed;
                        if ui
                            .checkbox(&mut keep, "5. Keep it removed (Windows puts it back after updates otherwise)")
                            .on_hover_text("Removes the copy Windows keeps for all users and tells Windows not to reinstall it. Windows asks for admin permission once. Floppa Shot also removes it again if it ever comes back.")
                            .changed()
                        {
                            if keep {
                                match system::keep_snipping_tool_removed() {
                                    Ok(()) => {
                                        self.settings.keep_snipping_tool_removed = true;
                                        self.snipping_tool = Some(false);
                                        self.flash("Done: the Snipping Tool stays removed.".into());
                                    }
                                    Err(e) => {
                                        self.settings.keep_snipping_tool_removed = true;
                                        self.flash(e);
                                    }
                                }
                            } else {
                                self.settings.keep_snipping_tool_removed = false;
                                let _ = system::allow_snipping_tool_back();
                                self.flash("Windows may bring the Snipping Tool back again (or reinstall it from the Store).".into());
                            }
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        section(ui, "Keys");
                        ui.label(if packaged() { "Print Screen and Win+Shift+S are already set up. The command behind them:" } else { "Bind this command to a key in your desktop's keyboard settings:" });
                        let mut cmd = format!("{} --capture", system::installed_exe().display());
                        ui.add(egui::TextEdit::singleline(&mut cmd).desired_width(f32::INFINITY));
                        let st = self.status.clone();
                        if !st.installed && ui.button("Install (app menu entry)").clicked() {
                            match system::install() {
                                Ok(()) => self.flash("Installed.".into()),
                                Err(e) => self.flash(e),
                            }
                            self.status = system::status();
                        }
                    }

                    #[cfg(target_os = "linux")]
                    {
                        section(ui, "Tray");
                        if ui.checkbox(&mut self.settings.tray_icon, "Icon in the tray (New Screenshot, New Screen Recording, Check For Updates)").changed() {
                            self.settings.save();
                            if self.settings.tray_icon {
                                crate::tray_linux::ensure();
                            }
                        }
                        let mut auto = system::tray_autostart();
                        if ui.add_enabled(self.settings.tray_icon, egui::Checkbox::new(&mut auto, "Show it as soon as you sign in")).changed() {
                            if let Err(e) = system::set_tray_autostart(auto) {
                                self.flash(e);
                            }
                        }
                    }

                    section(ui, "Updates");
                    if ui.checkbox(&mut self.settings.check_updates, "Update automatically (looks once a day, the new version counts from the next start)").changed() {
                        self.settings.updates_asked = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(self.upd_rx.is_none(), Button::new(if self.upd_rx.is_some() { "Checking..." } else { "Check now" })).clicked() {
                            let c = ui.ctx().clone();
                            self.check_updates_now(&c);
                        }
                        if let Some(m) = &self.upd_message {
                            ui.label(m.clone());
                        }
                    });
                    section(ui, "About");
                    ui.label(format!("Floppa Shot {}", crate::VERSION));
                    ui.horizontal(|ui| {
                        if ui.link("Website").clicked() {
                            system::open_url("https://floppashot.pages.dev");
                        }
                        if ui.link("Source code").clicked() {
                            system::open_url("https://github.com/KianFloppa/floppa-shot");
                        }
                        if ui.link("Support on Patreon").clicked() {
                            system::open_url("https://www.patreon.com/c/kianfloppa");
                        }
                    });
                    #[cfg(windows)]
                    if ui.button("Quit Floppa Shot (keys stop working until it starts again)").clicked() {
                        self.settings.save();
                        crate::ipc::clear();
                        std::process::exit(0);
                    }
                    ui.add_space(30.0);
                });
            });
        });
        self.settings.save();
    }
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Rectangle => "Rectangle",
        Mode::Window => "Window",
        Mode::FullScreen => "Full screen",
        Mode::Freehand => "Freehand",
        Mode::AllScreens => "All screens",
    }
}

#[allow(dead_code)]
fn _unused(_: CornerRadius) {}

/// See system::packaged (Linux only; Windows always updates itself).
fn packaged() -> bool {
    #[cfg(not(windows))]
    return system::packaged();
    #[cfg(windows)]
    false
}
