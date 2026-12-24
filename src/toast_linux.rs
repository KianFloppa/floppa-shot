//! The "Copied and saved" popup on Wayland. An ordinary window can't choose its place there (the desktop put it in the
//! middle of the screen), a layer surface can: bottom right above the taskbar, as on Windows. Same look as in app.rs,
//! drawn here; its own connection and thread, like the tray menu (traymenu_linux.rs).
use ab_glyph::{Font, FontVec, ScaleFont};
use image::RgbaImage;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1 as shape_dev, wp_cursor_shape_manager_v1 as shape_mgr};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1 as frac_mgr, wp_fractional_scale_v1 as frac};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as layer};

const W: f32 = 360.0;
const H: f32 = 92.0;
const TEXT_X: f32 = 134.0;

pub struct Card {
    pub thumb: RgbaImage,
    pub title: String,
    pub sub: String,
    pub folder: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Card = 1,
    Close = 2,
    Folder = 3,
}

/// The popup on the screen; it goes away when this is dropped.
pub struct Handle {
    stop: Arc<AtomicBool>,
    end: Arc<Mutex<Option<Hit>>>,
}

impl Handle {
    /// what was clicked; Close also when its time is over
    pub fn result(&self) -> Option<Hit> {
        *self.end.lock().unwrap()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

static OPEN: AtomicU32 = AtomicU32::new(0);
static HIDE: AtomicU32 = AtomicU32::new(0);

/// Before a screenshot: an open popup must not end up in the picture.
pub fn hide_all() {
    if OPEN.load(Ordering::Relaxed) == 0 {
        return;
    }
    HIDE.fetch_add(1, Ordering::Relaxed);
    let t = Instant::now();
    while OPEN.load(Ordering::Relaxed) > 0 && t.elapsed() < Duration::from_millis(250) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(40)); // the desktop draws once without it
}

/// Can this desktop place it? (KDE Plasma, sway and others. GNOME can't and keeps the ordinary window.)
pub fn supported() -> bool {
    static YES: OnceLock<bool> = OnceLock::new();
    *YES.get_or_init(|| {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return false;
        }
        let Ok(conn) = Connection::connect_to_env() else { return false };
        let Ok((globals, _q)) = registry_queue_init::<State>(&conn) else { return false };
        let has = |n: &str| globals.contents().with_list(|l| l.iter().any(|g| g.interface == n));
        has("zwlr_layer_shell_v1") && has("wp_viewporter")
    })
}

/// Shows the popup for so many seconds (longer while the mouse is on it). `wake` is called when it is over.
pub fn show(card: Card, seconds: u64, wake: impl FnOnce() + Send + 'static) -> Handle {
    let h = Handle { stop: Arc::new(AtomicBool::new(false)), end: Arc::new(Mutex::new(None)) };
    let (stop, end) = (h.stop.clone(), h.end.clone());
    OPEN.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        let r = run(&card, Duration::from_secs(seconds), &stop);
        if let Err(e) = &r {
            crate::diag::log(format!("popup: {e}"));
        }
        OPEN.fetch_sub(1, Ordering::Relaxed);
        *end.lock().unwrap() = Some(r.unwrap_or(Hit::Close));
        wake();
    });
    h
}

fn font() -> &'static FontVec {
    static F: OnceLock<FontVec> = OnceLock::new();
    F.get_or_init(|| {
        ["noto/NotoSans-Regular.ttf", "truetype/noto/NotoSans-Regular.ttf", "google-noto/NotoSans-Regular.ttf"]
            .iter()
            .find_map(|p| FontVec::try_from_vec(std::fs::read(format!("/usr/share/fonts/{p}")).ok()?).ok())
            .unwrap_or_else(|| FontVec::try_from_vec(include_bytes!("../assets/Nunito-Bold.ttf").to_vec()).expect("own font"))
    })
}

