//! Installing, starting with Windows, and replacing the Snipping Tool. Everything is per user (no admin)
//! and can be undone.

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub installed: bool,
    pub running_installed: bool,
    pub autostart: bool,
    /// Windows' own "Print Screen opens screen capture" setting
    pub windows_print_screen: bool,
}

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub use linux::*;

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;
    use winreg::enums::*;
    use winreg::RegKey;

    const NO_WINDOW: u32 = 0x0800_0000;
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FloppaShot";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn install_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\"));
        base.join("Programs").join("Floppa Shot")
    }
    pub fn installed_exe() -> PathBuf {
        install_dir().join("FloppaShot.exe")
    }
    fn current_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_default()
    }
    fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
        let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
        let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
        ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
    }
    fn start_menu_link() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        base.join(r"Microsoft\Windows\Start Menu\Programs\Floppa Shot.lnk")
    }
    pub fn target_exe() -> PathBuf {
        if installed_exe().is_file() {
            installed_exe()
        } else {
            current_exe()
        }
    }

    pub fn status() -> Status {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let autostart = hkcu.open_subkey(RUN).and_then(|k| k.get_value::<String, _>("Floppa Shot")).is_ok();
        // Windows 11 turns "Print Screen opens screen capture" on by default (value missing = on)
        let ps: u32 = hkcu.open_subkey(r"Control Panel\Keyboard").and_then(|k| k.get_value("PrintScreenKeyForSnippingEnabled")).unwrap_or(1);
        let installed = installed_exe().is_file();
        Status { installed, running_installed: installed && same(&current_exe(), &installed_exe()), autostart, windows_print_screen: ps != 0 }
    }

    fn powershell(script: &str) -> Result<String, String> {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
            .creation_flags(NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().lines().next().unwrap_or("PowerShell failed").to_string())
        }
    }
    fn ps_quote(s: &str) -> String {
        s.replace('\'', "''")
    }

    /// Starts in the background (tray) when Windows starts, so the keys work right away.
    pub fn set_autostart(on: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (k, _) = hkcu.create_subkey(RUN).map_err(|e| e.to_string())?;
        if on {
            k.set_value("Floppa Shot", &format!("\"{}\" --background", target_exe().display())).map_err(|e| e.to_string())
        } else {
            let _ = k.delete_value("Floppa Shot");
            Ok(())
        }
    }

    /// Windows' own Print Screen shortcut to its screen capture. Floppa Shot takes the key anyway while it runs;
    /// switching this off keeps Windows from also reacting when Floppa Shot isn't running.
    pub fn set_windows_print_screen(on: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (k, _) = hkcu.create_subkey(r"Control Panel\Keyboard").map_err(|e| e.to_string())?;
        k.set_value("PrintScreenKeyForSnippingEnabled", &(on as u32)).map_err(|e| e.to_string())?;
        // tell Windows (and Explorer) right away, like the Settings app does
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let area: Vec<u16> = "Control Panel\\Keyboard".encode_utf16().chain(std::iter::once(0)).collect();
            let mut res = 0usize;
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, area.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, &mut res);
        }
        Ok(())
    }

    /// Windows opens its screen capture through the link "ms-screenclip:" (Print Screen, Win+Shift+S, the
    /// Snipping Tool button). Registering Floppa Shot for that link for this user makes Windows open
    /// Floppa Shot instead, even when Windows grabs the key itself. Off = Windows' own capture again.
    pub fn set_screenclip_handler(on: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let base = r"Software\Classes\ms-screenclip";
        if !on {
            // only remove it if Floppa Shot made it
            if hkcu.open_subkey(base).and_then(|k| k.get_value::<String, _>("FloppaShot")).is_ok() {
                let _ = hkcu.delete_subkey_all(base);
            }
            return Ok(());
        }
        let exe = target_exe();
        let (k, _) = hkcu.create_subkey(base).map_err(|e| e.to_string())?;
        k.set_value("", &"URL:Floppa Shot screen capture").map_err(|e| e.to_string())?;
        k.set_value("URL Protocol", &"").map_err(|e| e.to_string())?;
        k.set_value("FloppaShot", &"1").map_err(|e| e.to_string())?;
        let (c, _) = k.create_subkey(r"shell\open\command").map_err(|e| e.to_string())?;
        c.set_value("", &format!("\"{}\" --capture \"%1\"", exe.display())).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn install() -> Result<(), String> {
        let dir = install_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let cur = current_exe();
        if !same(&cur, &installed_exe()) {
            let old = dir.join("FloppaShot.old.exe");
            let _ = std::fs::remove_file(&old);
            if installed_exe().exists() {
                let _ = std::fs::rename(installed_exe(), &old);
            }
            std::fs::copy(&cur, installed_exe()).map_err(|e| format!("Copying failed: {e}"))?;
        }
        let exe = installed_exe();
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (un, _) = hkcu.create_subkey(UNINSTALL).map_err(|e| e.to_string())?;
        let e = |r: std::io::Result<()>| r.map_err(|e| e.to_string());
        e(un.set_value("DisplayName", &"Floppa Shot"))?;
        e(un.set_value("DisplayVersion", &crate::VERSION))?;
        e(un.set_value("Publisher", &"KianFloppa"))?;
        e(un.set_value("DisplayIcon", &format!("\"{}\",0", exe.display())))?;
        e(un.set_value("InstallLocation", &dir.display().to_string()))?;
        e(un.set_value("UninstallString", &format!("\"{}\" --uninstall", exe.display())))?;
        e(un.set_value("URLInfoAbout", &"https://floppashot.pages.dev"))?;
        e(un.set_value("NoModify", &1u32))?;
        e(un.set_value("NoRepair", &1u32))?;
        let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
        e(un.set_value("EstimatedSize", &size_kb))?;
        let script = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Description='Take a screenshot';$s.Save()",
            ps_quote(&start_menu_link().display().to_string()),
            ps_quote(&exe.display().to_string()),
            ps_quote(&dir.display().to_string())
        );
        powershell(&script)?;
        if status().autostart {
            set_autostart(true)?; // point it at the installed copy
        }
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        let _ = set_autostart(false);
        let _ = set_windows_print_screen(true);
        let _ = set_screenclip_handler(false);
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(UNINSTALL);
        let _ = std::fs::remove_file(start_menu_link());
        let dir = install_dir();
        if dir.exists() {
            let _ = Command::new("cmd.exe")
                .args(["/C", &format!("ping 127.0.0.1 -n 3 > nul & rmdir /S /Q \"{}\"", dir.display())])
                .creation_flags(NO_WINDOW)
                .spawn();
        }
        Ok(())
    }

    pub fn snipping_tool_installed() -> bool {
        powershell("if (Get-AppxPackage -Name Microsoft.ScreenSketch) { 'yes' } else { 'no' }").map(|s| s.contains("yes")).unwrap_or(false)
    }
    pub fn remove_snipping_tool() -> Result<(), String> {
        powershell("Get-AppxPackage -Name Microsoft.ScreenSketch | Remove-AppxPackage -ErrorAction Stop").map(|_| ())
    }
    /// Windows keeps a copy of the Snipping Tool for every user and puts it back after updates.
    /// This removes that copy and marks it as removed, so it stays gone (asks for admin once).
    pub fn keep_snipping_tool_removed() -> Result<(), String> {
        remove_snipping_tool().ok();
        let inner = "Get-AppxProvisionedPackage -Online | Where-Object DisplayName -eq 'Microsoft.ScreenSketch' | Remove-AppxProvisionedPackage -Online -AllUsers -ErrorAction SilentlyContinue; \
            New-Item -Force -Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Appx\\AppxAllUserStore\\Deprovisioned\\Microsoft.ScreenSketch_8wekyb3d8bbwe' | Out-Null";
        let script = format!("Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command',\"{}\"", inner.replace('"', "`\""));
        powershell(&script).map(|_| ())?;
        if deprovisioned() {
            Ok(())
        } else {
            Err("Windows didn't allow it (the admin question was declined?). The Snipping Tool is removed for now, but Windows may bring it back.".into())
        }
    }

    /// Whether Windows was told not to bring the Snipping Tool back.
    pub fn deprovisioned() -> bool {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Deprovisioned\Microsoft.ScreenSketch_8wekyb3d8bbwe")
            .is_ok()
    }

    /// Undo of the above: lets Windows bring the Snipping Tool back again.
    pub fn allow_snipping_tool_back() -> Result<(), String> {
        let inner = "Remove-Item -Force -Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Appx\\AppxAllUserStore\\Deprovisioned\\Microsoft.ScreenSketch_8wekyb3d8bbwe' -ErrorAction SilentlyContinue";
        let script = format!("Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command',\"{inner}\"");
        powershell(&script).map(|_| ())
    }

    pub fn reinstall_snipping_tool() {
        // the official Snipping Tool page in the Microsoft Store
        open_uri("ms-windows-store://pdp/?ProductId=9MZ95KL8MR0L");
    }
    pub fn open_uri(uri: &str) {
        let _ = Command::new("explorer.exe").arg(uri).creation_flags(NO_WINDOW).spawn();
    }
    pub fn show_in_folder(p: &std::path::Path) {
        let _ = Command::new("explorer.exe").arg(format!("/select,{}", p.display())).spawn();
    }
}

