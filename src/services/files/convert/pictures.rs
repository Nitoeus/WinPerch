//! Pictures for the converter: every page of a file, upright and at full size, in another format or in one PDF.

use super::{Done, Fail, Part, To, ending_of, spread};
use crate::profile;
use std::fs::File;
use std::io::{self, BufWriter, ErrorKind, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Interface, w};

/// An open picture file.
struct Book {
    wic: IWICImagingFactory,
    file: IWICBitmapDecoder,
    pages: u32,
    ending: String,
}

impl Book {
    fn open(from: &Path) -> Done<Self> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let file = wic.CreateDecoderFromFilename(&HSTRING::from(from), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            // Windows leaves out the small copies and masks in a TIFF. Elsewhere frames are steps of a moving picture or
            // sizes of the same one: the first stands for all.
            let pages = if file.GetContainerFormat()? == GUID_ContainerFormatTiff { file.GetFrameCount()?.max(1) } else { 1 };
            Ok(Self { wic, file, pages, ending: ending_of(from) })
        }
    }

    /// Writes these pages into one new file. Returns the size of the last one.
    fn write(&self, pages: Range<u32>, into: &Path, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<(u32, u32)> {
        let container = match to {
            To::Png => GUID_ContainerFormatPng,
            To::Tiff => GUID_ContainerFormatTiff,
            To::Bmp => GUID_ContainerFormatBmp,
            _ => GUID_ContainerFormatJpeg,
        };
        unsafe {
            let stream = self.wic.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(into), GENERIC_WRITE.0)?;
            let out = self.wic.CreateEncoder(&container, std::ptr::null())?;
            out.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut size, n) = ((0, 0), pages.len());
            for (i, page) in pages.enumerate() {
                if stop.load(Ordering::Relaxed) {
                    return Err(Fail::Stopped);
                }
                size = self.add(page, &out, to)?;
                progress((i + 1) as f32 / n as f32);
            }
            out.Commit()?;
            Ok(size)
        }
    }

    /// Adds a page, upright and at full size. Returns its size.
    fn add(&self, page: u32, out: &IWICBitmapEncoder, to: To) -> Done<(u32, u32)> {
        const ROWS: u32 = 128;
        // In formats without transparency the background becomes white.
        let opaque = !matches!(to, To::Png | To::Tiff);
        let wic = &self.wic;
        unsafe {
            let frame = self.file.GetFrame(page)?;
            let ink = frame.GetPixelFormat()? == GUID_WICPixelFormat32bppCMYK;
            // A BMP and the pages of our PDF cannot say which colours their numbers stand for: they become those of the
            // screen. So do printing inks, which become red, green and blue everywhere.
            let told = !ink && !matches!(to, To::Bmp | To::Pdf);
            let mut source: IWICBitmapSource = match if told { None } else { profile::in_srgb(wic, &frame) } {
                Some(turned) => turned,
                None => frame.cast()?,
            };
            let turn = turned(&frame, &self.ending);
            if turn != WICBitmapTransformRotate0 {
                // The rotator asks for rows in mixed order; the image is loaded into memory first.
                let whole = wic.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad)?;
                let rotator = wic.CreateBitmapFlipRotator()?;
                rotator.Initialize(&whole, turn)?;
                source = rotator.cast()?;
            }
            let pixels = wic.CreateFormatConverter()?;
            let format = if opaque { GUID_WICPixelFormat32bppPBGRA } else { GUID_WICPixelFormat32bppBGRA };
            pixels.Initialize(&source, &format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let (mut w, mut h) = (0, 0);
            pixels.GetSize(&mut w, &mut h)?;

            let mut page = None;
            out.CreateNewFrame(&mut page, std::ptr::null_mut())?;
            let page = page.ok_or(io::Error::from(ErrorKind::Other))?;
            page.Initialize(None)?;
            page.SetSize(w, h)?;
            // The colour profile is carried over so the wide colours of phone photos do not fade.
            if let Some(profile) = profile(wic, &frame).filter(|_| told) {
                let _ = page.SetColorContexts(&[Some(profile)]);
            }
            if opaque {
                let mut format = GUID_WICPixelFormat24bppBGR;
                page.SetPixelFormat(&mut format)?;
                let wide = (w * 3).next_multiple_of(4) as usize;
                let mut rows = vec![0u8; (w * 4 * ROWS.min(h)) as usize];
                let mut plain = vec![0u8; wide * ROWS.min(h) as usize];
                for y in (0..h).step_by(ROWS as usize) {
                    let n = ROWS.min(h - y);
                    pixels.CopyPixels(&WICRect { X: 0, Y: y as i32, Width: w as i32, Height: n as i32 }, w * 4, &mut rows)?;
                    for (from, to) in rows.chunks_exact((w * 4) as usize).zip(plain.chunks_exact_mut(wide)).take(n as usize) {
                        for (p, q) in from.chunks_exact(4).zip(to.chunks_exact_mut(3)) {
                            let white = 255 - p[3];
                            (q[0], q[1], q[2]) = (p[0].saturating_add(white), p[1].saturating_add(white), p[2].saturating_add(white));
                        }
                    }
                    page.WritePixels(n, wide as u32, &plain[..wide * n as usize])?;
                }
            } else {
                let mut format = GUID_WICPixelFormat32bppBGRA;
                page.SetPixelFormat(&mut format)?;
                page.WriteSource(&pixels, std::ptr::null())?;
            }
            page.Commit()?;
            Ok((w, h))
        }
    }
}

