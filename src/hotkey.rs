//! Windows: Print Screen and Win+Shift+S open Floppa Shot instead of the Snipping Tool.
//! A low-level keyboard hook sees the keys before Windows does; only those two are taken, every other
//! key goes on untouched. When Win+Shift+S is taken, a harmless unused key is sent before the Win
//! key comes up, so Windows doesn't open the Start menu.



use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub static PRINT_SCREEN: AtomicBool = AtomicBool::new(true);
pub static WIN_SHIFT_S: AtomicBool = AtomicBool::new(true);
/// Win+Shift+R: screen recording
pub static WIN_SHIFT_R: AtomicBool = AtomicBool::new(true);
/// test mode: also react to keys sent by a program (normal use ignores those)
pub static ALLOW_INJECTED: AtomicBool = AtomicBool::new(false);
/// when Print Screen or Win+Shift+S last reached Floppa Shot (seconds since 1970), shown in Settings
pub static LAST_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// whether the hook is in place
pub static RUNNING: AtomicBool = AtomicBool::new(false);
static TOOK_WIN_COMBO: AtomicBool = AtomicBool::new(false);
static CALLBACK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static REC_CALLBACK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static R_HELD: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        let injected = k.flags & LLKHF_INJECTED != 0 && !ALLOW_INJECTED.load(Ordering::Relaxed);
        let down = wp as u32 == WM_KEYDOWN || wp as u32 == WM_SYSKEYDOWN;
        let vk = k.vkCode as u16;
        if matches!(vk, VK_LWIN | VK_RWIN | VK_SNAPSHOT | 0x53 | 0x52) && !(k.flags & LLKHF_INJECTED != 0 && vk == 0xE8) {
            let line = format!("key {} {} injected={} winHeld={} shiftHeld={}", key_name(vk), if down { "down" } else { "up" }, k.flags & LLKHF_INJECTED != 0, WIN_AT.load(Ordering::Relaxed) != 0, SHIFT_AT.load(Ordering::Relaxed) != 0);
            std::thread::spawn(move || crate::diag::log(line));
        }
        match vk {
            VK_LWIN | VK_RWIN => {
                if down {
                    mark_down(&WIN_AT);
                    arm_watch();
                } else {
                    WIN_AT.store(0, Ordering::Relaxed);
                    if TOOK_WIN_COMBO.swap(false, Ordering::Relaxed) {
                        // an unused key in between, so releasing Win doesn't open Start
                        unsafe { tap(0xE8) };
                    }
                }
            }
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => {
                if down { mark_down(&SHIFT_AT) } else { SHIFT_AT.store(0, Ordering::Relaxed) }
            }
            // For each taken key, its release is always matched to its press, whatever order the keys are let go in.
            // (Before: letting go of Win first left S counted as held, so the next press was ignored.)
            VK_SNAPSHOT if !injected && PRINT_SCREEN.load(Ordering::Relaxed) => {
                if down {
                    if PS_HELD.load(Ordering::Relaxed) {
                        return 1; // key repeat of a press already taken
                    }
                    if !win_held() {
                        arm_watch();
                        seen();
                        PS_HELD.store(true, Ordering::Relaxed);
                        fire();
                        return 1;
                    }
                } else if PS_HELD.swap(false, Ordering::Relaxed) {
                    return 1;
                }
            }
            0x53 /* S */ if !injected && WIN_SHIFT_S.load(Ordering::Relaxed) => {
                if down {
                    if S_HELD.load(Ordering::Relaxed) {
                        return 1;
                    }
                    if win_shift_held() {
                        seen();
                        TOOK_WIN_COMBO.store(true, Ordering::Relaxed);
                        S_HELD.store(true, Ordering::Relaxed);
                        fire();
                        return 1;
                    }
                } else if S_HELD.swap(false, Ordering::Relaxed) {
                    return 1;
                }
            }
            0x52 /* R */ if !injected && WIN_SHIFT_R.load(Ordering::Relaxed) => {
                if down {
                    if R_HELD.load(Ordering::Relaxed) {
                        return 1;
                    }
                    if win_shift_held() {
                        seen();
                        TOOK_WIN_COMBO.store(true, Ordering::Relaxed);
                        R_HELD.store(true, Ordering::Relaxed);
                        HOOK_FIRE_MS.store(now_ms(), Ordering::Relaxed); // Windows' capture screen may open too
                        std::thread::spawn(|| {
                            if let Some(cb) = REC_CALLBACK.get() {
                                cb();
                            }
                        });
                        return 1;
                    }
                } else if R_HELD.swap(false, Ordering::Relaxed) {
                    return 1;
                }
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}

/// When Win / Shift went down (ms since 1970), 0 = up. Kept by the hook itself, so a fast Win+Shift+S is never missed
/// (Windows' own key state can lag a few ms behind the hook, which made 1.1.2 ignore quick presses).
static WIN_AT: AtomicU64 = AtomicU64::new(0);
static SHIFT_AT: AtomicU64 = AtomicU64::new(0);

#[inline]
fn mark_down(at: &AtomicU64) {
    if at.load(Ordering::Relaxed) == 0 {
        at.store(now_ms(), Ordering::Relaxed); // key repeat keeps the first time
    }
}

#[inline]
fn async_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

/// Held if the hook saw it go down and either Windows agrees or the press is fresh (< 1.5 s). An old press that
/// Windows says is up means its release never reached the hook (Win+L, an admin window, a game): forget it.
/// That stops plain Shift+S from opening Floppa Shot after a missed release.
#[inline]
fn mod_held(at: &AtomicU64, keys: &[u16]) -> bool {
    let t = at.load(Ordering::Relaxed);
    if t == 0 {
        return false;
    }
    if keys.iter().any(|&k| async_down(k)) || now_ms().saturating_sub(t) < 1500 {
        return true;
    }
    at.store(0, Ordering::Relaxed);
    false
}

#[inline]
fn win_held() -> bool {
    mod_held(&WIN_AT, &[VK_LWIN, VK_RWIN])
}

#[inline]
fn win_shift_held() -> bool {
    win_held() && mod_held(&SHIFT_AT, &[VK_SHIFT, VK_LSHIFT, VK_RSHIFT])
}

fn seen() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    LAST_SEEN.store(now, Ordering::Relaxed);
}

