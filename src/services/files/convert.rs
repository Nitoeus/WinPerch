//! File converter: writes the new file next to the original and does not touch the original. Uses Windows'
//! own codecs, and the installed Office for documents; nothing goes to the internet.

mod pictures;

use crate::{log, office};
use crate::service::{News, Outbox};
use crate::i18n;
use std::fs::OpenOptions;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::Graphics::Imaging::{CLSID_WICJpegEncoder, CLSID_WICPngEncoder};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, MOVE_FILE_FLAGS, MoveFileExW};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{GUID, HSTRING};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Pdf,
    /// Word, Excel and PowerPoint files.
    Document,
    Sheet,
    Slides,
}

impl Kind {
    pub fn needs_office(self) -> bool {
        matches!(self, Kind::Document | Kind::Sheet | Kind::Slides)
    }
}

const PICTURES: [&str; 14] = ["png", "jpg", "jpeg", "jfif", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif", "ico", "jxr"];
const SOUNDS: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
const DOCUMENTS: [&str; 5] = ["docx", "doc", "docm", "odt", "rtf"];
const SHEETS: [&str; 4] = ["xlsx", "xls", "xlsm", "ods"];
const SLIDES: [&str; 5] = ["pptx", "ppt", "pptm", "ppsx", "odp"];
const VIDEOS: [&str; 10] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    /// Small video whose short side is at most 720.
    Small,
    Mp3,
    M4a,
    Wav,
    Flac,
}

impl To {
    pub fn label(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Small => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
        }
    }

    fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Small => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
        }
    }
}

fn ending_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn kind_of(p: &Path) -> Option<Kind> {
    let e = ending_of(p);
    let e = e.as_str();
    match () {
        _ if PICTURES.contains(&e) => Some(Kind::Picture),
        _ if SOUNDS.contains(&e) => Some(Kind::Sound),
        _ if VIDEOS.contains(&e) => Some(Kind::Video),
        _ if e == "pdf" => Some(Kind::Pdf),
        _ if DOCUMENTS.contains(&e) => Some(Kind::Document),
        _ if SHEETS.contains(&e) => Some(Kind::Sheet),
        _ if SLIDES.contains(&e) => Some(Kind::Slides),
        _ => None,
    }
}

/// Files of the same kind to be converted together.
#[derive(Clone, PartialEq, Debug)]
pub struct Files {
    pub kind: Kind,
    pub paths: Vec<PathBuf>,
    /// Left out because they are of another kind.
    pub skipped: usize,
    /// A document, but this computer has neither Office nor LibreOffice.
    pub lacks_office: bool,
}

/// Takes the first convertible dropped file and those of the same kind.
pub fn pick(all: Vec<PathBuf>) -> Option<Files> {
    let kind = all.iter().find_map(|p| kind_of(p))?;
    let total = all.len();
    let paths: Vec<PathBuf> = all.into_iter().filter(|p| kind_of(p) == Some(kind)).collect();
    Some(Files { kind, skipped: total - paths.len(), paths, lacks_office: kind.needs_office() && !office::can(kind) })
}

impl Files {
    pub fn title(&self) -> String {
        match &self.paths[..] {
            [one] => name_of(one),
            many => {
                let n = many.len();
                let key = match self.kind {
                    Kind::Picture => "files.convert.n_pictures",
                    Kind::Sound => "files.convert.n_sound_files",
                    Kind::Video => "files.convert.n_videos",
                    Kind::Pdf => return format!("{n} PDF"),
                    Kind::Document => "files.convert.n_documents",
                    Kind::Sheet => "files.convert.n_spreadsheets",
                    Kind::Slides => "files.convert.n_presentations",
                };
                i18n::tf(key, &[("n", &n)])
            }
        }
    }

    /// Offered formats; a format all of them already are is not offered.
    pub fn offers(&self) -> Vec<To> {
        let all: &[To] = match self.kind {
            Kind::Picture => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
            Kind::Sound => &[To::Mp3, To::M4a, To::Wav, To::Flac],
            Kind::Video => &[To::Mp4, To::Small, To::Mp3, To::M4a, To::Wav],
            Kind::Pdf => &[To::Jpg, To::Png],
            _ if self.lacks_office => &[],
            Kind::Document | Kind::Sheet | Kind::Slides => &[To::Pdf],
        };
        let same = |to: To, p: &Path| match ending_of(p).as_str() {
            "jpeg" | "jfif" => to == To::Jpg,
            "tif" => to == To::Tiff,
            e => to != To::Small && e == to.ending(),
        };
        all.iter().copied().filter(|to| !self.paths.iter().all(|p| same(*to, p))).collect()
    }
}

