//! Images in memory: getting icons and bitmaps, dominant colour.

use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetIconInfo, HICON, ICONINFO};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Graphics::Gdi::*;
use windows::core::Result;

/// Larger pictures are not taken into memory: 65 megapixels are 260 MB.
pub const MOST_PIXELS: u64 = 65_000_000;

/// Premultiplied BGRA pixels. `id` is the key of the graphics card cache.
#[derive(PartialEq)]
pub struct Pixels {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Pixels {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Arc<Self> {
        Arc::new(Self { id: new_id(), w, h, bgra })
    }
}

/// Key of one more picture on the graphics card.
pub fn new_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Largest size with the same shape that fits in `room`; never larger than it was.
pub fn fit((w, h): (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let k = (room.0 as f32 / w as f32).min(room.1 as f32 / h as f32).min(1.0);
    (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1))
}

/// Pixels of a bitmap that stays with its owner; made opaque.
pub fn pixels_of(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, mut px) = read_bitmap(bmp)?;
    px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    Some((w, h, px))
}

/// Icon for a window's title bar and Alt+Tab.
pub fn window_icon(p: &Pixels) -> Result<HICON> {
    unsafe {
        let color = CreateBitmap(p.w as i32, p.h as i32, 1, 32, Some(p.bgra.as_ptr() as _));
        let mask = CreateBitmap(p.w as i32, p.h as i32, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmColor: color, hbmMask: mask, ..Default::default() });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

/// Turns an HBITMAP into pixels and deletes it.
pub fn from_hbitmap(bmp: HBITMAP) -> Option<Arc<Pixels>> {
    let got = read_bitmap(bmp);
    unsafe {
        let _ = DeleteObject(bmp.into());
    }
    got.map(|(w, h, px)| Pixels::new(w, h, px))
}

/// Like `from_hbitmap`, for icons from the shell: their soft edges come at full colour, not yet mixed with
/// their transparency. Drawn that way the edges are jagged and too bright.
pub fn from_shell(bmp: HBITMAP) -> Option<Arc<Pixels>> {
    let p = from_hbitmap(bmp)?;
    if !p.bgra.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
        return Some(p);
    }
    let mut px = p.bgra.clone();
    premultiply(&mut px);
    Some(Pixels::new(p.w, p.h, px))
}

/// A soft wash of the picture's colours to stand behind text: a handful of pixels, blurred by being stretched.
/// Dark or light enough for text on it.
pub fn haze(p: &Pixels, light: bool) -> Arc<Pixels> {
    const SIDE: usize = 10;
    let (w, h) = (p.w as usize, p.h as usize);
    let mut sums = [[0u64; 4]; SIDE * SIDE];
    for (i, px) in p.bgra.chunks_exact(4).enumerate() {
        let sum = &mut sums[(i / w * SIDE / h) * SIDE + i % w * SIDE / w];
        (0..3).for_each(|c| sum[c] += px[c] as u64);
        sum[3] += 1;
    }
    let at = |x: usize, y: usize, c: usize| {
        let s = sums[y * SIDE + x];
        s[c] as f32 / s[3].max(1) as f32
    };
    let near = |v: usize| v.saturating_sub(1)..=(v + 1).min(SIDE - 1);
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for (y, x) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (y, x))) {
        for c in 0..3 {
            let around: Vec<f32> = near(y).flat_map(|b| near(x).map(move |a| (a, b))).map(|(a, b)| at(a, b, c)).collect();
            let v = around.iter().sum::<f32>() / around.len() as f32;
            out.push(if light { 255.0 - (255.0 - v) * HAZE_LIGHT } else { v * HAZE_DARK } as u8);
        }
        out.push(255);
    }
    Pixels::new(SIDE as u32, SIDE as u32, out)
}

/// The most a haze differs from white or black, 0..1.
pub const HAZE_LIGHT: f32 = 0.19;
pub const HAZE_DARK: f32 = 0.40;

fn premultiply(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
    }
}

fn read_bitmap(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = BITMAP::default();
        let got = GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if got == 0 || w <= 0 || h == 0 || w as u64 * h as u64 > MOST_PIXELS {
            return None;
        }
        let mut out = vec![0u8; w as usize * h as usize * 4];
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let dc = GetDC(None);
        let lines = GetDIBits(dc, bmp, 0, h as u32, Some(out.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (lines == h).then_some((w as u32, h as u32, out))
    }
}

/// Gets the icon at its own size; `h` stays with its owner.
pub fn from_hicon(h: HICON) -> Option<Arc<Pixels>> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(h, &mut info).ok()?;
        let mask = from_hbitmap(info.hbmMask);
        if info.hbmColor.is_invalid() {
            return None;
        }
        let color = from_hbitmap(info.hbmColor)?;
        let mut px = color.bgra.clone();
        // In an old icon without alpha, the black-and-white mask tells it.
        if px.chunks_exact(4).all(|p| p[3] == 0) {
            let mask = mask.filter(|m| m.bgra.len() == px.len())?;
            for (p, m) in px.chunks_exact_mut(4).zip(mask.bgra.chunks_exact(4)) {
                p[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        premultiply(&mut px);
        Some(Pixels::new(color.w, color.h, px))
    }
}

/// The most vivid colour of the cover, lightened enough to read on a dark background. None for a grey cover.
pub fn accent(p: &Pixels) -> Option<[f32; 3]> {
    vivid(p).map(readable)
}

/// The most vivid colour of the image, as is. None for a grey image.
pub fn vivid(p: &Pixels) -> Option<[f32; 3]> {
    let mut bins = [([0f32; 3], 0f32); 12];
    for px in p.bgra.chunks_exact(4).step_by(7) {
        let [r, g, b] = [px[2] as f32 / 255.0, px[1] as f32 / 255.0, px[0] as f32 / 255.0];
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        if chroma < 0.12 {
            continue;
        }
        let hue = if max == r { ((g - b) / chroma).rem_euclid(6.0) } else if max == g { (b - r) / chroma + 2.0 } else { (r - g) / chroma + 4.0 };
        let bin = &mut bins[(hue * 2.0) as usize % 12];
        for (sum, c) in bin.0.iter_mut().zip([r, g, b]) {
            *sum += c * chroma;
        }
        bin.1 += chroma;
    }
    let (sum, weight) = bins.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (weight > 1.0).then(|| sum.map(|c| c / weight))
}

/// Mixes the colour towards white until its lightness is at least 0.55.
pub fn readable(c: [f32; 3]) -> [f32; 3] {
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let l = luma(c);
    if l >= 0.55 {
        return c;
    }
    let t = (0.55 - l) / (1.0 - l);
    c.map(|v| v + (1.0 - v) * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_shape_and_never_grows() {
        assert_eq!((fit((1920, 1080), (680, 204)), fit((3, 2), (680, 204)), fit((5000, 1), (680, 204))), ((362, 204), (3, 2), (680, 1)));
    }

    #[test]
    fn accent_ignores_grey_and_lifts_dark_colours() {
        let grey = Pixels::new(20, 20, vec![90; 1600]);
        assert!(accent(&grey).is_none());
        let navy: Vec<u8> = [120, 20, 10, 255].repeat(400);
        let c = accent(&Pixels::new(20, 20, navy)).unwrap();
        assert!(c[2] > c[0]);
        assert!(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] > 0.54);
    }
}