/// Font height for ab_glyph so that letters are as big as egui's at the same size.
fn text(p: &mut Pixmap, x: f32, mid: f32, size: f32, scale: f32, rgb: [u8; 3], s: &str) -> f32 {
    let f = font();
    let px = size * scale * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0);
    let sf = f.as_scaled(px);
    let base = (mid * scale + (sf.ascent() + sf.descent()) * 0.5).round();
    let (w, h) = (p.width() as i32, p.height() as i32);
    let mut cx = x * scale;
    let data = p.pixels_mut();
    for c in s.chars() {
        let id = f.glyph_id(c);
        let g = id.with_scale_and_position(px, ab_glyph::point(cx, base));
        cx += sf.h_advance(id);
        let Some(o) = f.outline_glyph(g) else { continue };
        let b = o.px_bounds();
        o.draw(|gx, gy, cover| {
            let (xx, yy) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
            if xx >= 0 && yy >= 0 && xx < w && yy < h {
                let q = &mut data[(yy * w + xx) as usize];
                let k = cover.clamp(0.0, 1.0);
                let mix = |old: u8, new: u8| (old as f32 + (new as f32 - old as f32) * k) as u8;
                *q = tiny_skia::ColorU8::from_rgba(mix(q.red(), rgb[0]), mix(q.green(), rgb[1]), mix(q.blue(), rgb[2]), 255).premultiply();
            }
        });
    }
    cx / scale
}

fn folder_width() -> f32 {
    let mut p = Pixmap::new(1, 1).unwrap();
    text(&mut p, 0.0, 0.0, 12.5, 1.0, [0; 3], "Show in folder")
}

pub fn hit(card: &Card, x: f32, y: f32) -> Hit {
    if (x - (W - 16.0)).abs() <= 12.0 && (y - 16.0).abs() <= 12.0 {
        Hit::Close
    } else if card.folder && x >= TEXT_X - 4.0 && x <= TEXT_X + folder_width() + 4.0 && y >= 58.0 && y <= 82.0 {
        Hit::Folder
    } else {
        Hit::Card
    }
}

pub fn draw(card: &Card, over: Option<Hit>, scale: f32) -> Pixmap {
    let (w, h) = (((W * scale).round() as u32).max(1), ((H * scale).round() as u32).max(1));
    let mut p = Pixmap::new(w, h).expect("size");
    let t = Transform::from_scale(scale, scale);
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    let round = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let k = r * 0.5523;
        let mut b = PathBuilder::new();
        b.move_to(x + r, y);
        b.line_to(x + w - r, y);
        b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        b.line_to(x + w, y + h - r);
        b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        b.line_to(x + r, y + h);
        b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        b.line_to(x, y + r);
        b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        b.close();
        b.finish().expect("path")
    };
    paint.set_color(Color::from_rgba8(70, 70, 70, 255));
    p.fill_path(&round(0.0, 0.0, W, H, 10.0), &paint, FillRule::Winding, t, None);
    paint.set_color(Color::from_rgba8(0x24, 0x26, 0x2B, 255));
    p.fill_path(&round(1.0, 1.0, W - 2.0, H - 2.0, 9.0), &paint, FillRule::Winding, t, None);
    // the picture, whole and in its own shape, in the middle of its place
    let (iw, ih) = (card.thumb.width().max(1) as f32, card.thumb.height().max(1) as f32);
    let k = (110.0 / iw).min((H - 20.0) / ih);
    let (x, y) = (10.0 + (110.0 - iw * k) / 2.0, 10.0 + (H - 20.0 - ih * k) / 2.0);
    if let Some(mut pic) = Pixmap::new(card.thumb.width(), card.thumb.height()) {
        for (q, c) in pic.pixels_mut().iter_mut().zip(card.thumb.pixels()) {
            *q = tiny_skia::ColorU8::from_rgba(c[0], c[1], c[2], c[3]).premultiply();
        }
        let pp = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        p.draw_pixmap(0, 0, pic.as_ref(), &pp, Transform::from_row(k * scale, 0.0, 0.0, k * scale, x * scale, y * scale), None);
    }
    text(&mut p, TEXT_X, 22.0, 15.0, scale, [255; 3], &card.title);
    text(&mut p, TEXT_X, 46.0, 12.5, scale, [170; 3], &card.sub);
    let accent = [0xE0, 0x6C, 0x4C];
    if card.folder {
        let end = text(&mut p, TEXT_X, 70.0, 12.5, scale, accent, "Show in folder");
        if over == Some(Hit::Folder) {
            paint.set_color(Color::from_rgba8(accent[0], accent[1], accent[2], 255));
            if let Some(r) = Rect::from_xywh(TEXT_X, 78.0, end - TEXT_X, 1.0) {
                p.fill_rect(r, &paint, t, None);
            }
        }
    }
    let g = if over == Some(Hit::Close) { 255 } else { 150 };
    paint.set_color(Color::from_rgba8(g, g, g, 255));
    let mut b = PathBuilder::new();
    let (cx, cy) = (W - 16.0, 16.0);
    b.move_to(cx - 5.0, cy - 5.0);
    b.line_to(cx + 5.0, cy + 5.0);
    b.move_to(cx + 5.0, cy - 5.0);
    b.line_to(cx - 5.0, cy + 5.0);
    p.stroke_path(&b.finish().expect("path"), &paint, &Stroke { width: 1.5, ..Default::default() }, t, None);
    p
}