pub fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// State of the conversion page.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Job {
    #[default]
    Empty,
    Ready(Files),
    Running {
        files: Files,
        to: To,
        part: f32,
    },
    Done(Outcome),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Outcome {
    /// Produced files; a folder where several pages became pictures.
    pub made: Vec<PathBuf>,
    pub failed: usize,
    /// Reason of the first error.
    pub why: &'static str,
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    Stopped,
    Why(&'static str),
}

/// What the user can do something about; None for all else.
fn reason(kind: ErrorKind) -> Option<&'static str> {
    Some(match kind {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => i18n::t("files.convert.this_folder_cant_be"),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => i18n::t("files.convert.the_disk_is_full"),
        ErrorKind::NotFound => i18n::t("files.convert.the_file_is_gone"),
        _ => return None,
    })
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        log::line(&format!("convert: {e}"));
        Fail::Why(reason(e.kind()).unwrap_or(i18n::t("files.convert.the_file_couldnt_be")))
    }
}

impl From<windows::core::Error> for Fail {
    fn from(e: windows::core::Error) -> Self {
        log::line(&format!("convert: {e}"));
        // Trouble with a file keeps its number, wherever in Windows it is told from.
        let code = e.code().0 as u32;
        let of_file = matches!(code >> 16, 0x8007 | 0x8003).then(|| io::Error::from_raw_os_error((code & 0xFFFF) as i32));
        Fail::Why(of_file.and_then(|e| reason(e.kind())).unwrap_or(i18n::t("files.convert.windows_cant_read_this")))
    }
}

pub type Done<T> = Result<T, Fail>;

/// Codecs and Office only say that it did not work. With next to nothing left on the disk, that is why.
fn no_room(free: u64, e: Fail) -> Fail {
    const NOTHING: u64 = 16 << 20;
    match e {
        Fail::Why(_) if free < NOTHING => Fail::Why(i18n::t("files.convert.the_disk_is_full")),
        e => e,
    }
}

/// Unfinished file or folder; deleted unless `finish` is called.
struct Part(PathBuf);

impl Part {
    fn begin(dir: &Path, stem: &str, ending: &str, make: impl Fn(&Path) -> io::Result<()>) -> Done<Self> {
        for n in 1..1000 {
            let p = numbered(dir, stem, n, ending);
            match make(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(io::Error::from(ErrorKind::AlreadyExists).into())
    }

    fn file(dir: &Path, stem: &str, ending: &str) -> Done<Self> {
        Self::begin(dir, stem, &format!(".{ending}.part"), |p| OpenOptions::new().write(true).create_new(true).open(p).map(drop))
    }

    fn folder(dir: &Path, stem: &str) -> Done<Self> {
        Self::begin(dir, stem, ".part", |p| std::fs::create_dir(p))
    }

    /// Why nothing could be written here. To be asked while what was written so far is still there.
    fn why(&self, e: Fail) -> Fail {
        let mut free = u64::MAX;
        if let Err(e) = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(self.0.parent().unwrap_or(&self.0)), Some(&mut free), None, None) } {
            log::line(&format!("convert: free space not known: {e}"));
        }
        no_room(free, e)
    }

    /// Gives the real name; if something exists with that name it is left alone and a number is added.
    fn finish(self, dir: &Path, stem: &str, ending: &str) -> Done<PathBuf> {
        for n in 1..1000 {
            let p = numbered(dir, stem, n, ending);
            if p.exists() {
                continue;
            }
            match unsafe { MoveFileExW(&HSTRING::from(self.0.as_path()), &HSTRING::from(p.as_path()), MOVE_FILE_FLAGS(0)) } {
                Ok(()) => return Ok(p),
                Err(_) if p.exists() => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(io::Error::from(ErrorKind::AlreadyExists).into())
    }
}

/// Writes `n` pages with `write`: a single one becomes a file, several a folder.
fn spread(n: u32, dir: &Path, stem: &str, to: To, stop: &AtomicBool, progress: &dyn Fn(f32), write: impl Fn(u32, &Path) -> Done<()>) -> Done<PathBuf> {
    let ending = to.ending();
    if n == 1 {
        let part = Part::file(dir, stem, ending)?;
        write(0, &part.0).map_err(|e| part.why(e))?;
        return part.finish(dir, stem, &format!(".{ending}"));
    }
    let part = Part::folder(dir, stem)?;
    let digits = n.to_string().len();
    for i in 0..n {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Stopped);
        }
        write(i, &part.0.join(format!("{stem} {:0digits$}.{ending}", i + 1))).map_err(|e| part.why(e))?;
        progress((i + 1) as f32 / n as f32);
    }
    part.finish(dir, stem, "")
}

