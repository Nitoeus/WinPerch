//! Width of a text without a drawing surface: the mouse asks for the places of buttons that are as wide as their
//! names before anything is drawn.

use crate::gfx::{Font, text_format};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Graphics::DirectWrite::*;

#[derive(Default)]
struct Ruler {
    write: Option<IDWriteFactory>,
    /// Names are few and asked for at every move of the mouse.
    known: HashMap<(&'static str, Font), f32>,
}

thread_local!(static RULER: RefCell<Ruler> = RefCell::default());

/// Width of `s` in dips; 0 if Windows cannot tell.
pub fn width(s: &'static str, font: Font) -> f32 {
    RULER.with_borrow_mut(|r| {
        if let Some(w) = r.known.get(&(s, font)) {
            return *w;
        }
        if r.write.is_none() {
            r.write = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok();
        }
        let Some(w) = r.write.as_ref().and_then(|f| measured(f, s, font)) else { return 0.0 };
        r.known.insert((s, font), w);
        w
    })
}

fn measured(write: &IDWriteFactory, s: &str, font: Font) -> Option<f32> {
    let wide: Vec<u16> = s.encode_utf16().collect();
    let mut m = DWRITE_TEXT_METRICS::default();
    unsafe {
        let format = text_format(write, font).ok()?;
        write.CreateTextLayout(&wide, &format, 4000.0, 100.0).ok()?.GetMetrics(&mut m).ok()?;
    }
    Some(m.widthIncludingTrailingWhitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{NAME, TITLE};

    #[test]
    fn longer_and_larger_texts_are_wider() {
        let (short, long, large) = (width("Müzik", NAME), width("Hızlı ayarlar", NAME), width("Müzik", TITLE));
        assert!(short > 10.0 && long > short && large > short, "{short} {long} {large}");
        assert_eq!(width("Müzik", NAME), short);
    }
}