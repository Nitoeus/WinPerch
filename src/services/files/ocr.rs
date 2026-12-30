//! Reads the text in a picture with Windows' own recogniser. Works offline; the picture goes nowhere.

use crate::service::{News, Outbox};
use crate::{clips, i18n, image, log, packed};
use std::path::PathBuf;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::Result;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fail {
    /// None of the user's languages has a recogniser installed.
    Language,
    /// There is no text in the picture.
    Empty,
    Broken,
}

/// Small letters are read better when enlarged; pictures up to this size are.
const SMALL: u32 = 1600;

/// Must run on a thread that may wait.
fn read(w: u32, h: u32, px: &[u8]) -> std::result::Result<String, Fail> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| Fail::Language)?;
    let text = recognise(&engine, (w, h), px).map_err(|e| {
        log::line(&format!("could not read the text in the picture: {e}"));
        Fail::Broken
    })?;
    if text.trim().is_empty() { Err(Fail::Empty) } else { Ok(text) }
}

fn recognise(engine: &OcrEngine, size: (u32, u32), px: &[u8]) -> Result<String> {
    let to = wanted(size, OcrEngine::MaxImageDimension()?);
    let scaled = if to == size { None } else { Some(packed::resize(size, px, to)?) };
    let writer = DataWriter::new()?;
    writer.WriteBytes(scaled.as_deref().unwrap_or(px))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, to.0 as i32, to.1 as i32)?;
    let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
    let all: Vec<String> = lines.into_iter().map(|l| l.Text().map(|t| t.to_string_lossy())).collect::<Result<_>>()?;
    Ok(all.join("\r\n"))
}

/// Size the picture is read at. `most`: longest side the recogniser takes.
fn wanted((w, h): (u32, u32), most: u32) -> (u32, u32) {
    let long = w.max(h);
    if long <= SMALL && long * 2 <= most {
        return (w * 2, h * 2);
    }
    image::fit((w, h), (most, most))
}

/// Puts the text in the picture on the clipboard. Returns the icon and message to show.
pub fn copy(owner: isize, w: u32, h: u32, px: &[u8]) -> (char, String) {
    match read(w, h, px) {
        Ok(text) if clips::give(owner, &[clips::text(&text)]) => ('\u{E8C8}', i18n::t("files.ocr.text_copied").into()),
        Ok(_) | Err(Fail::Broken) => ('\u{E783}', i18n::t("files.ocr.couldnt_read_the_text").into()),
        Err(Fail::Empty) => ('\u{E783}', i18n::t("files.ocr.no_text_in_the").into()),
        Err(Fail::Language) => ('\u{E783}', i18n::t("files.ocr.no_language_pack").into()),
    }
}

/// Copies the text in a saved picture and tells with a bubble.
pub fn start(path: PathBuf, out: Outbox) {
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let opened = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| packed::decode(&b).map_err(|e| e.to_string()));
        let (icon, title) = match opened {
            Ok((w, h, px)) => copy(out.hwnd, w, h, &px),
            Err(e) => {
                log::line(&format!("could not open the picture: {e}"));
                ('\u{E783}', i18n::t("files.ocr.couldnt_open_the_picture").into())
            }
        };
        out.send(News::Say { icon, title, ms: 2500, target: None });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_are_enlarged_and_huge_ones_shrunk() {
        assert_eq!(wanted((400, 100), 10_000), (800, 200));
        assert_eq!(wanted((1920, 1080), 10_000), (1920, 1080));
        assert_eq!(wanted((20_000, 1000), 10_000), (10_000, 500));
        assert_eq!(wanted((1000, 1000), 1500), (1000, 1000));
    }

    /// Reads text drawn with GDI. Skipped on computers without a recogniser.
    #[test]
    fn written_text_is_read_back() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let (w, h, px) = crate::shot::tests::sign("WinPerch 2026");
        match read(w, h, &px) {
            Ok(text) => assert!(text.contains("WinPerch") && text.contains("2026"), "{text}"),
            Err(e) => assert_eq!(e, Fail::Language),
        }
        if OcrEngine::TryCreateFromUserProfileLanguages().is_ok() {
            assert_eq!(read(200, 100, &[255; 200 * 100 * 4]), Err(Fail::Empty));
        }
    }
}