impl Drop for Part {
    fn drop(&mut self) {
        // If finished, nothing is left under this name.
        let _ = if self.0.is_dir() { std::fs::remove_dir_all(&self.0) } else { std::fs::remove_file(&self.0) };
    }
}

/// "name.png", "name (2).png", …
fn numbered(dir: &Path, stem: &str, n: u32, ending: &str) -> PathBuf {
    dir.join(if n == 1 { format!("{stem}{ending}") } else { format!("{stem} ({n}){ending}") })
}

/// Number of running jobs: waited for on exit so no half file remains.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

static OFFICE: AtomicBool = AtomicBool::new(false);

struct Count;

impl Drop for Count {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Runs the job in the background. The returned flag stops it; a stopped job sends no news.
pub fn start(job: u64, files: Files, to: To, out: Outbox) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    RUNNING.fetch_add(1, Ordering::SeqCst);
    let count = Count;
    let failed = files.paths.len();
    let tell = out.clone();
    let work = move || {
        let _count = count;
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let last = std::cell::Cell::new(0.0f32);
        let progress = |part: f32| {
            if part - last.get() >= 0.01 {
                last.set(part);
                tell.send(News::Converting { job, part });
            }
        };
        let end = catch_unwind(AssertUnwindSafe(|| run(&files, to, &flag, &progress))).unwrap_or_else(|_| Some(broken(failed)));
        if let Some(outcome) = end {
            tell.send(News::Converted { job, outcome });
        }
    };
    if let Err(e) = std::thread::Builder::new().name("converter".into()).spawn(work) {
        log::line(&format!("converter: could not start thread: {e}"));
        out.send(News::Converted { job, outcome: broken(failed) });
    }
    stop
}

fn broken(failed: usize) -> Outcome {
    Outcome { made: Vec::new(), failed, why: i18n::t("files.convert.the_file_couldnt_be") }
}