#[cfg(not(windows))]
mod linux {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn data_home() -> PathBuf {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| crate::settings::home().join(".local/share"))
    }
    /// Installed by the system's package manager (FloppaOS ships it this way): it brings the menu entry,
    /// the keys and the updates, so the app must not install or update a second copy of itself.
    pub fn packaged() -> bool {
        std::env::current_exe().map(|e| e.starts_with("/usr")).unwrap_or(false)
    }
    pub fn installed_exe() -> PathBuf {
        if packaged() {
            return PathBuf::from("/usr/bin/floppa-shot");
        }
        crate::settings::home().join(".local/bin/floppa-shot")
    }
    fn desktop_file() -> PathBuf {
        data_home().join("applications/floppa-shot.desktop")
    }
    /// In the app menu (an entry only for the window's icon doesn't count)
    fn in_menu() -> bool {
        std::fs::read_to_string(desktop_file()).is_ok_and(|t| !crate::linuxtray::hidden_entry(&t))
    }
    pub fn status() -> Status {
        let installed = packaged() || in_menu();
        Status { installed, running_installed: installed, autostart: false, windows_print_screen: false }
    }
    pub fn install() -> Result<(), String> {
        let exe = installed_exe();
        std::fs::create_dir_all(exe.parent().unwrap()).map_err(|e| e.to_string())?;
        let cur = std::env::current_exe().map_err(|e| e.to_string())?;
        if cur != exe {
            let _ = std::fs::remove_file(&exe);
            std::fs::copy(&cur, &exe).map_err(|e| e.to_string())?;
        }
        let icon = data_home().join("icons/hicolor/256x256/apps/floppa-shot.png");
        std::fs::create_dir_all(icon.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&icon, crate::ICON_PNG).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(desktop_file().parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(
            desktop_file(),
            format!("[Desktop Entry]\nType=Application\nName=Floppa Shot\nGenericName=Screenshot tool\nComment=Take a screenshot, mark it up, copy the text\nExec=\"{}\"\nIcon=floppa-shot\nTerminal=false\nCategories=Utility;Graphics;\nKeywords=screenshot;snip;capture;print;\nStartupWMClass=floppa-shot\n", exe.display()),
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    /// The tray icon at sign-in. FloppaOS brings a system-wide entry; the user's own file of the same name goes before it.
    const TRAY_ENTRY: &str = "floppa-shot-tray.desktop";
    fn own_tray_entry() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| crate::settings::home().join(".config")).join("autostart").join(TRAY_ENTRY)
    }
    pub fn tray_autostart() -> bool {
        match std::fs::read_to_string(own_tray_entry()) {
            Ok(t) => !t.lines().any(|l| l == "Hidden=true"),
            Err(_) => std::path::Path::new("/etc/xdg/autostart").join(TRAY_ENTRY).is_file(),
        }
    }
    pub fn set_tray_autostart(on: bool) -> Result<(), String> {
        let f = own_tray_entry();
        let exe = if in_menu() || packaged() { installed_exe() } else { std::env::current_exe().map_err(|e| e.to_string())? };
        std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
        let hidden = if on { "" } else { "Hidden=true\n" };
        std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=Floppa Shot tray icon\nExec=\"{}\" --tray\nIcon=floppa-shot\nTerminal=false\nNoDisplay=true\n{hidden}", exe.display())).map_err(|e| e.to_string())
    }
    pub fn uninstall() -> Result<(), String> {
        let _ = std::fs::remove_file(own_tray_entry());
        let _ = std::fs::remove_file(desktop_file());
        let _ = std::fs::remove_file(installed_exe());
        Ok(())
    }
    pub fn open_uri(uri: &str) {
        let _ = Command::new("xdg-open").arg(uri).spawn();
    }
    pub fn show_in_folder(p: &std::path::Path) {
        if let Some(d) = p.parent() {
            open_uri(&d.display().to_string());
        }
    }
}

