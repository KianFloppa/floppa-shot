//! Linux: what is copied belongs to the program that copied it, and is gone when that program closes. Floppa Shot closes
//! right after its popup, so pictures vanished from the clipboard a few seconds later. A small process of its own
//! (`floppa-shot --hold-clipboard image|text`) therefore keeps the picture until something else is copied.
use image::RgbaImage;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Holder(Option<Child>);

impl Holder {
    pub fn image(&mut self, img: &RgbaImage) -> bool {
        self.start("image", &[&img.width().to_le_bytes(), &img.height().to_le_bytes(), img.as_raw()])
    }

    pub fn text(&mut self, text: &str) -> bool {
        self.start("text", &[text.as_bytes()])
    }

    fn start(&mut self, kind: &str, parts: &[&[u8]]) -> bool {
        // the one before may still be busy with its picture and would then replace the newer one
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let exe = exe.display().to_string();
        let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
        let Ok(mut c) = Command::new(exe).args(["--hold-clipboard", kind]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn() else {
            return false;
        };
        let sent = c.stdin.take().map(|mut i| parts.iter().all(|p| i.write_all(p).is_ok())).unwrap_or(false);
        // it answers once it has everything and can reach the clipboard
        let mut ok = [0u8];
        let ok = sent && c.stdout.take().map(|mut o| o.read_exact(&mut ok).is_ok()).unwrap_or(false);
        crate::diag::log(format!("clipboard: {kind} {}", if ok { "handed over" } else { "failed" }));
        self.0 = Some(c);
        ok
    }
}

/// The holding process: ends by itself when something else is copied.
pub fn hold(kind: &str) {
    use arboard::SetExtLinux;
    let mut data = Vec::new();
    if std::io::stdin().lock().read_to_end(&mut data).is_err() {
        return;
    }
    let mut clip = match arboard::Clipboard::new() {
        Ok(c) => c,
        Err(e) => return crate::diag::log(format!("clipboard: {e}")),
    };
    let ready = || {
        let mut o = std::io::stdout();
        let _ = o.write_all(b"k");
        let _ = o.flush();
    };
    let done = |r: Result<(), arboard::Error>| {
        if let Err(e) = r {
            crate::diag::log(format!("clipboard: {e}"));
        }
    };
    if kind == "text" {
        let Ok(t) = String::from_utf8(data) else { return };
        ready();
        done(clip.set().wait().text(t));
    } else if data.len() > 8 {
        let n = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let (width, height) = (n(0), n(4));
        if data.len() - 8 != width * height * 4 {
            return;
        }
        ready();
        done(clip.set().wait().image(arboard::ImageData { width, height, bytes: data[8..].into() }));
    }
}

/// Automated test: what is in the clipboard right now, as a picture file.
pub fn save_current(to: &std::path::Path) -> Result<(u32, u32), String> {
    let i = arboard::Clipboard::new().and_then(|mut c| c.get_image()).map_err(|e| e.to_string())?;
    let (w, h) = (i.width as u32, i.height as u32);
    RgbaImage::from_raw(w, h, i.bytes.into_owned()).ok_or("wrong size")?.save(to).map_err(|e| e.to_string())?;
    Ok((w, h))
}