struct State {
    ready: bool,
    redraw: bool,
    closed: bool,
    scale: f32,
    at: Option<(f32, f32)>,
    down: Option<Hit>,
    clicked: Option<(f32, f32)>,
    pointer: Option<wl_pointer::WlPointer>,
    shapes: Option<shape_mgr::WpCursorShapeManagerV1>,
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn buffer(shm: &wl_shm::WlShm, qh: &QueueHandle<State>, p: &Pixmap) -> Res<wl_buffer::WlBuffer> {
    let fd = rustix::fs::memfd_create("floppa-shot-popup", rustix::fs::MemfdFlags::CLOEXEC)?;
    let mut file = std::fs::File::from(fd);
    let bytes: Vec<u8> = p.data().chunks_exact(4).flat_map(|c| [c[2], c[1], c[0], c[3]]).collect();
    std::io::Write::write_all(&mut file, &bytes)?;
    let pool = shm.create_pool(file.as_fd(), bytes.len() as i32, qh, ());
    let (w, h) = (p.width() as i32, p.height() as i32);
    let b = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    Ok(b)
}

fn run(card: &Card, life: Duration, stop: &AtomicBool) -> Res<Hit> {
    let hide = HIDE.load(Ordering::Relaxed);
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let comp: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let shell: shell::ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
    let views: wp_viewporter::WpViewporter = globals.bind(&qh, 1..=1, ())?;
    let _seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=7, ()).ok();
    let fracs: Option<frac_mgr::WpFractionalScaleManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    let mut st = State { ready: false, redraw: false, closed: false, scale: 1.0, at: None, down: None, clicked: None, pointer: None, shapes: globals.bind(&qh, 1..=1, ()).ok() };
    let surface = comp.create_surface(&qh, ());
    // no screen named: the desktop takes the one that is in use
    let l = shell.get_layer_surface(&surface, None, shell::Layer::Overlay, "floppa-shot-popup".into(), &qh, ());
    l.set_anchor(layer::Anchor::Bottom | layer::Anchor::Right);
    l.set_margin(0, 16, 16, 0);
    l.set_exclusive_zone(0); // stays clear of the taskbar
    l.set_size(W as u32, H as u32);
    let view = views.get_viewport(&surface, &qh, ());
    let _frac = fracs.as_ref().map(|f| f.get_fractional_scale(&surface, &qh, ()));
    surface.commit();
    let mut since = Instant::now();
    let (mut over, mut pic) = (None, None::<wl_buffer::WlBuffer>);
    let end = loop {
        if stop.load(Ordering::Relaxed) || st.closed || HIDE.load(Ordering::Relaxed) != hide {
            break Hit::Close;
        }
        if let Some((x, y)) = st.clicked.take() {
            break hit(card, x, y);
        }
        let now = st.at.map(|(x, y)| hit(card, x, y));
        if now.is_some() {
            since = Instant::now();
        }
        if since.elapsed() > life {
            break Hit::Close;
        }
        if st.ready && (st.redraw || now != over) {
            st.redraw = false;
            over = now;
            let p = draw(card, over, st.scale);
            let b = buffer(&shm, &qh, &p)?;
            surface.attach(Some(&b), 0, 0);
            view.set_destination(W as i32, H as i32);
            surface.damage_buffer(0, 0, p.width() as i32, p.height() as i32);
            surface.commit();
            if let Some(old) = pic.replace(b) {
                old.destroy();
            }
        }
        conn.flush()?;
        if queue.dispatch_pending(&mut st)? > 0 {
            continue;
        }
        if let Some(guard) = conn.prepare_read() {
            let fd = guard.connection_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            if matches!(poll(&mut fds, Some(&Timespec { tv_sec: 0, tv_nsec: 40_000_000 })), Ok(n) if n > 0) {
                guard.read()?;
            }
        }
        queue.dispatch_pending(&mut st)?;
    };
    l.destroy();
    surface.destroy();
    conn.flush()?;
    let _ = queue.roundtrip(&mut st);
    Ok(end)
}

