//! What the numbers of a picture stand for: its colours turned into those of the screen.

use crate::log;
use crate::packed::in_format;
use windows::Win32::Graphics::Imaging::*;
use windows::core::{Error, Interface};

/// Numbers cameras write for the colours of the screen and for the wider Adobe RGB.
const SRGB: u32 = 1;
const ADOBE_RGB: u32 = 2;

pub fn untold(e: &Error) {
    log::line(&format!("could not turn the colours of a picture: {e}"));
}

/// The picture with its colours turned into those of the screen (sRGB), which its numbers are taken for everywhere here.
/// Phones store wider ones, and shown as they are those look pale. None if there is nothing to turn.
pub fn in_srgb(wic: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Option<IWICBitmapSource> {
    let ink = unsafe { frame.GetPixelFormat() }.is_ok_and(|f| f == GUID_WICPixelFormat32bppCMYK);
    let own = own_colors(wic, frame, ink)?;
    let turn = || unsafe {
        let screen = wic.CreateColorContext()?;
        screen.InitializeFromExifColorSpace(SRGB)?;
        let from: IWICBitmapSource = if ink { frame.cast()? } else { in_format(wic, &frame.cast()?, &GUID_WICPixelFormat32bppBGRA)? };
        let transform = wic.CreateColorTransformer()?;
        transform.Initialize(&from, &own, &screen, &GUID_WICPixelFormat32bppBGRA)?;
        transform.cast()
    };
    turn().inspect_err(untold).ok()
}

/// What the numbers of a picture stand for, unless that is the screen's own colours or not known. `ink`: they are
/// amounts of printing ink.
fn own_colors(wic: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, ink: bool) -> Option<IWICColorContext> {
    let all: Vec<IWICColorContext> = unsafe {
        let mut n = 0;
        frame.GetColorContexts(&mut [], &mut n).ok()?;
        let mut all: Vec<_> = (0..n).map(|_| wic.CreateColorContext().ok()).collect();
        frame.GetColorContexts(&mut all, &mut n).ok()?;
        all.into_iter().flatten().collect()
    };
    let profile = |c: &IWICColorContext| unsafe {
        // Asked for the length alone it tells that, but also that there was no room.
        let mut n = 0;
        let _ = c.GetProfileBytes(&mut [], &mut n);
        let mut bytes = vec![0; n as usize];
        c.GetProfileBytes(&mut bytes, &mut n).ok()?;
        Some(bytes)
    };
    // A profile says more than the number beside it.
    if let Some(c) = all.iter().find(|c| unsafe { c.GetType() } == Ok(WICColorContextProfile)) {
        let bytes = profile(c)?;
        let fits = bytes.get(16..20) == Some(if ink { b"CMYK" } else { b"RGB " });
        return (fits && !is_srgb(&bytes)).then(|| c.clone());
    }
    all.into_iter().find(|c| !ink && unsafe { c.GetExifColorSpace() } == Ok(ADOBE_RGB))
}

/// Is this colour profile the screen's own one? Its name says so, in letters of one byte or of two.
fn is_srgb(profile: &[u8]) -> bool {
    let number = |at: usize| profile.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let part = (0..number(128).min(100)).map(|i| 132 + i * 12).find(|at| profile.get(*at..at + 4) == Some(b"desc"));
    let name = part.and_then(|at| profile.get(number(at + 4)..number(at + 4).saturating_add(number(at + 8)))).unwrap_or_default();
    let letters: Vec<u8> = name.iter().copied().filter(|b| *b != 0).collect();
    letters.windows(4).any(|l| l == b"sRGB")
}

#[cfg(test)]
pub mod tests {
    use crate::packed::tests::packed_with;
    use crate::packed::{Kind, open};

    /// A colour profile named `name` with the wide colours phones use.
    pub fn wide_profile(name: &str) -> Vec<u8> {
        let fixed = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
        let place = |v: [f64; 3]| [b"XYZ \0\0\0\0".to_vec(), v.into_iter().flat_map(fixed).collect()].concat();
        let text = [b"desc\0\0\0\0".to_vec(), (name.len() as u32 + 1).to_be_bytes().to_vec(), name.as_bytes().to_vec(), vec![0; 79]].concat();
        // Brightness grows with the power of 2.2.
        let curve = b"curv\0\0\0\0\0\0\0\x01\x02\x33\0\0".to_vec();
        let mut parts = vec![(b"desc", text), (b"cprt", b"text\0\0\0\0none\0\0\0\0".to_vec()), (b"wtpt", place([0.9642, 1.0, 0.8249]))];
        parts.extend([(b"rXYZ", place([0.51512, 0.2412, -0.00105])), (b"gXYZ", place([0.29198, 0.69225, 0.04189])), (b"bXYZ", place([0.1571, 0.06657, 0.78407]))]);
        parts.extend([(b"rTRC", curve.clone()), (b"gTRC", curve.clone()), (b"bTRC", curve)]);
        let mut head = vec![0u8; 128];
        head[8..12].copy_from_slice(&0x0210_0000u32.to_be_bytes());
        head[12..24].copy_from_slice(b"mntrRGB XYZ ");
        head[24..36].copy_from_slice(&[0x07, 0xD0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
        head[36..40].copy_from_slice(b"acsp");
        head[68..80].copy_from_slice(&[0, 0, 0xF6, 0xD6, 0, 1, 0, 0, 0, 0, 0xD3, 0x2D]);
        let (mut table, mut body) = ((parts.len() as u32).to_be_bytes().to_vec(), Vec::new());
        let first = 128 + 4 + parts.len() * 12;
        for (kind, mut part) in parts {
            table.extend_from_slice(kind);
            table.extend(((first + body.len()) as u32).to_be_bytes());
            table.extend((part.len() as u32).to_be_bytes());
            part.resize(part.len().next_multiple_of(4), 0);
            body.extend(part);
        }
        let mut all = [head, table, body].concat();
        let long = (all.len() as u32).to_be_bytes();
        all[..4].copy_from_slice(&long);
        all
    }

    #[test]
    fn wide_colors_become_those_of_the_screen() {
        // Red that is stronger than its numbers say, grey, and something see-through.
        let px: Vec<u8> = [[100, 100, 200, 255], [128, 128, 128, 255], [100, 100, 200, 77], [60, 60, 60, 0]].concat().repeat(8);
        for kind in [Kind::Png, Kind::Tiff] {
            let (_, _, now) = open(&packed_with(kind, (8, 4), &px, Some("Wide"), None)).unwrap();
            assert!(now[2] > 206 && now[1] < 98 && now[4..8].iter().zip(&px[4..8]).all(|(a, b)| a.abs_diff(*b) < 6), "{kind:?} {:?}", &now[..16]);
            assert_eq!([now[3], now[7], now[11], now[15]], [255, 255, 77, 0], "{kind:?}");
            // One that says it has the screen's colours is left as it is, whatever else it says.
            assert_eq!(open(&packed_with(kind, (8, 4), &px, Some("My sRGB"), None)).unwrap().2, px, "{kind:?}");
            assert_eq!(open(&packed_with(kind, (8, 4), &px, None, None)).unwrap().2, px, "{kind:?}");
        }
    }
}
