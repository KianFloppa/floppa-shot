//! Screen recording to MP4 (H.264 video, AAC sound).
//! Windows: the screen comes from DXGI Desktop Duplication (read straight from the graphics card), the mouse
//! pointer is drawn in, the PC's sound comes from WASAPI loopback, and Windows' own Media Foundation encoders
//! write the file (on the graphics card where possible). Linux: ffmpeg (x11grab + PulseAudio), if installed.

use crate::capture::PRect;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

pub struct Recorder {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<PathBuf, String>>>,
    pub started: Instant,
    pub path: PathBuf,
}

impl Recorder {
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map(|t| t.is_finished()).unwrap_or(true)
    }
    /// Stops and waits until the file is complete.
    pub fn stop(mut self) -> Result<PathBuf, String> {
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(t) => t.join().unwrap_or_else(|_| Err("The recording stopped unexpectedly.".into())),
            None => Err("Not recording.".into()),
        }
    }
}

/// Where recordings go: Videos\Screen Recordings, the Snipping Tool's folder.
pub fn default_dir() -> PathBuf {
    #[cfg(not(windows))]
    {
        if let Ok(o) = std::process::Command::new("xdg-user-dir").arg("VIDEOS").output() {
            let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !p.is_empty() {
                return PathBuf::from(p).join("Screen Recordings");
            }
        }
    }
    crate::settings::home().join("Videos").join("Screen Recordings")
}

pub fn new_path(dir: &std::path::Path) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let name = chrono::Local::now().format("Screen Recording %Y-%m-%d %H%M%S").to_string();
    let mut p = dir.join(format!("{name}.mp4"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{name} ({n}).mp4"));
        n += 1;
    }
    p
}

/// Starts recording `area` (desktop pixels) into `path`.
pub fn start(area: PRect, path: PathBuf, fps: u32, sound: bool) -> Recorder {
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let p2 = path.clone();
    let thread = std::thread::Builder::new()
        .name("record".into())
        .spawn(move || imp::run(area, p2, fps.clamp(10, 60), sound, s2))
        .ok();
    Recorder { stop, thread, started: Instant::now(), path }
}

