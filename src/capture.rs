//! Taking the picture: the whole monitor the mouse is on, frozen at the moment of the key press,
//! plus where the visible windows are (for "Window" mode).
//! Windows: GDI screen copy (fast, no extra libraries). Linux: X11 directly; on Wayland the
//! desktop's own screenshot tool is asked for a full-screen picture.

use image::RgbaImage;

/// A rectangle in physical screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PRect {
    pub fn intersect(&self, o: &PRect) -> Option<PRect> {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        if x1 > x0 && y1 > y0 {
            Some(PRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
        } else {
            None
        }
    }
}

pub struct Shot {
    pub img: RgbaImage,
    /// the monitor's area on the desktop (physical pixels)
    pub monitor: PRect,
    /// windows on that monitor, top-most first, relative to the monitor
    pub windows: Vec<(PRect, String)>,
}

/// Cuts a part out of a picture (coordinates in the picture's pixels).
pub fn crop(img: &RgbaImage, r: PRect) -> Option<RgbaImage> {
    let r = r.intersect(&PRect { x: 0, y: 0, w: img.width() as i32, h: img.height() as i32 })?;
    Some(image::imageops::crop_imm(img, r.x as u32, r.y as u32, r.w as u32, r.h as u32).to_image())
}

#[cfg(windows)]
pub fn grab() -> Result<Shot, String> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let m = mi.rcMonitor;
        let monitor = PRect { x: m.left, y: m.top, w: m.right - m.left, h: m.bottom - m.top };

        let img = copy_screen(monitor)?;

        // visible windows, top-most first
        struct Ctx {
            list: Vec<(PRect, String)>,
            mon: PRect,
            own: u32,
        }
        unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
            let c = unsafe { &mut *(lp as *mut Ctx) };
            unsafe {
                if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                    return 1;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, &mut pid);
                if pid == c.own {
                    return 1;
                }
                let mut cloaked = 0u32;
                DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as _, 4);
                if cloaked != 0 {
                    return 1;
                }
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                if ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0 {
                    return 1;
                }
                let mut r: RECT = std::mem::zeroed();
                if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32) != 0 {
                    GetWindowRect(h, &mut r);
                }
                let pr = PRect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
                if pr.w < 40 || pr.h < 30 {
                    return 1;
                }
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
                let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if let Some(v) = pr.intersect(&c.mon) {
                    c.list.push((PRect { x: v.x - c.mon.x, y: v.y - c.mon.y, w: v.w, h: v.h }, title));
                }
            }
            1
        }
        let mut ctx = Ctx { list: Vec::new(), mon: monitor, own: std::process::id() };
        EnumWindows(Some(each), &mut ctx as *mut Ctx as LPARAM);
        Ok(Shot { img, monitor, windows: ctx.list })
    }
}


/// Copies a part of the desktop (physical pixels) with GDI.
#[cfg(windows)]
fn copy_screen(monitor: PRect) -> Result<RgbaImage, String> {
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = monitor.w;
        bi.bmiHeader.biHeight = -monitor.h; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB as u32;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err::<RgbaImage, String>("Couldn't make room for the screenshot.".into());
        }
        let old = SelectObject(mem, dib as _);
        BitBlt(mem, 0, 0, monitor.w, monitor.h, screen, monitor.x, monitor.y, SRCCOPY | CAPTUREBLT);
        let n = (monitor.w * monitor.h * 4) as usize;
        let src = std::slice::from_raw_parts(bits as *const u8, n);
        let mut px = Vec::with_capacity(n);
        for c in src.chunks_exact(4) {
            px.extend_from_slice(&[c[2], c[1], c[0], 255]);
        }
        SelectObject(mem, old);
        DeleteObject(dib as _);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        let img = RgbaImage::from_raw(monitor.w as u32, monitor.h as u32, px).ok_or("Bad screenshot size")?;
        Ok(img)
    }
}

/// All screens at once, as one picture.
#[cfg(windows)]
pub fn grab_all() -> Result<RgbaImage, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let r = unsafe { PRect { x: GetSystemMetrics(SM_XVIRTUALSCREEN), y: GetSystemMetrics(SM_YVIRTUALSCREEN), w: GetSystemMetrics(SM_CXVIRTUALSCREEN), h: GetSystemMetrics(SM_CYVIRTUALSCREEN) } };
    copy_screen(r)
}

/// How many screens are connected.
#[cfg(windows)]
pub fn screen_count() -> i32 {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CMONITORS) }
}

#[cfg(not(windows))]
pub fn grab_all() -> Result<RgbaImage, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_none() {
        return grab_wayland("CaptureWorkspace").map(|s| s.img);
    }
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
    let (conn, n) = x11rb::connect(None).map_err(|e| format!("No X11 display: {e}"))?;
    let root = conn.setup().roots[n].root;
    let geo = conn.get_geometry(root).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
    let img = conn.get_image(ImageFormat::Z_PIXMAP, root, 0, 0, geo.width, geo.height, !0).map_err(|e| e.to_string())?.reply().map_err(|e| format!("Screen copy failed: {e}"))?;
    let mut out = Vec::with_capacity(geo.width as usize * geo.height as usize * 4);
    for c in img.data.chunks_exact(4) {
        out.extend_from_slice(&[c[2], c[1], c[0], 255]);
    }
    RgbaImage::from_raw(geo.width as u32, geo.height as u32, out).ok_or_else(|| "Bad screenshot size".to_string())
}