static PS_HELD: AtomicBool = AtomicBool::new(false);
static S_HELD: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// When the hook last opened a capture. Only Windows' own capture screen (closed by the watcher) checks it,
/// so one key press never gives two captures. Key presses themselves are never blocked by time:
/// the *_HELD flags already stop key repeat, so pressing again right away always works.
static HOOK_FIRE_MS: AtomicU64 = AtomicU64::new(0);

/// For the watcher only: skip if the hook already handled this same key press.
fn should_fire() -> bool {
    now_ms().saturating_sub(HOOK_FIRE_MS.load(Ordering::Relaxed)) >= 1500
}

/// Called when a capture screen closes. While it was open, Windows often never told the hook that S (and Win)
/// came up (seen in a user's key log), so the next press of S looked like the old one still held and was ignored:
/// "works only every second time". Here the remembered keys are set to what Windows says is held right now.
pub fn keys_reset() {
    for (held, vk) in [(&S_HELD, 0x53u16), (&R_HELD, 0x52), (&PS_HELD, VK_SNAPSHOT)] {
        if !async_down(vk) {
            held.store(false, Ordering::Relaxed);
        }
    }
    if !(async_down(VK_LWIN) || async_down(VK_RWIN)) {
        WIN_AT.store(0, Ordering::Relaxed);
    }
    if !(async_down(VK_SHIFT) || async_down(VK_LSHIFT) || async_down(VK_RSHIFT)) {
        SHIFT_AT.store(0, Ordering::Relaxed);
    }
    crate::diag::log("hotkey: key state checked with Windows after the capture screen closed");
}

fn key_name(vk: u16) -> &'static str {
    match vk {
        VK_LWIN | VK_RWIN => "Win",
        VK_SNAPSHOT => "PrintScreen",
        0x53 => "S",
        0x52 => "R",
        _ => "?",
    }
}

