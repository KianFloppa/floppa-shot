//! "Copy text": reads the text in a screenshot. Windows has a text reader built in (the one the Snipping Tool
//! and Photos use), so nothing is downloaded and nothing leaves the PC. Linux uses tesseract if installed.

use image::RgbaImage;

#[cfg(windows)]
pub fn read_text(img: &RgbaImage) -> Result<String, String> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    let e = |e: windows::core::Error| e.message().to_string();
    // the reader works best on text that isn't tiny: small shots are scaled up
    let scaled;
    let img = if img.width() < 800 && img.height() < 2000 {
        scaled = image::imageops::resize(img, img.width() * 2, img.height() * 2, image::imageops::FilterType::CatmullRom);
        &scaled
    } else {
        img
    };
    let max = OcrEngine::MaxImageDimension().map_err(e)?;
    if img.width() > max || img.height() > max {
        return Err(format!("The picture is too big to read (largest side {max} pixels)."));
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "Windows has no text recognition for your languages. Add one under Settings, Time & language, Language.".to_string())?;
    let mut bgra = Vec::with_capacity(img.as_raw().len());
    for p in img.pixels() {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    let w = DataWriter::new().map_err(e)?;
    w.WriteBytes(&bgra).map_err(e)?;
    let buf = w.DetachBuffer().map_err(e)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, img.width() as i32, img.height() as i32).map_err(e)?;
    let res = engine.RecognizeAsync(&bmp).map_err(e)?.join().map_err(e)?;
    let mut out = String::new();
    for line in res.Lines().map_err(e)? {
        out.push_str(&line.Text().map_err(e)?.to_string_lossy());
        out.push('\n');
    }
    Ok(out.trim_end().to_string())
}

#[cfg(not(windows))]
pub fn read_text(img: &RgbaImage) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("floppa-shot-ocr-{}.png", std::process::id()));
    img.save(&tmp).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("tesseract").arg(&tmp).arg("stdout").output();
    let _ = std::fs::remove_file(&tmp);
    match out {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim_end().to_string()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(_) => Err("Reading text needs tesseract (install the tesseract-ocr package).".into()),
    }
}

#[cfg(test)]
mod tests {
    /// Windows' text reader on a known picture (runs on the Windows build server).
    #[cfg(windows)]
    #[test]
    fn reads_text() {
        let img = image::load_from_memory(include_bytes!("../tests/ocr.png")).unwrap().to_rgba8();
        match super::read_text(&img) {
            Ok(t) => assert!(t.contains("Floppa") && t.contains("2026"), "read: {t:?}"),
            // a build server without any OCR language can't test this; say so instead of failing
            Err(e) if e.contains("no text recognition") => eprintln!("skipped: {e}"),
            Err(e) => panic!("{e}"),
        }
    }
}