#[cfg(not(windows))]
pub fn screen_count() -> i32 {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    if std::env::var_os("DISPLAY").is_none() {
        return 1;
    }
    let Ok((conn, n)) = x11rb::connect(None) else { return 1 };
    let root = conn.setup().roots[n].root;
    conn.randr_get_monitors(root, true).ok().and_then(|c| c.reply().ok()).map(|r| r.monitors.len() as i32).unwrap_or(1).max(1)
}

#[cfg(not(windows))]
pub fn grab() -> Result<Shot, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_none() {
        return grab_wayland("CaptureActiveScreen");
    }
    grab_x11()
}

#[cfg(not(windows))]
fn grab_x11() -> Result<Shot, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
    let (conn, n) = x11rb::connect(None).map_err(|e| format!("No X11 display: {e}"))?;
    let root = conn.setup().roots[n].root;
    let ptr = conn.query_pointer(root).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
    let (px, py) = (ptr.root_x as i32, ptr.root_y as i32);
    let geo = conn.get_geometry(root).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
    let mut monitor = PRect { x: 0, y: 0, w: geo.width as i32, h: geo.height as i32 };
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            for m in r.monitors {
                let mr = PRect { x: m.x as i32, y: m.y as i32, w: m.width as i32, h: m.height as i32 };
                if px >= mr.x && px < mr.x + mr.w && py >= mr.y && py < mr.y + mr.h {
                    monitor = mr;
                }
            }
        }
    }
    let img = conn
        .get_image(ImageFormat::Z_PIXMAP, root, monitor.x as i16, monitor.y as i16, monitor.w as u16, monitor.h as u16, !0)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| format!("Screen copy failed: {e}"))?;
    let mut out = Vec::with_capacity((monitor.w * monitor.h * 4) as usize);
    for c in img.data.chunks_exact(4) {
        out.extend_from_slice(&[c[2], c[1], c[0], 255]);
    }
    let img = RgbaImage::from_raw(monitor.w as u32, monitor.h as u32, out).ok_or("Bad screenshot size")?;
    Ok(Shot { img, monitor, windows: x11_windows(&conn, root, monitor) })
}

/// Top-level windows with their frames (from the window manager's client list), top-most first.
#[cfg(not(windows))]
fn x11_windows(conn: &impl x11rb::connection::Connection, root: u32, mon: PRect) -> Vec<(PRect, String)> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    let atom = |n: &str| conn.intern_atom(false, n.as_bytes()).ok().and_then(|c| c.reply().ok()).map(|r| r.atom).unwrap_or(0);
    let list = atom("_NET_CLIENT_LIST_STACKING");
    let name = atom("_NET_WM_NAME");
    let utf8 = atom("UTF8_STRING");
    let ids: Vec<u32> = conn
        .get_property(false, root, list, AtomEnum::WINDOW, 0, 4096)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().map(|v| v.collect()))
        .unwrap_or_default();
    let mut out = Vec::new();
    for w in ids.into_iter().rev() {
        let Some(g) = conn.get_geometry(w).ok().and_then(|c| c.reply().ok()) else { continue };
        let Some(t) = conn.translate_coordinates(w, root, 0, 0).ok().and_then(|c| c.reply().ok()) else { continue };
        let r = PRect { x: t.dst_x as i32, y: t.dst_y as i32, w: g.width as i32, h: g.height as i32 };
        let title = conn
            .get_property(false, w, name, utf8, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).to_string())
            .unwrap_or_default();
        if let Some(v) = r.intersect(&mon) {
            out.push((PRect { x: v.x - mon.x, y: v.y - mon.y, w: v.w, h: v.h }, title));
        }
    }
    out
}

/// Wayland doesn't let apps read the screen; the desktop's own tool takes the full picture.
#[cfg(not(windows))]
fn grab_wayland(kwin_method: &str) -> Result<Shot, String> {
    // KDE hands the picture over directly, which is much faster than starting another screenshot program
    match grab_kwin(kwin_method) {
        Ok(img) => {
            let monitor = PRect { x: 0, y: 0, w: img.width() as i32, h: img.height() as i32 };
            return Ok(Shot { img, monitor, windows: Vec::new() });
        }
        Err(e) => crate::diag::log(format!("capture: KDE direct capture not usable: {e}")),
    }
    let tmp = std::env::temp_dir().join(format!("floppa-shot-{}.png", std::process::id()));
    let t = tmp.to_string_lossy().to_string();
    let tries: [(&str, Vec<&str>); 4] = [
        ("grim", vec![t.as_str()]),
        ("gnome-screenshot", vec!["-f", t.as_str()]),
        ("spectacle", vec!["-b", "-n", "-f", "-o", t.as_str()]),
        ("xfce4-screenshooter", vec!["-f", "-s", t.as_str()]),
    ];
    for (cmd, args) in tries {
        if std::process::Command::new(cmd).args(&args).status().map(|s| s.success()).unwrap_or(false) && tmp.is_file() {
            let img = image::open(&tmp).map_err(|e| e.to_string())?.to_rgba8();
            let _ = std::fs::remove_file(&tmp);
            let monitor = PRect { x: 0, y: 0, w: img.width() as i32, h: img.height() as i32 };
            return Ok(Shot { img, monitor, windows: Vec::new() });
        }
    }
    Err("On Wayland, Floppa Shot needs grim, gnome-screenshot or spectacle to read the screen.".into())
}

