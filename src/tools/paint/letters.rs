//! Turns text into a mask: how much paint each pixel gets.

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

/// Size of the mask and its bytes for one line of text, `tall` pixels high. Empty if there is nothing to write.
pub fn mask(text: &str, tall: f32) -> ((u32, u32), Vec<u8>) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return ((0, 0), Vec::new());
    }
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(tall.round() as i32, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let old_font = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        // Slanted ends of the last letter may reach over its width.
        let (w, h) = ((size.cx + (tall / 6.0) as i32 + 1).clamp(1, 16_000), size.cy.clamp(1, 16_000));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mut out = ((0, 0), Vec::new());
        if let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bitmap.into());
            // White on black: the brightness is the mask.
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            DrawTextW(dc, &mut wide, &mut RECT { left: 0, top: 0, right: w, bottom: h }, DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP);
            let _ = GdiFlush();
            // SAFETY: the bitmap was made with this size and is still selected.
            let px = std::slice::from_raw_parts(bits as *const u8, w as usize * h as usize * 4);
            out = ((w as u32, h as u32), px.chunks_exact(4).map(|p| p[1]).collect());
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
        }
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_becomes_a_mask_of_its_size() {
        let ((w, h), m) = mask("Işık & ağaç", 40.0);
        assert!(w > 100 && (30..=60).contains(&h) && m.len() == (w * h) as usize);
        // Solid inside, soft at the edges, empty between.
        assert!(m.contains(&255) && m.contains(&0) && m.iter().any(|v| (1..255).contains(v)));
        assert!(mask("Işık & ağaç", 80.0).0.0 > w * 3 / 2);
        assert_eq!(mask("", 40.0), ((0, 0), Vec::new()));
    }
}