fn fire() {
    HOOK_FIRE_MS.store(now_ms(), Ordering::Relaxed);
    std::thread::spawn(|| crate::diag::log("hook: taken, opening capture"));
    // never block the hook: Windows drops slow hooks
    std::thread::spawn(|| {
        if let Some(cb) = CALLBACK.get() {
            cb();
        }
    });
}

unsafe fn tap(vk: u16) {
    let mut inputs: [INPUT; 2] = unsafe { std::mem::zeroed() };
    for (i, up) in [(0usize, 0u32), (1, KEYEVENTF_KEYUP)] {
        inputs[i].r#type = INPUT_KEYBOARD;
        inputs[i].Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: up, time: 0, dwExtraInfo: 0 };
    }
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

/// What Win+Shift+R does (set before `start`).
pub fn on_record(f: impl Fn() + Send + Sync + 'static) {
    let _ = REC_CALLBACK.set(Box::new(f));
}

/// Starts the hook on its own thread (it needs a message loop). `on_key` runs on a new thread each time.
pub fn start(on_key: impl Fn() + Send + Sync + 'static) {
    if CALLBACK.set(Box::new(on_key)).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("keys".into())
        .spawn(|| unsafe {
            // a global hook needs this program's module handle; without it some Windows versions refuse it
            let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0);
            if h.is_null() {
                let err = windows_sys::Win32::Foundation::GetLastError();
                let msg = format!("The keyboard hook couldn't start (Windows error {err}), so Print Screen can't be taken over.\n");
                let _ = std::fs::create_dir_all(crate::settings::config_dir());
                let _ = std::fs::write(crate::settings::config_dir().join("last-error.txt"), &msg);
                return;
            }
            RUNNING.store(true, Ordering::Relaxed);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(h);
        })
        .ok();
}

