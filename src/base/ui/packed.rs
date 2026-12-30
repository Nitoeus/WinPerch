//! Pictures the way files hold them: opened upright and in the colours of the screen, scaled, and packed again.

use crate::image::{MOST_PIXELS, Pixels, fit};
use crate::profile::{in_srgb, untold};
use std::sync::Arc;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, HGLOBAL};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::core::{Error, GUID, Interface, Result, w};

/// What a picture is packed as.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Png,
    Jpg,
    Bmp,
    Tiff,
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Packs opaque pixels as PNG. Per pixel blue, green, red and an unused byte, top to bottom.
pub fn encode_png(w: u32, h: u32, px: &[u8]) -> Result<Vec<u8>> {
    pack(w, h, px, Kind::Png, false)
}

/// Packs a picture whose fourth byte says how opaque each pixel is. Where the kind cannot hold what is see-through, it
/// becomes white.
pub fn encode(w: u32, h: u32, px: &[u8], kind: Kind) -> Result<Vec<u8>> {
    match see_through(px) {
        false => pack(w, h, px, kind, false),
        true if matches!(kind, Kind::Png | Kind::Tiff) => pack(w, h, px, kind, true),
        true => {
            let mut px = px.to_vec();
            on_white(&mut px);
            pack(w, h, &px, kind, false)
        }
    }
}

fn pack(w: u32, h: u32, px: &[u8], kind: Kind, clear: bool) -> Result<Vec<u8>> {
    let container = match kind {
        Kind::Png => GUID_ContainerFormatPng,
        Kind::Jpg => GUID_ContainerFormatJpeg,
        Kind::Bmp => GUID_ContainerFormatBmp,
        Kind::Tiff => GUID_ContainerFormatTiff,
    };
    let (from, to) = if clear { (GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppBGRA) } else { (GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat24bppBGR) };
    unsafe {
        let wic = factory()?;
        let source = wic.CreateBitmapFromMemory(w, h, &from, w * 4, px)?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = wic.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut page = None;
        encoder.CreateNewFrame(&mut page, std::ptr::null_mut())?;
        let page = page.ok_or_else(|| Error::from_hresult(E_FAIL))?;
        page.Initialize(None)?;
        page.SetSize(w, h)?;
        page.SetPixelFormat(&mut { to })?;
        page.WriteSource(&in_format(&wic, &source.cast()?, &to)?, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        let mut told = Default::default();
        stream.Stat(&mut told, STATFLAG_NONAME)?;
        let memory = GetHGlobalFromStream(&stream)?;
        let p = GlobalLock(memory) as *const u8;
        if p.is_null() {
            return Err(Error::from_thread());
        }
        let all = std::slice::from_raw_parts(p, told.cbSize as usize).to_vec();
        let _ = GlobalUnlock(memory);
        Ok(all)
    }
}

pub fn in_format(wic: &IWICImagingFactory, from: &IWICBitmapSource, format: &GUID) -> Result<IWICBitmapSource> {
    unsafe {
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(from, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        conv.cast()
    }
}

/// Copies out pixels of four bytes.
fn pixels(from: &IWICBitmapSource, w: u32, h: u32) -> Result<Vec<u8>> {
    let mut out = vec![0u8; w as usize * h as usize * 4];
    unsafe { from.CopyPixels(std::ptr::null(), w * 4, &mut out)? };
    Ok(out)
}

struct Opened {
    w: u32,
    h: u32,
    /// The first one, if there are several.
    frame: IWICBitmapFrameDecode,
    /// What kind of file it came from.
    container: GUID,
}

/// `most`: more pixels than this are not taken.
fn unpack(wic: &IWICImagingFactory, bytes: &[u8], most: u64) -> Result<Opened> {
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w as u64 * h as u64 > most {
            return Err(Error::new(E_INVALIDARG, "picture too large"));
        }
        Ok(Opened { w, h, frame, container: decoder.GetContainerFormat()? })
    }
}

/// Opens a packed picture upright, at full size and in the colours of the screen. The fourth byte of a pixel says how
/// opaque it is; the others are not mixed with it.
pub fn open(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let wic = factory()?;
    let o = unpack(&wic, bytes, MOST_PIXELS)?;
    // Colours that cannot be turned are better than no picture.
    let turned_colors = in_srgb(&wic, &o.frame).and_then(|s| pixels(&s, o.w, o.h).inspect_err(untold).ok());
    let px = match turned_colors {
        Some(px) => px,
        None => pixels(&in_format(&wic, &o.frame.cast()?, &GUID_WICPixelFormat32bppBGRA)?, o.w, o.h)?,
    };
    Ok(match orientation(&o) {
        1 => (o.w, o.h, px),
        how => turned((o.w, o.h), &px, how),
    })
}

/// Same, opaque: what is see-through becomes white.
pub fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, mut px) = open(bytes)?;
    on_white(&mut px);
    Ok((w, h, px))
}