pub fn open_url(url: &str) {
    open_uri(url);
}

/// A game has nearly filled the graphics card. Every window of ours takes from the same memory, and with a full card the whole desktop can
/// stop (FloppaOS, 2026-12-29), so then the windows are drawn by the processor. Mesa's drivers say it in /sys (AMD); others: false
#[cfg(target_os = "linux")]
pub fn graphics_memory_is_low() -> bool { low_in(std::path::Path::new("/sys/class/drm")) }
#[cfg(target_os = "linux")]
fn low_in(drm: &std::path::Path) -> bool {
    let number = |d: &std::path::Path, f: &str| std::fs::read_to_string(d.join(f)).ok()?.trim().parse::<u64>().ok();
    let cards = std::fs::read_dir(drm).into_iter().flatten().flatten().map(|e| e.path().join("device"));
    // the biggest one: the card inside a processor always has little
    let biggest = cards.filter_map(|d| Some((number(&d, "mem_info_vram_total")?, number(&d, "mem_info_vram_used")?))).max();
    biggest.is_some_and(|(all, used)| all >= 2 << 30 && all.saturating_sub(used) < 700 << 20)
}
#[cfg(all(test, target_os = "linux"))]
mod memory_tests {
    #[test]
    fn a_full_card() {
        let d = std::env::temp_dir().join(format!("shot-drm-{}", std::process::id()));
        let card = |n: &str, all: u64, used: u64| { let c = d.join(n).join("device"); std::fs::create_dir_all(&c).unwrap(); std::fs::write(c.join("mem_info_vram_total"), format!("{all}\n")).unwrap(); std::fs::write(c.join("mem_info_vram_used"), format!("{used}\n")).unwrap(); };
        assert!(!super::low_in(&d));
        card("card0", 512 << 20, 500 << 20);
        assert!(!super::low_in(&d), "only a small one");
        card("card1", 16 << 30, 10 << 30);
        assert!(!super::low_in(&d));
        card("card1", 16 << 30, (16 << 30) - (400 << 20));
        assert!(super::low_in(&d));
        std::fs::remove_dir_all(d).unwrap();
    }
}