/// Orientation the photo was taken in. The HEIC decoder rotates the image itself.
fn turned(frame: &IWICBitmapFrameDecode, ending: &str) -> WICBitmapTransformOptions {
    if !["jpg", "jpeg", "jfif", "tif", "tiff"].contains(&ending) {
        return WICBitmapTransformRotate0;
    }
    let mut v = Default::default();
    let told = unsafe { frame.GetMetadataQueryReader().and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)) };
    match told.and_then(|_| u32::try_from(&v)) {
        Ok(2) => WICBitmapTransformFlipHorizontal,
        Ok(3) => WICBitmapTransformRotate180,
        Ok(4) => WICBitmapTransformFlipVertical,
        Ok(5) => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
        Ok(6) => WICBitmapTransformRotate90,
        Ok(7) => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
        Ok(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

/// Embedded colour profile.
fn profile(wic: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Option<IWICColorContext> {
    unsafe {
        let mut all = [Some(wic.CreateColorContext().ok()?)];
        let mut n = 0;
        frame.GetColorContexts(&mut all, &mut n).ok()?;
        all[0].take().filter(|_| n > 0)
    }
}

/// Turns a picture file into another format: into a folder if it has several pages and the new format holds only one.
pub fn convert(from: &Path, dir: &Path, stem: &str, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<PathBuf> {
    let book = Book::open(from)?;
    if to == To::Tiff {
        return spread(1, dir, stem, to, stop, &|_| {}, |_, into| book.write(0..book.pages, into, to, stop, progress).map(drop));
    }
    spread(book.pages, dir, stem, to, stop, progress, |i, into| book.write(i..i + 1, into, to, stop, &|_| {}).map(drop))
}

/// Gathers pictures into one PDF: an edge-to-edge JPEG for every page of each.
pub fn album(files: &[PathBuf], into: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let temp = Part(std::env::temp_dir().join(format!("winperch-{}-{}.jpg", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))));
    let mut pdf = Pdf::begin(BufWriter::new(File::create(into)?))?;
    for (i, f) in files.iter().enumerate() {
        let book = Book::open(f)?;
        for n in 0..book.pages {
            let size = book.write(n..n + 1, &temp.0, To::Pdf, stop, &|_| {}).map_err(|e| temp.why(e))?;
            pdf.page(&std::fs::read(&temp.0)?, size)?;
            progress((i as f32 + (n + 1) as f32 / book.pages as f32) / files.len() as f32);
        }
    }
    Ok(pdf.end()?)
}

struct Pdf<W: Write> {
    out: W,
    at: usize,
    /// Positions of objects in the file: 1 catalogue, 2 page list, then three objects per page.
    objects: Vec<usize>,
}

impl<W: Write> Pdf<W> {
    fn begin(out: W) -> io::Result<Self> {
        let mut p = Self { out, at: 0, objects: Vec::new() };
        p.put(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
        p.object(&[b"<< /Type /Catalog /Pages 2 0 R >>"])?;
        // The page list is written last, when the pages are known.
        p.objects.push(0);
        Ok(p)
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.at += b.len();
        self.out.write_all(b)
    }

    fn object(&mut self, body: &[&[u8]]) -> io::Result<()> {
        self.objects.push(0);
        self.numbered(self.objects.len(), body)
    }

    fn numbered(&mut self, n: usize, body: &[&[u8]]) -> io::Result<()> {
        self.objects[n - 1] = self.at;
        self.put(format!("{n} 0 obj\n").as_bytes())?;
        for b in body {
            self.put(b)?;
        }
        self.put(b"\nendobj\n")
    }

    fn page(&mut self, jpeg: &[u8], (w, h): (u32, u32)) -> io::Result<()> {
        // Long edge A4 sized: can be printed as is.
        let k = 842.0 / w.max(h).max(1) as f32;
        let (x, y) = (w as f32 * k, h as f32 * k);
        let first = self.objects.len() + 1;
        self.object(&[format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {x:.2} {y:.2}] /Contents {} 0 R /Resources << /XObject << /R {} 0 R >> >> >>", first + 1, first + 2).as_bytes()])?;
        let draw = format!("q {x:.2} 0 0 {y:.2} 0 0 cm /R Do Q");
        self.object(&[format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes()])?;
        let head = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpeg.len());
        self.object(&[head.as_bytes(), jpeg, b"\nendstream"])
    }

    fn end(mut self) -> io::Result<()> {
        let pages = (self.objects.len() - 2) / 3;
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
        self.numbered(2, &[format!("<< /Type /Pages /Count {pages} /Kids [ {kids}] >>").as_bytes()])?;
        let (table, n) = (self.at, self.objects.len() + 1);
        let mut tail = format!("xref\n0 {n}\n0000000000 65535 f \n");
        for o in &self.objects {
            tail += &format!("{o:010} 00000 n \n");
        }
        tail += &format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
        self.put(tail.as_bytes())?;
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Desk, bmp, go, look};
    use super::super::{Outcome, name_of};
    use super::*;
    use crate::packed;

    /// A TIFF as scanners write it, with a grey page of each size; the number says what else the page is.
    fn tiff(pages: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut out = b"II*\0\x08\0\0\0".to_vec();
        for (i, (w, h, what)) in pages.iter().enumerate() {
            // Number, type (3: two bytes, 4: four) and value of what is told about a page. The pixels come after it.
            let tags = [(254u16, 4u16, *what), (256, 4, *w), (257, 4, *h), (258, 3, 8), (259, 3, 1), (262, 3, 1), (273, 4, 0), (277, 3, 1), (278, 4, *h), (279, 4, w * h)];
            let pixels = (out.len() + 2 + 12 * tags.len() + 4) as u32;
            out.extend((tags.len() as u16).to_le_bytes());
            for (tag, kind, value) in tags {
                out.extend([tag.to_le_bytes(), kind.to_le_bytes()].concat());
                out.extend([1, if tag == 273 { pixels } else { value }].map(u32::to_le_bytes).concat());
            }
            let end = (pixels + w * h).next_multiple_of(2);
            out.extend((if i + 1 < pages.len() { end } else { 0 }).to_le_bytes());
            out.resize(end as usize, (w + h) as u8);
        }
        out
    }

    /// Sizes of the pictures in a folder, by name.
    fn inside(o: &Outcome) -> Vec<(String, (u32, u32))> {
        assert!(o.failed == 0 && o.made.len() == 1, "{}", o.why);
        let mut all: Vec<_> = std::fs::read_dir(&o.made[0]).unwrap().map(|e| e.unwrap().path()).map(|p| (name_of(&p), look(&p).0)).collect();
        all.sort();
        all
    }

    #[test]
    fn no_page_of_a_tiff_is_lost() {
        let d = Desk::new("sayfalar");
        // The second is a small copy of the first, the fourth the mask of the third.
        let fax = d.put("fax.tif", &tiff(&[(40, 60, 0), (20, 30, 1), (80, 30, 2), (80, 30, 4), (50, 50, 0)]));
        let (one, photo) = (d.put("one.tiff", &tiff(&[(40, 60, 0), (20, 30, 1)])), d.put("photo.bmp", &bmp(90, 60)));
        for to in [To::Png, To::Jpg, To::Bmp] {
            let ending = to.ending();
            let want = [(1, (40, 60)), (2, (80, 30)), (3, (50, 50))].map(|(n, size)| (format!("fax {n}.{ending}"), size));
            assert_eq!(inside(&go(&[&fax], to)), want);
            // A single page stays a file.
            assert_eq!(look(&go(&[&one], to).made[0]).0, (40, 60));
        }
        // All of them in one PDF, next to another picture. Long sides are as long as A4.
        let pdf = go(&[&photo, &fax], To::Pdf).made[0].clone();
        let sides: Vec<bool> = inside(&go(&[&pdf], To::Png)).iter().map(|(_, (w, h))| w > h).collect();
        assert_eq!(sides, [true, false, true, false]);
        // Turned into TIFF together with other pictures it keeps its pages.
        let again = go(&[&photo, &fax], To::Tiff).made[1].clone();
        assert_eq!((name_of(&again), Book::open(&again).unwrap().pages), ("fax.tiff".into(), 3));
    }

    #[test]
    fn colors_stay_the_same_where_a_file_cannot_name_them() {
        let d = Desk::new("renkler");
        // Red that is stronger than its numbers say.
        let px = [100, 100, 200, 255].repeat(32 * 32);
        let photo = d.put("photo.png", &packed::tests::packed_with(packed::Kind::Png, (32, 32), &px, Some("Wide"), None));
        let red = |p: &Path| look(p).1[2];
        assert!(red(&go(&[&photo], To::Bmp).made[0]) > 206);
        // A TIFF takes the numbers over together with what they stand for.
        assert_eq!(red(&go(&[&photo], To::Tiff).made[0]), 200);
        let pdf = go(&[&photo], To::Pdf).made[0].clone();
        assert!(red(&go(&[&pdf], To::Png).made[0]) > 206);
    }
}
