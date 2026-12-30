//! Clipboard history: text and pictures, memory only. Only pinned items are written to disk (see `kept`).
//! Items password managers mark as "do not save" are not taken.

use crate::image::{self, Pixels};
use crate::service::{News, Outbox, spawn};
use crate::{kept, keys, log, packed};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER, HBITMAP};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
use windows::core::{Result, w};

/// Most unpinned items, and how many of them may be pictures: those take more memory.
pub const MAX: usize = 30;
const MAX_PICTURES: usize = 8;
const MAX_BYTES: usize = 1 << 20;
/// Longest text written into one of our windows; those may take in less.
const MAX_TYPED: usize = 32 << 20;
const MAX_PNG: usize = 32 << 20;
/// Box the thumbnail fits in.
const LOOK: (u32, u32) = (168, 108);

const BITMAP: u32 = 2;
const DIB: u32 = 8;
const UNICODE_TEXT: u32 = 13;

#[derive(Clone, PartialEq)]
pub struct Clip {
    /// When it was copied or pinned; also the name of its file while pinned.
    pub id: u64,
    pub pinned: bool,
    pub what: What,
}

#[derive(Clone, PartialEq)]
pub enum What {
    Text(String),
    Picture(Arc<Picture>),
}

pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub png: Vec<u8>,
    pub look: Arc<Pixels>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.png == other.png
    }
}

impl Picture {
    pub fn new(png: Vec<u8>) -> Result<Arc<Self>> {
        let (w, h, look) = packed::thumbnail(&png, LOOK)?;
        Ok(Arc::new(Self { w, h, png, look }))
    }
}

pub enum Cmd {
    /// The clipboard changed.
    Read,
    /// Put on the clipboard and paste into the foreground app.
    Paste(What),
    /// Pinned: survives closing.
    Keep(Clip),
    /// No longer pinned.
    Forget(u64),
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("clipboard", move || {
        let kept = kept::load(&kept::dir());
        if !kept.is_empty() {
            out.send(News::Kept(kept));
        }
        while let Ok(cmd) = rx.recv() {
            match cmd {
                Cmd::Read => {
                    // Short wait until the copying app releases the clipboard.
                    std::thread::sleep(Duration::from_millis(60));
                    // Packing a large picture takes a while; the clipboard is released before that.
                    if let Some(what) = opened(out.hwnd, || unsafe { read() }).flatten().and_then(Found::pack) {
                        out.send(News::Clip(Clip { id: stamp(), pinned: false, what }));
                    }
                }
                Cmd::Paste(what) => {
                    if give(out.hwnd, &formats(&what)) {
                        std::thread::sleep(Duration::from_millis(80));
                        keys::chord(&[VK_CONTROL, VK_V]);
                    }
                }
                Cmd::Keep(clip) => kept::save(&kept::dir(), &clip),
                Cmd::Forget(id) => kept::remove(&kept::dir(), id),
            }
        }
        Ok(())
    });
}

/// Grows with time; no two items share it.
pub fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

/// Retries a few times if another app is holding the clipboard.
fn opened<R>(hwnd: isize, f: impl FnOnce() -> R) -> Option<R> {
    unsafe {
        let ready = (0..8).any(|i| {
            std::thread::sleep(Duration::from_millis(i * 15));
            OpenClipboard(Some(HWND(hwnd as _))).is_ok()
        });
        ready.then(|| {
            let r = f();
            let _ = CloseClipboard();
            r
        })
    }
}

/// What was on the clipboard, not yet packed.
enum Found {
    Text(String),
    Png(Vec<u8>),
    Pixels(u32, u32, Vec<u8>),
}

impl Found {
    fn pack(self) -> Option<What> {
        let png = match self {
            Found::Text(t) => return Some(What::Text(t)),
            Found::Png(p) => Ok(p),
            Found::Pixels(w, h, px) => packed::encode_png(w, h, &px),
        };
        png.and_then(Picture::new).inspect_err(|e| log::line(&format!("could not read the copied picture: {e}"))).ok().map(What::Picture)
    }
}

unsafe fn read() -> Option<Found> {
    unsafe {
        for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")] {
            if IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok() {
                return None;
            }
        }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if bytes(history, MAX_BYTES).is_some_and(|v| v.first() == Some(&0)) {
            return None;
        }
        // Office puts a picture of copied text next to it: the text is what was meant.
        if IsClipboardFormatAvailable(UNICODE_TEXT).is_ok() {
            let raw = bytes(UNICODE_TEXT, MAX_BYTES)?;
            let wide: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
            let text = String::from_utf16_lossy(&wide);
            return (!text.trim().is_empty()).then_some(Found::Text(text));
        }
        if let Some(mut png) = bytes(png_format(), MAX_PNG)
            && let Some(n) = png_length(&png)
        {
            png.truncate(n);
            return Some(Found::Png(png));
        }
        let bitmap = HBITMAP(GetClipboardData(BITMAP).ok()?.0);
        image::pixels_of(bitmap).map(|(w, h, px)| Found::Pixels(w, h, px))
    }
}

fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

/// Clipboard memory may be longer than what was put in it. None if this is not a whole PNG.
fn png_length(b: &[u8]) -> Option<usize> {
    if !b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut at = 8usize;
    loop {
        let head = b.get(at..at.checked_add(8)?)?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        at = at.checked_add(size)?.checked_add(12)?;
        if &head[4..] == b"IEND" {
            return (at <= b.len()).then_some(at);
        }
    }
}

unsafe fn bytes(format: u32, most: usize) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > most {
            return None;
        }
        let p = GlobalLock(memory) as *const u8;
        let data = (!p.is_null()).then(|| std::slice::from_raw_parts(p, size).to_vec());
        let _ = GlobalUnlock(memory);
        data
    }
}

type Format = (u32, Vec<u8>);

fn formats(what: &What) -> Vec<Format> {
    match what {
        What::Text(t) => vec![text(t)],
        What::Picture(p) => {
            let plain = packed::decode(&p.png).map(|(w, h, px)| picture(w, h, &px));
            [(png_format(), p.png.clone())].into_iter().chain(plain).collect()
        }
    }
}

pub fn text(t: &str) -> Format {
    (UNICODE_TEXT, t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}

/// `px`: top to bottom, per pixel blue, green, red and an unused byte. On the clipboard rows go bottom-up.
pub fn picture(w: u32, h: u32, px: &[u8]) -> Format {
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: h as i32, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
    // SAFETY: a plain struct of integers without padding.
    let mut all = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<BITMAPINFOHEADER>()) }.to_vec();
    all.reserve(px.len());
    px.chunks_exact(w as usize * 4).rev().for_each(|row| all.extend_from_slice(row));
    (DIB, all)
}

/// Replaces what is on the clipboard with one thing in several formats. True if at least one was taken.
pub fn give(owner: isize, all: &[Format]) -> bool {
    let put = || unsafe { EmptyClipboard().is_ok() && all.iter().filter(|(format, data)| put_one(*format, data).is_ok()).count() > 0 };
    opened(owner, put).unwrap_or(false)
}

/// Text on the clipboard.
pub fn take_text(owner: isize) -> Option<String> {
    let raw = opened(owner, || unsafe { bytes(UNICODE_TEXT, MAX_TYPED) })??;
    let wide: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}

/// The first line of the text on the clipboard, for a box that holds one line.
pub fn take_line(owner: isize) -> Option<String> {
    take_text(owner).map(|t| t.lines().next().unwrap_or("").into())
}

/// Picture on the clipboard: its size and opaque pixels.
pub fn take_picture(owner: isize) -> Option<(u32, u32, Vec<u8>)> {
    let found = opened(owner, || unsafe {
        let png = bytes(png_format(), MAX_PNG).and_then(|b| png_length(&b).map(|n| b[..n].to_vec()));
        png.map(Found::Png).or_else(|| image::pixels_of(HBITMAP(GetClipboardData(BITMAP).ok()?.0)).map(|(w, h, px)| Found::Pixels(w, h, px)))
    })??;
    match found {
        Found::Png(p) => packed::decode(&p).ok(),
        Found::Pixels(w, h, px) => Some((w, h, px)),
        Found::Text(_) => None,
    }
}

/// Puts text on the clipboard. False, with a line in the log, if another app keeps holding it.
pub fn give_text(owner: isize, t: &str) -> bool {
    let done = give(owner, &[text(t)]);
    if !done {
        crate::log::line("could not copy: the clipboard is in use");
    }
    done
}

unsafe fn put_one(format: u32, data: &[u8]) -> Result<()> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let p = GlobalLock(memory) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(memory);
        // On success the memory belongs to Windows.
        let done = SetClipboardData(format, Some(HANDLE(memory.0))).map(drop);
        if done.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        done
    }
}

fn pins(all: &[Clip]) -> usize {
    all.iter().filter(|c| c.pinned).count()
}

/// Pinned ones first, then newest first; the same thing coming again moves up, a pinned one stays put.
pub fn remember(all: &mut Vec<Clip>, new: Clip) {
    if all.iter().any(|c| c.pinned && c.what == new.what) {
        return;
    }
    all.retain(|c| c.pinned || c.what != new.what);
    all.insert(pins(all), new);
    trim(all);
}

fn trim(all: &mut Vec<Clip>) {
    let (mut n, mut pictures) = (0, 0);
    all.retain(|c| {
        if c.pinned {
            return true;
        }
        let picture = matches!(c.what, What::Picture(_));
        n += 1;
        pictures += picture as usize;
        n <= MAX && (!picture || pictures <= MAX_PICTURES)
    });
}