pub fn see_through(px: &[u8]) -> bool {
    px.iter().skip(3).step_by(4).any(|a| *a < 255)
}

/// Lays a picture on white paper.
pub fn on_white(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4).filter(|p| p[3] < 255) {
        let a = p[3] as u32;
        p[..3].iter_mut().for_each(|c| *c = 255 - ((255 - *c as u32) * a + 127).div_euclid(255) as u8);
        p[3] = 255;
    }
}

/// How a photo has to be turned to stand upright, as cameras write it (1 to 8); 1 if nothing is written.
fn orientation(o: &Opened) -> u16 {
    // Only these two: for the photos of phones Windows turns them itself.
    let place = match o.container {
        c if c == GUID_ContainerFormatJpeg => w!("/app1/ifd/{ushort=274}"),
        c if c == GUID_ContainerFormatTiff => w!("/ifd/{ushort=274}"),
        _ => return 1,
    };
    unsafe {
        let mut v = PROPVARIANT::default();
        let read = o.frame.GetMetadataQueryReader().and_then(|q| q.GetMetadataByName(place, &mut v));
        read.ok().and_then(|_| u16::try_from(&v).ok()).filter(|o| (1..=8).contains(o)).unwrap_or(1)
    }
}

/// A quarter turn to the right and to the left, in the same numbers.
pub const RIGHT: u16 = 6;
pub const LEFT: u16 = 8;

/// Turns or mirrors a picture. `how`: the numbers cameras use.
pub fn turned((w, h): (u32, u32), px: &[u8], how: u16) -> (u32, u32, Vec<u8>) {
    let (w, h) = (w as usize, h as usize);
    let (nw, nh) = if how >= 5 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..nh {
        for x in 0..nw {
            let (a, b) = match how {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                RIGHT => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                LEFT => (w - 1 - y, x),
                _ => (x, y),
            };
            let i = (b * w + a) * 4;
            out.extend_from_slice(&px[i..i + 4]);
        }
    }
    (nw as u32, nh as u32, out)
}

/// Size of a packed picture and a small copy that fits in `room`.
pub fn thumbnail(bytes: &[u8], room: (u32, u32)) -> Result<(u32, u32, Arc<Pixels>)> {
    let wic = factory()?;
    let o = unpack(&wic, bytes, MOST_PIXELS)?;
    let (w, h) = fit((o.w, o.h), room);
    Ok((o.w, o.h, scaled(&wic, &o.frame.cast()?, (w, h))?))
}

/// Crops a packed picture to a centred square and shrinks it to `side` pixels.
pub fn decode_square(bytes: &[u8], side: u32) -> Result<Arc<Pixels>> {
    let wic = factory()?;
    // It is only read, not taken into memory.
    let o = unpack(&wic, bytes, u64::MAX)?;
    let cut = o.w.min(o.h);
    unsafe {
        let clip = wic.CreateBitmapClipper()?;
        clip.Initialize(&o.frame, &WICRect { X: ((o.w - cut) / 2) as i32, Y: ((o.h - cut) / 2) as i32, Width: cut as i32, Height: cut as i32 })?;
        scaled(&wic, &clip.cast()?, (side, side))
    }
}

fn scaled(wic: &IWICImagingFactory, from: &IWICBitmapSource, (w, h): (u32, u32)) -> Result<Arc<Pixels>> {
    unsafe {
        let scale = wic.CreateBitmapScaler()?;
        scale.Initialize(from, w, h, WICBitmapInterpolationModeFant)?;
        Ok(Pixels::new(w, h, pixels(&in_format(wic, &scale.cast()?, &GUID_WICPixelFormat32bppPBGRA)?, w, h)?))
    }
}