/// KDE Plasma's own screen capture (org.kde.KWin.ScreenShot2): raw pixels through a pipe. KWin only answers
/// programs whose menu entry asks for it (X-KDE-DBUS-Restricted-Interfaces), as FloppaOS's package does.
#[cfg(not(windows))]
fn grab_kwin(method: &str) -> Result<RgbaImage, String> {
    use std::collections::HashMap;
    use std::io::Read as _;
    use zbus::zvariant::{Fd, OwnedValue, Value};

    let err = |e: zbus::Error| e.to_string();
    let conn = zbus::blocking::Connection::session().map_err(err)?;
    let (mut read, write) = std::io::pipe().map_err(|e| e.to_string())?;
    // the other end is read on its own thread, so a picture larger than the pipe never stalls
    let reader = std::thread::spawn(move || {
        let mut raw = Vec::new();
        read.read_to_end(&mut raw).map(|_| raw)
    });
    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("native-resolution", Value::from(true));
    if method == "CaptureActiveScreen" {
        options.insert("include-cursor", Value::from(false));
    }
    let owned = std::os::fd::OwnedFd::from(write);
    let reply = conn.call_method(
        Some("org.kde.KWin"),
        "/org/kde/KWin/ScreenShot2",
        Some("org.kde.KWin.ScreenShot2"),
        method,
        &(options, Fd::from(&owned)),
    );
    drop(owned); // our copy of the writing end, or the reader would never see the end
    let reply = reply.map_err(err)?;
    let info: HashMap<String, OwnedValue> = reply.body().deserialize().map_err(err)?;
    drop(reply);
    let num = |k: &str| info.get(k).and_then(|v| u32::try_from(v).ok()).ok_or_else(|| format!("no {k} in the answer"));
    let (w, h, stride, format) = (num("width")?, num("height")?, num("stride")?, num("format")?);
    let raw = reader.join().map_err(|_| "reading the picture failed")?.map_err(|e| e.to_string())?;
    from_qimage(&raw, w, h, stride, format)
}

/// Pixels in one of Qt's 32-bit image formats as opaque RGBA.
#[cfg(not(windows))]
fn from_qimage(raw: &[u8], w: u32, h: u32, stride: u32, format: u32) -> Result<RgbaImage, String> {
    let bgr = match format {
        4..=6 => true,    // RGB32, ARGB32, ARGB32 premultiplied
        16..=18 => false, // RGBX8888, RGBA8888, RGBA8888 premultiplied
        _ => return Err(format!("picture format {format} not known")),
    };
    let (row, stride) = (w as usize * 4, stride as usize);
    if w == 0 || h == 0 || stride < row || raw.len() < stride * (h as usize - 1) + row {
        return Err("the picture is incomplete".into());
    }
    let mut out = Vec::with_capacity(row * h as usize);
    for line in raw.chunks(stride).take(h as usize) {
        for c in line[..row].chunks_exact(4) {
            out.extend_from_slice(&if bgr { [c[2], c[1], c[0], 255] } else { [c[0], c[1], c[2], 255] });
        }
    }
    RgbaImage::from_raw(w, h, out).ok_or_else(|| "Bad screenshot size".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(windows))]
    #[test]
    fn qimage_rows_and_channel_order() {
        // one pixel per row, 8 bytes per row (4 of padding); ARGB32 in memory is blue, green, red, alpha
        let raw = [1, 2, 3, 0, 9, 9, 9, 9, 4, 5, 6, 0, 9, 9, 9, 9];
        let img = from_qimage(&raw, 1, 2, 8, 5).unwrap();
        assert_eq!(img.into_raw(), [3, 2, 1, 255, 6, 5, 4, 255]);
        assert!(from_qimage(&raw, 1, 3, 8, 5).is_err());
        assert!(from_qimage(&raw, 1, 2, 8, 30).is_err());
    }

    #[test]
    fn intersect_and_crop() {
        let a = PRect { x: 0, y: 0, w: 100, h: 50 };
        assert_eq!(a.intersect(&PRect { x: 90, y: 40, w: 30, h: 30 }), Some(PRect { x: 90, y: 40, w: 10, h: 10 }));
        assert_eq!(a.intersect(&PRect { x: 200, y: 0, w: 5, h: 5 }), None);
        let img = RgbaImage::new(100, 50);
        assert_eq!(crop(&img, PRect { x: 80, y: 40, w: 50, h: 50 }).unwrap().dimensions(), (20, 10));
    }
}