/// Pins item `i` or lets it go; returns what the service must do.
pub fn turn_pin(all: &mut Vec<Clip>, i: usize) -> Option<Cmd> {
    if i >= all.len() {
        return None;
    }
    let mut c = all.remove(i);
    c.pinned = !c.pinned;
    if !c.pinned {
        let id = c.id;
        all.insert(pins(all), c);
        trim(all);
        return Some(Cmd::Forget(id));
    }
    // The file name follows the pinning order.
    c.id = stamp();
    all.insert(0, c.clone());
    Some(Cmd::Keep(c))
}

/// Pinned items read from disk go before what was copied meanwhile.
pub fn bring_back(all: &mut Vec<Clip>, kept: Vec<Clip>) {
    all.retain(|c| !kept.iter().any(|k| k.id == c.id || k.what == c.what));
    all.splice(0..0, kept);
}

/// One line in the list: the first non-empty line and the total line count.
pub fn preview(text: &str) -> (String, usize) {
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    (first.chars().take(160).collect(), text.trim().lines().count())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

    pub fn note(text: &str) -> Clip {
        Clip { id: stamp(), pinned: false, what: What::Text(text.into()) }
    }

    /// A picture of a single colour.
    pub fn drawing(w: u32, h: u32, colour: [u8; 3]) -> Clip {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let px = [colour[0], colour[1], colour[2], 0].repeat((w * h) as usize);
        Clip { id: stamp(), pinned: false, what: What::Picture(Picture::new(packed::encode_png(w, h, &px).unwrap()).unwrap()) }
    }

    fn texts(all: &[Clip]) -> Vec<&str> {
        all.iter().map(|c| if let What::Text(t) = &c.what { t.as_str() } else { "picture" }).collect()
    }

    #[test]
    fn newest_first_without_repeats() {
        let mut all = Vec::new();
        for t in ["a", "b", "a"] {
            remember(&mut all, note(t));
        }
        assert_eq!(texts(&all), ["a", "b"]);
        (0..100).for_each(|i| remember(&mut all, note(&i.to_string())));
        assert_eq!((all.len(), texts(&all)[0]), (MAX, "99"));
    }

    #[test]
    fn pinned_ones_stay_on_top_and_are_never_dropped() {
        let mut all = Vec::new();
        for t in ["old", "middle", "new"] {
            remember(&mut all, note(t));
        }
        assert!(matches!(turn_pin(&mut all, 2), Some(Cmd::Keep(c)) if c.pinned));
        assert_eq!(texts(&all), ["old", "new", "middle"]);
        // The same text copied again neither moves nor doubles it.
        remember(&mut all, note("old"));
        (0..100).for_each(|i| remember(&mut all, note(&i.to_string())));
        assert_eq!((all.len(), texts(&all)[0], texts(&all)[1]), (MAX + 1, "old", "99"));
        let id = all[0].id;
        assert!(matches!(turn_pin(&mut all, 0), Some(Cmd::Forget(i)) if i == id));
        assert!(all.len() == MAX && all.iter().all(|c| !c.pinned));
        assert!(turn_pin(&mut all, 99).is_none());
    }

    #[test]
    fn only_a_few_pictures_are_kept() {
        let mut all = vec![];
        remember(&mut all, note("text"));
        (0..20).for_each(|i| remember(&mut all, drawing(4, 4, [i * 10, 0, 0])));
        assert_eq!((all.len(), texts(&all)[MAX_PICTURES]), (MAX_PICTURES + 1, "text"));
        let again = all[3].clone();
        remember(&mut all, again);
        assert_eq!(all.len(), MAX_PICTURES + 1);
    }

    #[test]
    fn kept_ones_come_back_before_the_rest() {
        let mut all = vec![note("same"), note("fresh")];
        let kept = vec![Clip { pinned: true, ..note("same") }, Clip { pinned: true, ..note("other") }];
        bring_back(&mut all, kept.clone());
        bring_back(&mut all, kept);
        assert_eq!(texts(&all), ["same", "other", "fresh"]);
    }

    #[test]
    fn png_ends_where_it_says() {
        let What::Picture(p) = drawing(20, 10, [1, 2, 3]).what else { panic!() };
        let mut long = p.png.clone();
        long.extend([0; 40]);
        assert_eq!((png_length(&long), png_length(&p.png[..p.png.len() - 1]), png_length(b"hello")), (Some(p.png.len()), None, None));
        assert_eq!(png_length(b"\x89PNG\r\n\x1a\n\xff\xff\xff\xffIDAT"), None);
        // Rows are turned over for the clipboard.
        let (_, dib) = picture(1, 2, &[1, 1, 1, 0, 2, 2, 2, 0]);
        assert_eq!(dib[40..], [2, 2, 2, 0, 1, 1, 1, 0]);
        assert_eq!(formats(&What::Picture(p)).len(), 2);
    }

    #[test]
    fn preview_takes_first_real_line() {
        assert_eq!(preview("\n\n  merhaba \n dünya\n"), ("merhaba".into(), 2));
    }
}