/// Briefly waits for stopped jobs to delete their half files.
pub fn wait() {
    // An Office opened hidden takes longer to close.
    let turns = if OFFICE.load(Ordering::SeqCst) { 250 } else { 75 };
    for _ in 0..turns {
        if RUNNING.load(Ordering::SeqCst) == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Converts files one by one; if one fails the others go on. None if stopped.
fn run(files: &Files, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Option<Outcome> {
    // Images are gathered into one PDF; every other file stands on its own.
    let together = files.kind == Kind::Picture && to == To::Pdf;
    let jobs: Vec<&[PathBuf]> = if together { vec![&files.paths] } else { files.paths.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        let done = if stop.load(Ordering::Relaxed) { Err(Fail::Stopped) } else { make(job, files.kind, to, stop, &part) };
        match done {
            Ok(p) => out.made.push(p),
            Err(Fail::Stopped) => return None,
            Err(Fail::Why(why)) => {
                if out.failed == 0 {
                    out.why = why;
                }
                out.failed += job.len();
            }
        }
        part(1.0);
    }
    Some(out)
}

fn make(job: &[PathBuf], kind: Kind, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<PathBuf> {
    let from = &job[0];
    // If the original is gone say so instead of "cannot read".
    std::fs::metadata(from)?;
    let dir = from.parent().unwrap_or(Path::new("."));
    let stem = from.file_stem().unwrap_or_default().to_string_lossy();
    match kind {
        Kind::Pdf => return pages(from, dir, &stem, to, stop, progress),
        Kind::Picture if to != To::Pdf => return pictures::convert(from, dir, &stem, to, stop, progress),
        _ => {}
    }
    let ending = to.ending();
    let part = Part::file(dir, &stem, ending)?;
    match kind {
        _ if kind.needs_office() => {
            OFFICE.store(true, Ordering::SeqCst);
            let temp = Part::folder(&std::env::temp_dir(), "winperch-document")?;
            let made = office::make(from, kind, &temp.0, stop).map_err(|e| temp.why(e));
            OFFICE.store(false, Ordering::SeqCst);
            std::fs::copy(made?, &part.0)?;
        }
        Kind::Picture => pictures::album(job, &part.0, stop, progress)?,
        _ => media(from, &part.0, to, stop, progress).map_err(|e| part.why(e))?,
    }
    part.finish(dir, &stem, &format!(".{ending}"))
}

/// Turns every page of the PDF into an image.
fn pages(from: &Path, dir: &Path, stem: &str, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<PathBuf> {
    /// About 200 dpi.
    const SHARP: f32 = 200.0 / 96.0;
    const MOST: f32 = 8000.0;
    const WRONG_PASSWORD: u32 = 0x8007052B;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let doc = match PdfDocument::LoadFromFileAsync(&file)?.join() {
        Ok(d) => d,
        Err(e) if e.code().0 as u32 == WRONG_PASSWORD => return Err(Fail::Why(i18n::t("files.convert.this_pdf_has_a"))),
        Err(e) => return Err(e.into()),
    };
    let write = |i: u32, into: &Path| -> Done<()> {
        let page = doc.GetPage(i)?;
        let size = page.Size()?;
        let k = SHARP.min(MOST / size.Width.max(size.Height).max(1.0));
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((size.Width * k).round().max(1.0) as u32)?;
        options.SetDestinationHeight((size.Height * k).round().max(1.0) as u32)?;
        let encoder: GUID = if to == To::Png { CLSID_WICPngEncoder } else { CLSID_WICJpegEncoder };
        options.SetBitmapEncoderId(encoder)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let mut bytes = vec![0; reader.LoadAsync(stream.Size()? as u32)?.join()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(std::fs::write(into, bytes)?)
    };
    spread(doc.PageCount()?, dir, stem, to, stop, progress, write)
}

/// Size of the 720-line video: aspect kept, small videos not enlarged, even sides.
fn small_size(w: u32, h: u32) -> (u32, u32) {
    let k = (720.0 / w.min(h).max(1) as f64).min(1.0);
    let even = |v: u32| ((v as f64 * k / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

fn media_profile(source: &StorageFile, to: To) -> windows::core::Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        To::Small => {
            let made = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p)?;
            let (own, new) = (MediaEncodingProfile::CreateFromFileAsync(source)?.join()?.Video()?, made.Video()?);
            let (w, h) = (own.Width()?, own.Height()?);
            if w > 0 && h > 0 {
                let (x, y) = small_size(w, h);
                new.SetWidth(x)?;
                new.SetHeight(y)?;
                // As much data per pixel as the original: the smaller video really takes less space.
                let rate = own.Bitrate()? as f64 * (x as f64 * y as f64) / (w as f64 * h as f64);
                if rate >= 1.0 {
                    new.SetBitrate((rate as u32).min(new.Bitrate()?))?;
                }
            }
            Ok(made)
        }
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}

/// Writes audio and video with Windows' own transcoder.
fn media(from: &Path, into: &Path, to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Done<()> {
    enum Word {
        Part(f64),
        Over(AsyncStatus),
    }
    let open = |p: &Path| StorageFile::GetFileFromPathAsync(&HSTRING::from(p))?.join();
    let (source, made) = (open(from)?, open(into)?);
    let ready = MediaTranscoder::new()?.PrepareFileTranscodeAsync(&source, &made, &media_profile(&source, to)?)?.join()?;
    if !ready.CanTranscode()? {
        return Err(Fail::Why(match ready.FailureReason()? {
            TranscodeFailureReason::CodecNotFound => i18n::t("files.convert.windows_doesnt_know_this"),
            TranscodeFailureReason::InvalidProfile => i18n::t("files.convert.this_file_cant_become"),
            _ => i18n::t("files.convert.the_file_couldnt_be"),
        }));
    }
    let job = ready.TranscodeAsync()?;
    let (say, hear) = channel();
    let over = say.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
        let _ = say.send(Word::Part(p));
        Ok(())
    }))?;
    job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
        let _ = over.send(Word::Over(s));
        Ok(())
    }))?;
    let mut stopping = false;
    loop {
        match hear.recv_timeout(Duration::from_millis(100)) {
            Ok(Word::Part(p)) => progress((p / 100.0).clamp(0.0, 1.0) as f32),
            Ok(Word::Over(AsyncStatus::Completed)) => return Ok(()),
            Ok(Word::Over(_)) if stopping => return Err(Fail::Stopped),
            Ok(Word::Over(_)) | Err(RecvTimeoutError::Disconnected) => {
                job.GetResults()?;
                return Err(Fail::Why(i18n::t("files.convert.the_file_couldnt_be")));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};

    /// A folder for one test, gone with it.
    pub struct Desk(pub PathBuf);

    impl Desk {
        pub fn new(name: &str) -> Self {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let dir = std::env::temp_dir().join(format!("winperch-{name}-{}", std::process::id()));
            // Leftovers of an old process with the same number must not get mixed in.
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        pub fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            std::fs::write(self.0.join(name), bytes).unwrap();
            self.0.join(name)
        }
        fn names(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| name_of(&e.unwrap().path())).collect();
            all.sort();
            all
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            // Windows' transcoder may keep the source open for another quarter second.
            for _ in 0..40 {
                if std::fs::remove_dir_all(&self.0).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }

    pub fn go(paths: &[&Path], to: To) -> Outcome {
        run(&pick(paths.iter().map(|p| p.to_path_buf()).collect()).unwrap(), to, &AtomicBool::new(false), &|_| {}).unwrap()
    }

    pub fn bmp(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"BM".to_vec();
        for v in [54 + w * h * 4, 0, 54, 40, w, h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        b.extend((0..w * h).flat_map(|i| [20, 30, (i % w * 255 / w) as u8, 255]));
        b
    }

    fn wav() -> Vec<u8> {
        let data: Vec<u8> = (0..44_100u32).flat_map(|i| (((i as f64 * 0.06).sin() * 8000.0) as i16).to_le_bytes()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        for v in [16u32, 1 | 1 << 16, 44_100, 88_200, 2 | 16 << 16] {
            b.extend(v.to_le_bytes());
        }
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    /// Size and top-left pixel (blue, green, red, alpha).
    pub fn look(p: &Path) -> ((u32, u32), [u8; 4]) {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let f = wic.CreateDecoderFromFilename(&HSTRING::from(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap().GetFrame(0).unwrap();
            let (mut w, mut h) = (0, 0);
            f.GetSize(&mut w, &mut h).unwrap();
            let c = wic.CreateFormatConverter().unwrap();
            c.Initialize(&f, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let mut px = [0; 4];
            c.CopyPixels(&WICRect { X: 0, Y: 0, Width: 1, Height: 1 }, 4, &mut px).unwrap();
            ((w, h), px)
        }
    }

    #[test]
    fn trouble_with_a_file_is_told_as_it_is() {
        let why = |code: u32| match Fail::from(windows::core::Error::from_hresult(windows::core::HRESULT(code as i32))) {
            Fail::Why(w) => w,
            Fail::Stopped => "",
        };
        for (said, codes) in [
            (i18n::t("files.convert.the_disk_is_full"), &[0x8007_0070, 0x8007_0027, 0x8003_0070][..]),
            (i18n::t("files.convert.this_folder_cant_be"), &[0x8007_0005, 0x8003_0005, 0x8007_0013]),
            (i18n::t("files.convert.the_file_is_gone"), &[0x8007_0002, 0x8007_0003]),
            // A picture in a format it does not know, and one that is damaged.
            (i18n::t("files.convert.windows_cant_read_this"), &[0x8898_2F50, 0x8898_2F60, 0x8000_4005]),
        ] {
            codes.iter().for_each(|c| assert_eq!(why(*c), said, "{c:x}"));
        }
        // The codecs for PNG, JPG and TIFF have a number of their own for a full disk, the same as for other trouble.
        let (told, full) = (|| Fail::Why("codec"), Fail::Why(i18n::t("files.convert.the_disk_is_full")));
        assert_eq!((no_room(60_000, told()), no_room(1 << 30, told()), no_room(0, Fail::Stopped)), (full, told(), Fail::Stopped));
        // A disk that says nothing about its space is not full.
        assert_eq!(Part(PathBuf::from("Q:\\gone\\x")).why(told()), told());
    }

    #[test]
    fn drops_are_sorted_by_kind_and_own_format_is_not_offered() {
        let files = |v: &[&str]| pick(v.iter().map(PathBuf::from).collect());
        assert!(files(&["a.exe", "klasör"]).is_none());
        let mut d = files(&["rapor.DOCX", "x.xlsx"]).unwrap();
        assert_eq!((d.kind, d.skipped), (Kind::Document, 1));
        (d.lacks_office, d.paths) = (false, vec!["rapor.docx".into()]);
        assert_eq!(d.offers(), [To::Pdf]);
        d.lacks_office = true;
        assert!(d.offers().is_empty());
        let f = files(&["x.zip", "a.PNG", "b.mp3", "c.jpeg"]).unwrap();
        assert_eq!((f.kind, f.paths.len(), f.skipped), (Kind::Picture, 2, 2));
        assert_eq!(f.offers().len(), 5);
        assert!(!files(&["a.jpeg"]).unwrap().offers().contains(&To::Jpg));
        let film = files(&["a.mp4"]).unwrap().offers();
        assert!(!film.contains(&To::Mp4) && film.contains(&To::Small));
        assert_eq!((small_size(1920, 1080), small_size(1080, 1920), small_size(641, 361).0 % 2), ((1280, 720), (720, 1280), 0));
    }

    #[test]
    fn pictures_become_every_format_and_a_pdf_turns_back() {
        let d = Desk::new("resim");
        let (a, b) = (d.put("tatil.bmp", &bmp(301, 200)), d.put("ev.bmp", &bmp(120, 240)));
        for to in [To::Png, To::Jpg, To::Tiff] {
            let o = go(&[&a], to);
            assert_eq!(o.failed, 0, "{to:?} {}", o.why);
            let (size, [b, g, r, alpha]) = look(&o.made[0]);
            assert!(size == (301, 200) && b.abs_diff(20) < 6 && g.abs_diff(30) < 6 && r < 8 && alpha == 255, "{to:?} {b} {g} {r} {alpha}");
        }
        // An existing file is not overwritten.
        assert_eq!(name_of(&go(&[&a], To::Png).made[0]), "tatil (2).png");
        let pdf = go(&[&a, &b], To::Pdf).made[0].clone();
        let folder = go(&[&pdf], To::Png).made[0].clone();
        let mut pages: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
        pages.sort();
        let sizes: Vec<_> = pages.iter().map(|p| look(p).0).collect();
        assert_eq!((name_of(&folder), name_of(&pages[0])), ("tatil".into(), "tatil 1.png".into()));
        assert!(sizes.len() == 2 && sizes[0].0 > sizes[0].1 && sizes[1].0 < sizes[1].1 && sizes[0].0 > 2000, "{sizes:?}");
        assert_eq!(d.names(), ["ev.bmp", "tatil", "tatil (2).png", "tatil.bmp", "tatil.jpg", "tatil.pdf", "tatil.png", "tatil.tiff"]);
    }

    #[test]
    fn sounds_become_every_format_and_a_bad_file_leaves_nothing() {
        let d = Desk::new("ses");
        let a = d.put("nota.wav", &wav());
        for to in [To::Mp3, To::M4a, To::Flac] {
            let o = go(&[&a], to);
            assert!(o.failed == 0 && std::fs::metadata(&o.made[0]).unwrap().len() > 1000, "{to:?} {}", o.why);
        }
        let (bad, gone) = (d.put("bozuk.mp3", b"ses yok"), d.0.join("yok.mp3"));
        let o = go(&[&bad, &gone, &a.with_extension("mp3")], To::Wav);
        assert!(o.failed == 2 && o.made.len() == 1 && !o.why.is_empty());
        let bad = d.put("bozuk.png", b"resim yok");
        assert_eq!(go(&[&bad], To::Jpg).failed, 1);
        assert_eq!(d.names(), ["bozuk.mp3", "bozuk.png", "nota (2).wav", "nota.flac", "nota.m4a", "nota.mp3", "nota.wav"]);
    }

    /// With a real video: `WINPERCH_VIDEO=path cargo test film -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a video file"]
    fn film_becomes_every_format_and_stops_cleanly() {
        let d = Desk::new("film");
        let a = d.put("film.mp4", &std::fs::read(std::env::var("WINPERCH_VIDEO").unwrap()).unwrap());
        for to in [To::Small, To::Mp4, To::Mp3, To::M4a, To::Wav] {
            let t = std::time::Instant::now();
            let o = go(&[&a], to);
            println!("{to:?}: {:?}, {:?}, {} {}", t.elapsed(), o.made.first().map(|p| std::fs::metadata(p).unwrap().len()), o.failed, o.why);
            o.made.iter().for_each(|p| std::fs::remove_file(p).unwrap());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let later = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            later.store(true, Ordering::Relaxed);
        });
        assert!(run(&pick(vec![a]).unwrap(), To::Small, &stop, &|_| {}).is_none());
        assert_eq!(d.names(), ["film.mp4"]);
    }
}