/// Automated test: hooks the keyboard, sends Print Screen, and reports whether Floppa Shot caught it.
pub fn selftest() -> bool {
    use std::sync::atomic::AtomicUsize;
    static HITS: AtomicUsize = AtomicUsize::new(0);
    ALLOW_INJECTED.store(true, Ordering::Relaxed);
    start(|| {
        HITS.fetch_add(1, Ordering::Relaxed);
    });
    for _ in 0..50 {
        if RUNNING.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if !RUNNING.load(Ordering::Relaxed) {
        eprintln!("hooktest: the hook didn't start");
        return false;
    }
    let wait_hits = |n: usize| {
        for _ in 0..40 {
            if HITS.load(Ordering::Relaxed) >= n {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    };
    let pause = || {
        std::thread::sleep(std::time::Duration::from_millis(150));
    };
    unsafe { tap(VK_SNAPSHOT) };
    if !wait_hits(1) {
        eprintln!("hooktest: Print Screen was not caught");
        return false;
    }
    println!("hooktest: Print Screen was caught");
    // the old bug: Win counted as held after its release was missed, so Shift+S alone opened Floppa Shot
    pause();
    unsafe { press(&[(VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false)]) };
    std::thread::sleep(std::time::Duration::from_millis(600));
    if HITS.load(Ordering::Relaxed) != 1 {
        eprintln!("hooktest: Shift+S without Win opened Floppa Shot");
        return false;
    }
    println!("hooktest: Shift+S alone is ignored");
    pause();
    unsafe { press(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false), (VK_LWIN, false)]) };
    if !wait_hits(2) {
        eprintln!("hooktest: Win+Shift+S was not caught");
        return false;
    }
    println!("hooktest: Win+Shift+S was caught");
    // the "press it 3 times" bug: Win and Shift let go before S, then the very next press must work
    pause();
    unsafe { press(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (VK_LWIN, false), (VK_SHIFT, false), (0x53, false)]) };
    if !wait_hits(3) {
        eprintln!("hooktest: Win+Shift+S (Win let go first) was not caught");
        return false;
    }
    pause();
    unsafe { press(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false), (VK_LWIN, false)]) };
    if !wait_hits(4) {
        eprintln!("hooktest: the press after letting Win go first was ignored");
        return false;
    }
    println!("hooktest: every press counts, whatever order the keys are let go in");
    // a fast combo: all three keys within a few ms
    pause();
    unsafe { press_fast(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false), (VK_LWIN, false)]) };
    if !wait_hits(5) {
        eprintln!("hooktest: a fast Win+Shift+S was missed");
        return false;
    }
    println!("hooktest: fast Win+Shift+S was caught");
    // a Win press whose release never arrived (after Win+L): plain Shift+S must not open Floppa Shot
    pause();
    WIN_AT.store(now_ms() - 5000, Ordering::Relaxed);
    unsafe { press(&[(VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false)]) };
    std::thread::sleep(std::time::Duration::from_millis(600));
    if HITS.load(Ordering::Relaxed) != 5 {
        eprintln!("hooktest: Shift+S after a lost Win release opened Floppa Shot");
        return false;
    }
    println!("hooktest: a lost Win release is ignored");
    // the 1.1.3 bug: a second press right after the first was ignored for over a second
    WIN_AT.store(0, Ordering::Relaxed);
    for n in 6..=10 {
        unsafe { press_fast(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false), (VK_LWIN, false)]) };
        if !wait_hits(n) {
            eprintln!("hooktest: Win+Shift+S pressed again right away was missed (press {})", n - 5);
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    for n in 11..=15 {
        unsafe { press_fast(&[(VK_SNAPSHOT, true), (VK_SNAPSHOT, false)]) };
        if !wait_hits(n) {
            eprintln!("hooktest: Print Screen pressed again right away was missed (press {})", n - 10);
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    println!("hooktest: 5 quick presses in a row all caught (Win+Shift+S and Print Screen)");
    // the bug from the user's key log: S's release got lost while the capture screen was open
    S_HELD.store(true, Ordering::Relaxed);
    WIN_AT.store(now_ms(), Ordering::Relaxed);
    keys_reset();
    unsafe { press_fast(&[(VK_LWIN, true), (VK_SHIFT, true), (0x53, true), (0x53, false), (VK_SHIFT, false), (VK_LWIN, false)]) };
    if !wait_hits(16) {
        eprintln!("hooktest: the press after a lost S release was ignored");
        return false;
    }
    println!("hooktest: a lost S release no longer eats the next press");
    true
}

unsafe fn press_fast(keys: &[(u16, bool)]) {
    let mut v: Vec<INPUT> = Vec::new();
    for &(vk, down) in keys {
        let mut i: INPUT = unsafe { std::mem::zeroed() };
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if down { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: 0 };
        v.push(i);
    }
    unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

unsafe fn press(keys: &[(u16, bool)]) {
    for &(vk, down) in keys {
        let mut i: INPUT = unsafe { std::mem::zeroed() };
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if down { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: 0 };
        unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

/// Whether Windows' own capture screen is closed and replaced by Floppa Shot's when it opens.
pub static REPLACE_WINDOWS_CAPTURE: AtomicBool = AtomicBool::new(true);

/// The watcher only looks for Windows' capture screen for a few seconds after a key that can open it
/// (Win or Print Screen); the rest of the time it sleeps and costs nothing.
static WATCH_UNTIL_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static WATCH_THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
/// the program name to watch for; only the CI test changes it (Windows won't start a copy named like its own)
pub static WATCH_NAME: OnceLock<String> = OnceLock::new();

fn arm_watch() {
    WATCH_UNTIL_MS.store(now_ms() + 3000, Ordering::Relaxed);
    if let Some(t) = WATCH_THREAD.get() {
        t.unpark();
    }
}

/// Windows may open its built-in capture screen (ScreenClippingHost.exe) itself, before any app sees the key.
/// This watches for a freshly started one, closes it and calls `on_open` instead (Floppa Shot's capture).
pub fn start_watch(on_open: impl Fn() + Send + Sync + 'static) {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::*;
    std::thread::Builder::new()
        .name("capture-watch".into())
        .spawn(move || {
            let _ = WATCH_THREAD.set(std::thread::current());
            start_foreground_watch();
            let mut handled: Vec<u32> = Vec::new();
            loop {
                if now_ms() < WATCH_UNTIL_MS.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                } else if RUNNING.load(Ordering::Relaxed) {
                    // asleep until the hook sees Win or Print Screen
                    std::thread::park();
                    continue;
                } else {
                    // no hook (it couldn't start): fall back to a slow check
                    std::thread::sleep(std::time::Duration::from_millis(1000));
                }
                if !REPLACE_WINDOWS_CAPTURE.load(Ordering::Relaxed) || !(PRINT_SCREEN.load(Ordering::Relaxed) || WIN_SHIFT_S.load(Ordering::Relaxed) || WIN_SHIFT_R.load(Ordering::Relaxed)) {
                    continue;
                }
                unsafe {
                    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                    if snap == INVALID_HANDLE_VALUE {
                        continue;
                    }
                    let mut e: PROCESSENTRY32W = std::mem::zeroed();
                    e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                    let mut found = Vec::new();
                    if Process32FirstW(snap, &mut e) != 0 {
                        loop {
                            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                            let name = String::from_utf16_lossy(&e.szExeFile[..n]).to_ascii_lowercase();
                            if name == WATCH_NAME.get().map(String::as_str).unwrap_or("screenclippinghost.exe") {
                                found.push(e.th32ProcessID);
                            }
                            if Process32NextW(snap, &mut e) == 0 {
                                break;
                            }
                        }
                    }
                    CloseHandle(snap);
                    handled.retain(|p| found.contains(p));
                    for pid in found {
                        let front = FRONT_PID.load(Ordering::Relaxed) == pid;
                        if (handled.contains(&pid) && !front) || pid == std::process::id() {
                            continue;
                        }
                        if front {
                            FRONT_PID.store(0, Ordering::Relaxed);
                        }
                        handled.push(pid);
                        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                        if h.is_null() {
                            continue;
                        }
                        // only one that just opened (it can also sit in the background after use)
                        let (mut c, mut x, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
                        let mut fresh = false;
                        if GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) != 0 {
                            let mut now: FILETIME = std::mem::zeroed();
                            windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now);
                            let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                            fresh = t(now).saturating_sub(t(c)) < 30_000_000; // 3 seconds
                        }
                        fresh |= front;
                        crate::diag::log(format!("watcher: Windows' capture screen found (pid {pid}, fresh={fresh})"));
                        if fresh {
                            TerminateProcess(h, 0);
                            seen();
                            CloseHandle(h);
                            // let its dimmed screen disappear before Floppa Shot takes the picture
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            if should_fire() {
                                crate::diag::log("watcher: closed it, opening capture");
                                on_open();
                            } else {
                                crate::diag::log("watcher: closed it (the hook already handled this press)");
                            }
                        } else {
                            CloseHandle(h);
                        }
                    }
                }
            }
        })
        .ok();
}

/// Windows hides key presses from normal apps while an admin window (Task Manager, an installer, some games)
/// is in front, so the hook never sees Win+Shift+S and the watcher above stays asleep. This wakes it whenever
/// any window comes to the front that belongs to Windows' capture screen, which Windows reports to every app.
/// Windows' capture screen that just came to the front: closed even if the program was started earlier
/// (Windows can keep it in the background and reuse it)
static FRONT_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn start_foreground_watch() {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    unsafe extern "system" fn on_front(_h: HWINEVENTHOOK, _ev: u32, hwnd: HWND, _o: i32, _c: i32, _t: u32, _ms: u32) {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return;
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return;
            }
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            if !ok {
                return;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
            let want = WATCH_NAME.get().map(String::as_str).unwrap_or("screenclippinghost.exe");
            if path.ends_with(&format!("\\{want}")) {
                crate::diag::log("watcher: Windows' capture screen came to the front");
                FRONT_PID.store(pid, Ordering::Relaxed);
                arm_watch();
            }
        }
    }
    std::thread::Builder::new()
        .name("front-watch".into())
        .spawn(|| unsafe {
            const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
            const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
            let h = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
            if h.is_null() {
                crate::diag::log("watcher: couldn't watch for windows coming to the front");
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .ok();
}
