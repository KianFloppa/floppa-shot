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
                    fire();
                }
                return 1;
            }
            0x53 /* S */ if !injected && WIN_SHIFT_S.load(Ordering::Relaxed) && WIN_DOWN.load(Ordering::Relaxed) && SHIFT_DOWN.load(Ordering::Relaxed) => {
                if down {
                    seen();
                    TOOK_WIN_COMBO.store(true, Ordering::Relaxed);
                    fire();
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

fn fire() {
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