impl Dispatch<layer::ZwlrLayerSurfaceV1, ()> for State {
    fn event(st: &mut Self, l: &layer::ZwlrLayerSurfaceV1, e: layer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            layer::Event::Configure { serial, .. } => {
                l.ack_configure(serial);
                st.ready = true;
                st.redraw = true;
            }
            layer::Event::Closed => st.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(st: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e else { return };
        if c.contains(wl_seat::Capability::Pointer) && st.pointer.is_none() {
            st.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(st: &mut Self, p: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        const LEFT: u32 = 0x110;
        match e {
            wl_pointer::Event::Enter { serial, surface_x, surface_y, .. } => {
                if let Some(m) = &st.shapes {
                    let d = m.get_pointer(p, qh, ());
                    d.set_shape(serial, shape_dev::Shape::Pointer);
                    d.destroy();
                }
                st.at = Some((surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Leave { .. } => {
                st.at = None;
                st.down = None;
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => st.at = Some((surface_x as f32, surface_y as f32)),
            wl_pointer::Event::Button { button: LEFT, state: WEnum::Value(s), .. } => {
                // pressed and released on the popup: the end of a drag that comes in from outside is no click
                if s == wl_pointer::ButtonState::Pressed {
                    st.down = Some(Hit::Card);
                } else if st.down.take().is_some() {
                    st.clicked = st.at;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<frac::WpFractionalScaleV1, ()> for State {
    fn event(st: &mut Self, _: &frac::WpFractionalScaleV1, e: frac::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let frac::Event::PreferredScale { scale } = e {
            st.scale = (scale as f32 / 120.0).clamp(0.5, 8.0);
            st.redraw = true;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore shell::ZwlrLayerShellV1);
delegate_noop!(State: ignore wp_viewporter::WpViewporter);
delegate_noop!(State: ignore wp_viewport::WpViewport);
delegate_noop!(State: ignore frac_mgr::WpFractionalScaleManagerV1);
delegate_noop!(State: ignore shape_mgr::WpCursorShapeManagerV1);
delegate_noop!(State: ignore shape_dev::WpCursorShapeDeviceV1);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicks_find_their_place() {
        let mut c = Card { thumb: RgbaImage::new(4, 4), title: "Copied".into(), sub: "x".into(), folder: true };
        assert_eq!(hit(&c, 344.0, 16.0), Hit::Close);
        assert_eq!(hit(&c, 150.0, 70.0), Hit::Folder);
        assert_eq!(hit(&c, 60.0, 40.0), Hit::Card);
        c.folder = false;
        assert_eq!(hit(&c, 150.0, 70.0), Hit::Card);
        for s in [1.0, 1.25, 2.0] {
            assert_eq!(draw(&c, None, s).width(), (360.0 * s) as u32);
        }
    }
}
