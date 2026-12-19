//! Windows: Print Screen and Win+Shift+S open Floppa Shot instead of the Snipping Tool.
//! A low-level keyboard hook sees the keys before Windows does; only those two are taken, every other
//! key goes on untouched. When Win+Shift+S is taken, a harmless unused key is sent before the Win
//! key comes up, so Windows doesn't open the Start menu.



use std::sync::atomic::{AtomicBool, Ordering};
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
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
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
        match vk {
            VK_LWIN | VK_RWIN => {
                WIN_DOWN.store(down, Ordering::Relaxed);
                if !down && TOOK_WIN_COMBO.swap(false, Ordering::Relaxed) {
                    // an unused key in between, so releasing Win doesn't open Start
                    unsafe { tap(0xE8) };
                }
            }
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => SHIFT_DOWN.store(down, Ordering::Relaxed),
            VK_SNAPSHOT if !injected && PRINT_SCREEN.load(Ordering::Relaxed) && !WIN_DOWN.load(Ordering::Relaxed) => {
                if down {
                    seen();
                    // a held key repeats: only the first press counts
                    if !PS_HELD.swap(true, Ordering::Relaxed) {
                        fire();
                    }
                } else {
                    PS_HELD.store(false, Ordering::Relaxed);
                }
                return 1;
            }
            0x53 /* S */ if !injected && WIN_SHIFT_S.load(Ordering::Relaxed) && WIN_DOWN.load(Ordering::Relaxed) && SHIFT_DOWN.load(Ordering::Relaxed) => {
                if down {
                    seen();
                    TOOK_WIN_COMBO.store(true, Ordering::Relaxed);
                    if !S_HELD.swap(true, Ordering::Relaxed) {
                        fire();
                    }
                } else {
                    S_HELD.store(false, Ordering::Relaxed);
                }
                return 1;
            }
            0x52 /* R */ if !injected && WIN_SHIFT_R.load(Ordering::Relaxed) && WIN_DOWN.load(Ordering::Relaxed) && SHIFT_DOWN.load(Ordering::Relaxed) => {
                if down {
                    seen();
                    TOOK_WIN_COMBO.store(true, Ordering::Relaxed);
                    if !R_HELD.swap(true, Ordering::Relaxed) {
                        LAST_FIRE_MS.store(now_ms(), Ordering::Relaxed); // Windows' capture screen may open too
                        std::thread::spawn(|| {
                            if let Some(cb) = REC_CALLBACK.get() {
                                cb();
                            }
                        });
                    }
                } else {
                    R_HELD.store(false, Ordering::Relaxed);
                }
                return 1;
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}

fn seen() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    LAST_SEEN.store(now, Ordering::Relaxed);
}

static PS_HELD: AtomicBool = AtomicBool::new(false);
static S_HELD: AtomicBool = AtomicBool::new(false);
static LAST_FIRE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// One screenshot per press: ignores key repeat and a second trigger right after the first
/// (holding the keys, or Windows' capture screen opening as well).
fn should_fire() -> bool {
    let now = now_ms();
    let last = LAST_FIRE_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 2000 {
        return false;
    }
    LAST_FIRE_MS.store(now, Ordering::Relaxed);
    true
}

fn fire() {
    if !should_fire() {
        return;
    }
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
    unsafe { tap(VK_SNAPSHOT) };
    for _ in 0..40 {
        if HITS.load(Ordering::Relaxed) > 0 {
            println!("hooktest: Print Screen was caught");
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    eprintln!("hooktest: Print Screen was not caught");
    false
}

/// Whether Windows' own capture screen is closed and replaced by Floppa Shot's when it opens.
pub static REPLACE_WINDOWS_CAPTURE: AtomicBool = AtomicBool::new(true);

/// Windows may open its built-in capture screen (ScreenClippingHost.exe) itself, before any app sees the key.
/// This watches for a freshly started one, closes it and calls `on_open` instead (Floppa Shot's capture).
pub fn start_watch(on_open: impl Fn() + Send + Sync + 'static) {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::*;
    std::thread::Builder::new()
        .name("capture-watch".into())
        .spawn(move || {
            let mut handled: Vec<u32> = Vec::new();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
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
                            if name == "screenclippinghost.exe" {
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
                        if handled.contains(&pid) {
                            continue;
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
                        if fresh {
                            TerminateProcess(h, 0);
                            seen();
                            CloseHandle(h);
                            // let its dimmed screen disappear before Floppa Shot takes the picture
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            if should_fire() {
                                on_open();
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