/// Streaming linear resampler for 16-bit stereo (sound cards at 96/192 kHz -> 48 kHz for AAC).
#[cfg_attr(not(windows), allow(dead_code))]
struct Resampler {
    step: f64,
    /// position of the next output sample; 0 = the last sample of the previous chunk, 1 = the first of this one
    pos: f64,
    prev: [i16; 2],
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        Resampler { step: from as f64 / to as f64, pos: 1.0, prev: [0, 0] }
    }
    fn run(&mut self, input: &[i16]) -> Vec<i16> {
        if self.step == 1.0 {
            return input.to_vec();
        }
        let n = input.len() / 2;
        let mut out = Vec::with_capacity((n as f64 / self.step) as usize * 2 + 4);
        while self.pos <= n as f64 && n > 0 {
            let k = self.pos.floor() as usize; // between sample k-1 and k (k-1 = -1 is the previous chunk's last)
            let f = self.pos - k as f64;
            for c in 0..2 {
                let a = if k == 0 { self.prev[c] } else { input[(k - 1) * 2 + c] } as f64;
                let b = if k >= n { a } else { input[k * 2 + c] as f64 };
                out.push((a + (b - a) * f).round() as i16);
            }
            self.pos += self.step;
        }
        if n > 0 {
            self.prev = [input[(n - 1) * 2], input[(n - 1) * 2 + 1]];
            self.pos -= n as f64;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Resampler;
    #[test]
    fn resample_96k_to_48k_keeps_length_and_shape() {
        let mut r = Resampler::new(96_000, 48_000);
        let mut total = 0;
        let mut out = Vec::new();
        for chunk in 0..50 {
            // a slow ramp, cut into chunks of 960 frames
            let input: Vec<i16> = (0..960).flat_map(|i| { let v = ((chunk * 960 + i) % 30000) as i16; [v, -v] }).collect();
            let o = r.run(&input);
            total += o.len() / 2;
            out.extend(o);
        }
        assert!((total as i64 - 24_000).abs() <= 2, "{total}");
        // still a smooth ramp: neighbours differ by about 2 (every other input sample)
        for w in out.chunks(2).collect::<Vec<_>>().windows(2).take(10_000) {
            let d = (w[1][0] as i32 - w[0][0] as i32).abs();
            assert!(d <= 3 || d > 20000, "jump {d}");
            assert_eq!(w[0][1], -w[0][0]);
        }
    }
    #[test]
    fn same_rate_is_untouched() {
        let mut r = Resampler::new(48_000, 48_000);
        assert_eq!(r.run(&[1, 2, 3, 4]), vec![1, 2, 3, 4]);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::Mutex;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// The sink writer is used from the video and the sound thread, one at a time.
    struct Writer(IMFSinkWriter);
    unsafe impl Send for Writer {}
    unsafe impl Sync for Writer {}

    fn e(x: windows::core::Error) -> String {
        format!("{} ({:#x})", x.message(), x.code().0)
    }

    /// The output (monitor) that contains the area, its adapter, and the output's desktop rectangle.
    unsafe fn find_output(area: PRect) -> Result<(IDXGIAdapter1, IDXGIOutput1, RECT), String> {
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1().map_err(e)?;
            let (cx, cy) = (area.x + area.w / 2, area.y + area.h / 2);
            let mut first = None;
            let mut ai = 0;
            while let Ok(a) = f.EnumAdapters1(ai) {
                let mut oi = 0;
                while let Ok(o) = a.EnumOutputs(oi) {
                    let d = o.GetDesc().map_err(e)?;
                    let r = d.DesktopCoordinates;
                    let o1: IDXGIOutput1 = o.cast().map_err(e)?;
                    if first.is_none() {
                        first = Some((a.clone(), o1.clone(), r));
                    }
                    if cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom {
                        return Ok((a, o1, r));
                    }
                    oi += 1;
                }
                ai += 1;
            }
            first.ok_or_else(|| "No screen found to record.".to_string())
        }
    }

    fn set_u32(t: &IMFMediaType, k: &windows::core::GUID, v: u32) -> Result<(), String> {
        unsafe { t.SetUINT32(k, v).map_err(e) }
    }
    fn set_u64(t: &IMFMediaType, k: &windows::core::GUID, hi: u32, lo: u32) -> Result<(), String> {
        unsafe { t.SetUINT64(k, ((hi as u64) << 32) | lo as u64).map_err(e) }
    }

    pub fn run(area: PRect, path: PathBuf, fps: u32, sound: bool, stop: Arc<AtomicBool>) -> Result<PathBuf, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(e)?;
            let r = record(area, &path, fps, sound, &stop);
            let _ = MFShutdown();
            match r {
                Ok(()) => Ok(path),
                Err(x) => {
                    let _ = std::fs::remove_file(&path);
                    Err(x)
                }
            }
        }
    }

    unsafe fn record(area: PRect, path: &std::path::Path, fps: u32, sound: bool, stop: &AtomicBool) -> Result<(), String> {
        unsafe {
            let (adapter, output, orect) = find_output(area)?;
            let mut device = None;
            let mut ctx = None;
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx))
                .map_err(|x| format!("The graphics card couldn't be used for recording: {}", e(x)))?;
            let device: ID3D11Device = device.unwrap();
            let ctx: ID3D11DeviceContext = ctx.unwrap();

            // the area inside this monitor, with even sizes (H.264 needs them)
            let mon = PRect { x: orect.left, y: orect.top, w: orect.right - orect.left, h: orect.bottom - orect.top };
            let a = area.intersect(&mon).ok_or("The area isn't on a screen.")?;
            let (w, h) = ((a.w & !1).max(2) as u32, (a.h & !1).max(2) as u32);
            let (ox, oy) = ((a.x - mon.x) as u32, (a.y - mon.y) as u32);

            // the fast way; some PCs (remote desktop, some drivers) refuse it: then GDI copies, slower but works
            let mut dup = output.DuplicateOutput(&device).ok();
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging = None;
            device.CreateTexture2D(&desc, None, Some(&mut staging)).map_err(e)?;
            let staging = staging.unwrap();

            // the file: H.264 video (+ AAC sound)
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2).map_err(e)?;
            let attrs = attrs.unwrap();
            attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(e)?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).map_err(e)?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs).map_err(|x| format!("Couldn't create the video file: {}", e(x)))?;

            let vout = MFCreateMediaType().map_err(e)?;
            vout.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e)?;
            vout.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(e)?;
            // about 0.15 bits per pixel per frame: sharp text without huge files
            let bitrate = ((w * h * fps) as f64 * 0.15).clamp(2_000_000.0, 40_000_000.0) as u32;
            set_u32(&vout, &MF_MT_AVG_BITRATE, bitrate)?;
            set_u32(&vout, &MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            set_u64(&vout, &MF_MT_FRAME_SIZE, w, h)?;
            set_u64(&vout, &MF_MT_FRAME_RATE, fps, 1)?;
            set_u64(&vout, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1)?;
            let vs = writer.AddStream(&vout).map_err(e)?;
            let vin = MFCreateMediaType().map_err(e)?;
            vin.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e)?;
            vin.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(e)?;
            set_u32(&vin, &MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            set_u64(&vin, &MF_MT_FRAME_SIZE, w, h)?;
            set_u64(&vin, &MF_MT_FRAME_RATE, fps, 1)?;
            set_u64(&vin, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1)?;
            set_u32(&vin, &MF_MT_DEFAULT_STRIDE, w * 4)?; // top-down rows
            writer.SetInputMediaType(vs, &vin, None).map_err(|x| format!("The video encoder didn't accept the picture: {}", e(x)))?;

            // sound: what the PC plays (loopback of the default output)
            let audio = if sound { open_loopback().ok() } else { None };
            let mut audio_stream = None;
            if let Some(au) = &audio {
                let aout = MFCreateMediaType().map_err(e)?;
                aout.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
                aout.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).map_err(e)?;
                set_u32(&aout, &MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                set_u32(&aout, &MF_MT_AUDIO_SAMPLES_PER_SECOND, au.out_rate())?;
                set_u32(&aout, &MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                set_u32(&aout, &MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
                if let Ok(s) = writer.AddStream(&aout) {
                    let ain = MFCreateMediaType().map_err(e)?;
                    ain.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
                    ain.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(e)?;
                    set_u32(&ain, &MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    set_u32(&ain, &MF_MT_AUDIO_SAMPLES_PER_SECOND, au.out_rate())?;
                    set_u32(&ain, &MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    set_u32(&ain, &MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                    set_u32(&ain, &MF_MT_AUDIO_AVG_BYTES_PER_SECOND, au.out_rate() * 4)?;
                    if writer.SetInputMediaType(s, &ain, None).is_ok() {
                        audio_stream = Some(s);
                    }
                }
            }
            writer.BeginWriting().map_err(|x| format!("Couldn't start writing the video: {}", e(x)))?;
            let writer = Arc::new(Mutex::new(Writer(writer)));
            let t0 = Instant::now();

            // sound thread
            let audio_stop = Arc::new(AtomicBool::new(false));
            let audio_thread = match (audio, audio_stream) {
                (Some(au), Some(s)) => {
                    let (wr, st) = (writer.clone(), audio_stop.clone());
                    std::thread::Builder::new().name("record-sound".into()).spawn(move || sound_loop(au, s, wr, st, t0)).ok()
                }
                _ => None,
            };

            // picture loop
            let frame_100ns = 10_000_000u64 / fps as u64;
            let mut frame: Vec<u8> = vec![0; (w * h * 4) as usize];
            let mut have_picture = false;
            let mut n: u64 = 0;
            let mut result = Ok(());
            while !stop.load(Ordering::Relaxed) {
                // wait for the time of the next frame
                let due = std::time::Duration::from_nanos(n * 1_000_000_000 / fps as u64);
                let el = t0.elapsed();
                if el < due {
                    std::thread::sleep((due - el).min(std::time::Duration::from_millis(5)));
                    continue;
                }
                let Some(d) = dup.as_ref() else {
                    if gdi_copy(&mut frame, a.x, a.y, w, h) {
                        have_picture = true;
                    }
                    if have_picture {
                        let mut out = frame.clone();
                        draw_pointer(&mut out, w, h, a.x, a.y);
                        if let Err(x) = write_video(&writer, vs, &out, n * frame_100ns, frame_100ns) {
                            result = Err(x);
                            break;
                        }
                    }
                    n += 1;
                    continue;
                };
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut res = None;
                match d.AcquireNextFrame(0, &mut info, &mut res) {
                    Ok(()) => {
                        if let Some(r) = res {
                            if let Ok(tex) = r.cast::<ID3D11Texture2D>() {
                                let b = D3D11_BOX { left: ox, top: oy, front: 0, right: ox + w, bottom: oy + h, back: 1 };
                                ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, &tex, 0, Some(&b));
                                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                                if ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_ok() {
                                    let src = std::slice::from_raw_parts(m.pData as *const u8, (m.RowPitch * h) as usize);
                                    for y in 0..h as usize {
                                        let s = y * m.RowPitch as usize;
                                        frame[y * w as usize * 4..(y + 1) * w as usize * 4].copy_from_slice(&src[s..s + w as usize * 4]);
                                    }
                                    ctx.Unmap(&staging, 0);
                                    have_picture = true;
                                }
                            }
                        }
                        let _ = d.ReleaseFrame();
                    }
                    Err(x) if x.code() == DXGI_ERROR_WAIT_TIMEOUT => {} // screen unchanged: repeat the last picture
                    Err(x) if x.code() == DXGI_ERROR_ACCESS_LOST => {
                        // resolution change, UAC screen, game switching modes: connect again
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        if let Ok(d2) = output.DuplicateOutput(&device) {
                            dup = Some(d2);
                        }
                        continue;
                    }
                    Err(x) => {
                        result = Err(format!("Reading the screen failed: {}", e(x)));
                        break;
                    }
                }
                if !have_picture {
                    n += 1;
                    continue;
                }
                let mut out = frame.clone();
                draw_pointer(&mut out, w, h, a.x, a.y);
                if let Err(x) = write_video(&writer, vs, &out, n * frame_100ns, frame_100ns) {
                    result = Err(x);
                    break;
                }
                n += 1;
                // a slow PC that can't keep up: jump to the frame that is due now, so the video doesn't run
                // behind the sound and end up shorter than the time recorded
                let due_now = t0.elapsed().as_nanos() as u64 * fps as u64 / 1_000_000_000;
                if due_now > n + 1 {
                    n = due_now;
                }
            }
            audio_stop.store(true, Ordering::Relaxed);
            if let Some(t) = audio_thread {
                let _ = t.join();
            }
            let fin = writer.lock().unwrap().0.Finalize();
            result?;
            if n == 0 {
                return Err("Nothing was recorded.".into());
            }
            fin.map_err(|x| format!("Couldn't finish the video file: {}", e(x)))
        }
    }

    /// GDI screen copy into a top-down BGRA frame.
    unsafe fn gdi_copy(frame: &mut [u8], x: i32, y: i32, w: u32, h: u32) -> bool {
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w as i32;
            bi.bmiHeader.biHeight = -(h as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let ok = match CreateDIBSection(Some(mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(dib) => {
                    let old = SelectObject(mem, dib.into());
                    let ok = BitBlt(mem, 0, 0, w as i32, h as i32, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok();
                    if ok {
                        std::ptr::copy_nonoverlapping(bits as *const u8, frame.as_mut_ptr(), (w * h * 4) as usize);
                    }
                    SelectObject(mem, old);
                    let _ = DeleteObject(dib.into());
                    ok
                }
                Err(_) => false,
            };
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            ok
        }
    }

    unsafe fn write_video(writer: &Arc<Mutex<Writer>>, stream: u32, bytes: &[u8], time: u64, dur: u64) -> Result<(), String> {
        unsafe {
            let buf = MFCreateMemoryBuffer(bytes.len() as u32).map_err(e)?;
            let mut p = std::ptr::null_mut();
            buf.Lock(&mut p, None, None).map_err(e)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            buf.Unlock().map_err(e)?;
            buf.SetCurrentLength(bytes.len() as u32).map_err(e)?;
            let s = MFCreateSample().map_err(e)?;
            s.AddBuffer(&buf).map_err(e)?;
            s.SetSampleTime(time as i64).map_err(e)?;
            s.SetSampleDuration(dur as i64).map_err(e)?;
            writer.lock().unwrap().0.WriteSample(stream, &s).map_err(|x| format!("Writing the video failed: {}", e(x)))
        }
    }

    /// Draws the mouse pointer into the picture (the screen copy doesn't contain it).
    unsafe fn draw_pointer(img: &mut [u8], w: u32, h: u32, ax: i32, ay: i32) {
        unsafe {
            let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
            if GetCursorInfo(&mut ci).is_err() || ci.flags.0 & CURSOR_SHOWING.0 == 0 {
                return;
            }
            let mut ii = ICONINFO::default();
            if GetIconInfo(ci.hCursor.into(), &mut ii).is_err() {
                return;
            }
            let (hx, hy) = (ii.xHotspot as i32, ii.yHotspot as i32);
            if !ii.hbmMask.is_invalid() {
                let _ = DeleteObject(ii.hbmMask.into());
            }
            if !ii.hbmColor.is_invalid() {
                let _ = DeleteObject(ii.hbmColor.into());
            }
            let (px, py) = (ci.ptScreenPos.x - ax - hx, ci.ptScreenPos.y - ay - hy);
            if px > w as i32 || py > h as i32 || px < -64 || py < -64 {
                return;
            }
            // draw into a small 64x64 piece of the frame with GDI, then copy it back
            let dc = CreateCompatibleDC(None);
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = 64;
            bi.bmiHeader.biHeight = -64;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let Ok(dib) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return;
            };
            let old = SelectObject(dc, dib.into());
            let piece = std::slice::from_raw_parts_mut(bits as *mut u8, 64 * 64 * 4);
            let copy = |piece: &mut [u8], img: &mut [u8], into_piece: bool| {
                for y in 0..64i32 {
                    let iy = py + y;
                    if iy < 0 || iy >= h as i32 {
                        continue;
                    }
                    for x in 0..64i32 {
                        let ix = px + x;
                        if ix < 0 || ix >= w as i32 {
                            continue;
                        }
                        let pi = ((y * 64 + x) * 4) as usize;
                        let ii = ((iy as u32 * w + ix as u32) * 4) as usize;
                        if into_piece {
                            piece[pi..pi + 4].copy_from_slice(&img[ii..ii + 4]);
                        } else {
                            img[ii..ii + 4].copy_from_slice(&piece[pi..pi + 4]);
                        }
                    }
                }
            };
            copy(piece, img, true);
            let _ = DrawIconEx(dc, 0, 0, ci.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            copy(piece, img, false);
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(dc);
        }
    }

    struct Loopback {
        client: IAudioClient,
        capture: IAudioCaptureClient,
        rate: u32,
        channels: u16,
        float: bool,
        bits: u16,
    }
    unsafe impl Send for Loopback {}

    impl Loopback {
        /// AAC only takes 44.1 or 48 kHz. Sound cards set to 96 or 192 kHz get resampled to 48 kHz
        /// (before, those PCs got videos without any sound).
        fn out_rate(&self) -> u32 {
            if self.rate == 44_100 || self.rate == 48_000 { self.rate } else { 48_000 }
        }
    }

    unsafe fn open_loopback() -> Result<Loopback, String> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).map_err(e)?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(e)?;
            let fmt = client.GetMixFormat().map_err(e)?;
            let f = *fmt;
            let float = f.wFormatTag as u32 == 3 /* IEEE float */
                || (f.wFormatTag as u32 == 0xFFFE && {
                    let ext = std::ptr::read_unaligned(fmt as *const WAVEFORMATEXTENSIBLE);
                    let sub = ext.SubFormat;
                    sub == windows::core::GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71)
                });
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 10_000_000, 0, fmt, None).map_err(e)?;
            let capture: IAudioCaptureClient = client.GetService().map_err(e)?;
            let lb = Loopback { client, capture, rate: f.nSamplesPerSec, channels: f.nChannels, float, bits: f.wBitsPerSample };
            CoTaskMemFree(Some(fmt as *const _));
            Ok(lb)
        }
    }

    fn sound_loop(au: Loopback, stream: u32, writer: Arc<Mutex<Writer>>, stop: Arc<AtomicBool>, t0: Instant) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if au.client.Start().is_err() {
                return;
            }
            let rate = au.rate as u64;
            let out_rate = au.out_rate() as u64;
            let mut rs = super::Resampler::new(au.rate, au.out_rate());
            let mut written: u64 = 0; // sound card frames handled so far
            let mut written_out: u64 = 0; // frames written to the file
            let start_frame = (t0.elapsed().as_nanos() as u64 * rate) / 1_000_000_000;
            // silence up to now, so sound and picture start together
            let mut pcm: Vec<i16> = vec![0; (start_frame * 2) as usize];
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
                loop {
                    let Ok(n) = au.capture.GetNextPacketSize() else { break };
                    if n == 0 {
                        break;
                    }
                    let mut data = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    if au.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                        break;
                    }
                    let ch = au.channels as usize;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    for i in 0..frames as usize {
                        for c in 0..2usize {
                            let v = if silent || data.is_null() {
                                0
                            } else {
                                let cc = c.min(ch - 1);
                                if au.float && au.bits == 32 {
                                    let f = *(data as *const f32).add(i * ch + cc);
                                    (f.clamp(-1.0, 1.0) * 32767.0) as i16
                                } else if au.bits == 16 {
                                    *(data as *const i16).add(i * ch + cc)
                                } else {
                                    0
                                }
                            };
                            pcm.push(v);
                        }
                    }
                    let _ = au.capture.ReleaseBuffer(frames);
                }
                // nothing playing gives no packets: fill with silence so the sound stays in step
                let now_frames = (t0.elapsed().as_nanos() as u64 * rate) / 1_000_000_000;
                let have = written + pcm.len() as u64 / 2;
                if have + rate / 10 < now_frames {
                    let gap = now_frames - have - rate / 20;
                    pcm.extend(std::iter::repeat_n(0i16, (gap * 2) as usize));
                }
                if pcm.len() >= (rate / 10 * 2) as usize {
                    let frames = pcm.len() as u64 / 2;
                    let out = rs.run(&pcm);
                    let out_frames = out.len() as u64 / 2;
                    let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
                    let time = written_out * 10_000_000 / out_rate;
                    let dur = out_frames * 10_000_000 / out_rate;
                    if out_frames > 0 && write_audio(&writer, stream, &bytes, time, dur).is_err() {
                        break;
                    }
                    written += frames;
                    written_out += out_frames;
                    pcm.clear();
                }
            }
            let _ = au.client.Stop();
        }
    }

    unsafe fn write_audio(writer: &Arc<Mutex<Writer>>, stream: u32, bytes: &[u8], time: u64, dur: u64) -> Result<(), String> {
        unsafe {
            let buf = MFCreateMemoryBuffer(bytes.len() as u32).map_err(e)?;
            let mut p = std::ptr::null_mut();
            buf.Lock(&mut p, None, None).map_err(e)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            buf.Unlock().map_err(e)?;
            buf.SetCurrentLength(bytes.len() as u32).map_err(e)?;
            let s = MFCreateSample().map_err(e)?;
            s.AddBuffer(&buf).map_err(e)?;
            s.SetSampleTime(time as i64).map_err(e)?;
            s.SetSampleDuration(dur as i64).map_err(e)?;
            writer.lock().unwrap().0.WriteSample(stream, &s).map_err(e)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::io::Write;
    pub fn run(area: PRect, path: PathBuf, fps: u32, sound: bool, stop: Arc<AtomicBool>) -> Result<PathBuf, String> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DISPLAY").is_none() {
            return Err("Recording on Wayland isn't supported yet.".into());
        }
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        let (w, h) = (area.w & !1, area.h & !1);
        let mut args: Vec<String> = vec!["-y".into(), "-loglevel".into(), "error".into(), "-f".into(), "x11grab".into(), "-draw_mouse".into(), "1".into(), "-framerate".into(), fps.to_string(), "-video_size".into(), format!("{w}x{h}"), "-i".into(), format!("{display}+{},{}", area.x, area.y)];
        if sound {
            args.extend(["-f", "pulse", "-i", "default"].map(String::from));
        }
        args.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p"].map(String::from));
        if sound {
            args.extend(["-c:a", "aac", "-b:a", "192k"].map(String::from));
        }
        args.push(path.display().to_string());
        let mut child = std::process::Command::new("ffmpeg")
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|_| "Recording on Linux needs ffmpeg (install the ffmpeg package).".to_string())?;
        while !stop.load(Ordering::Relaxed) {
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(b"q");
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if path.is_file() && std::fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false) {
            Ok(path)
        } else {
            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // a missing sound server shouldn't stop the recording: try once more without sound
            if sound && !stop.load(Ordering::Relaxed) {
                return run(area, path, fps, false, stop);
            }
            Err(if msg.is_empty() { "The recording failed.".into() } else { msg })
        }
    }
}