/// Scales opaque pixels to any size.
pub fn resize((w, h): (u32, u32), px: &[u8], (nw, nh): (u32, u32)) -> Result<Vec<u8>> {
    unsafe {
        let wic = factory()?;
        let source = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px)?;
        let scale = wic.CreateBitmapScaler()?;
        scale.Initialize(&source, nw, nh, WICBitmapInterpolationModeFant)?;
        let mut out = pixels(&scale.cast()?, nw, nh)?;
        out.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        Ok(out)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

    fn begin() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    /// Packs pixels together with a colour profile and, for a TIFF, the way it has to be turned.
    pub fn packed_with(kind: Kind, (w, h): (u32, u32), px: &[u8], profile: Option<&str>, how: Option<u16>) -> Vec<u8> {
        begin();
        unsafe {
            let wic = factory().unwrap();
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).unwrap();
            let container = if kind == Kind::Tiff { GUID_ContainerFormatTiff } else { GUID_ContainerFormatPng };
            let encoder = wic.CreateEncoder(&container, std::ptr::null()).unwrap();
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            let mut page = None;
            encoder.CreateNewFrame(&mut page, std::ptr::null_mut()).unwrap();
            let page = page.unwrap();
            page.Initialize(None).unwrap();
            page.SetSize(w, h).unwrap();
            page.SetPixelFormat(&mut { GUID_WICPixelFormat32bppBGRA }).unwrap();
            if let Some(name) = profile {
                let c = wic.CreateColorContext().unwrap();
                c.InitializeFromMemory(&crate::profile::tests::wide_profile(name)).unwrap();
                page.SetColorContexts(&[Some(c)]).unwrap();
            }
            if let Some(how) = how {
                page.GetMetadataQueryWriter().unwrap().SetMetadataByName(w!("/ifd/{ushort=274}"), &PROPVARIANT::from(how)).unwrap();
            }
            page.WritePixels(h, w * 4, px).unwrap();
            page.Commit().unwrap();
            encoder.Commit().unwrap();
            let mut told = Default::default();
            stream.Stat(&mut told, STATFLAG_NONAME).unwrap();
            let memory = GetHGlobalFromStream(&stream).unwrap();
            let all = std::slice::from_raw_parts(GlobalLock(memory) as *const u8, told.cbSize as usize).to_vec();
            let _ = GlobalUnlock(memory);
            all
        }
    }

    #[test]
    fn pictures_are_packed_and_opened_unchanged() {
        begin();
        let px: Vec<u8> = (0..60 * 40u32).flat_map(|i| [(i % 60) as u8, (i / 60) as u8, 200, 255]).collect();
        let png = encode_png(60, 40, &px).unwrap();
        assert!(png.starts_with(b"\x89PNG") && decode(&png).unwrap() == (60, 40, px.clone()));
        let (w, h, look) = thumbnail(&png, (30, 30)).unwrap();
        assert_eq!((w, h, look.w, look.h, look.bgra.len()), (60, 40, 30, 20, 30 * 20 * 4));
        assert_eq!(resize((60, 40), &px, (120, 80)).unwrap().len(), 120 * 80 * 4);
        assert_eq!(decode_square(&png, 8).unwrap().bgra.len(), 8 * 8 * 4);
        assert!(decode(b"not a picture").is_err());
    }

    #[test]
    fn what_is_see_through_stays_so_where_the_file_can_hold_it() {
        begin();
        let px: Vec<u8> = [[10, 20, 200, 255], [10, 20, 200, 128], [0, 0, 0, 0]].concat().repeat(20);
        for (kind, start) in [(Kind::Png, &b"\x89PNG"[..]), (Kind::Tiff, b"II*\0")] {
            let all = encode(12, 5, &px, kind).unwrap();
            assert!(all.starts_with(start) && open(&all).unwrap() == (12, 5, px.clone()), "{kind:?}");
            // Where it has to be opaque it lies on white.
            assert_eq!(decode(&all).unwrap().2[..12], [10, 20, 200, 255, 132, 137, 227, 255, 255, 255, 255, 255]);
        }
        for (kind, start) in [(Kind::Jpg, &[0xFF, 0xD8][..]), (Kind::Bmp, b"BM")] {
            let all = encode(12, 5, &px, kind).unwrap();
            let (_, _, px) = open(&all).unwrap();
            assert!(all.starts_with(start) && px[8..12].iter().all(|v| *v > 200) && !see_through(&px), "{kind:?} {:?}", &px[..12]);
        }
        // Without anything see-through a file does not get larger.
        let plain = [1, 2, 3, 255].repeat(60);
        assert_eq!(encode(12, 5, &plain, Kind::Png).unwrap(), encode_png(12, 5, &plain).unwrap());
    }

    #[test]
    fn a_tiff_taken_sideways_stands_upright() {
        let px: Vec<u8> = (1..=6).flat_map(|v| [v, 0, 0, 255]).collect();
        let tiff = packed_with(Kind::Tiff, (3, 2), &px, None, Some(RIGHT));
        assert_eq!(open(&tiff).unwrap(), turned((3, 2), &px, RIGHT));
        assert_eq!(open(&packed_with(Kind::Tiff, (3, 2), &px, None, None)).unwrap(), (3, 2, px));
    }

    #[test]
    fn turning_right_and_left() {
        // 1 2 3
        // 4 5 6
        let px: Vec<u8> = (1..=6).flat_map(|v| [v, 0, 0, 255]).collect();
        let see = |how| {
            let (w, h, px) = turned((3, 2), &px, how);
            (w, h, px.iter().step_by(4).copied().collect::<Vec<u8>>())
        };
        assert_eq!(see(RIGHT), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(see(LEFT), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!((see(3).2, see(2).2, see(4).2), (vec![6, 5, 4, 3, 2, 1], vec![3, 2, 1, 6, 5, 4], vec![4, 5, 6, 1, 2, 3]));
        assert_eq!((see(5).2, see(7).2), (vec![1, 4, 2, 5, 3, 6], vec![6, 3, 5, 2, 4, 1]));
    }
}
