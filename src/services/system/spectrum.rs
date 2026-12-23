//! Listens to what the speaker plays, for the bars on the dock and the perch. The sound is only measured, never kept, and the
//! microphone is not touched.
//!
//! While nothing plays only the device's own meter is looked at: an open stream would keep the computer awake.

use crate::bands::{Analyser, BANDS, Levels};
use crate::service::{News, Outbox, spawn};
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::Result;

/// Between two looks at the meter, and between two pictures while something plays.
const LOOK: Duration = Duration::from_millis(300);
const FRAME: Duration = Duration::from_millis(16);
/// After this long without sound the stream is closed.
const QUIET: Duration = Duration::from_secs(2);
const HEARD: f32 = 0.0005;

const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;

/// Windows that show the sound right now.
static EARS: Mutex<Vec<Outbox>> = Mutex::new(Vec::new());
static CHANGED: Condvar = Condvar::new();
static STARTED: Once = Once::new();

fn ears() -> MutexGuard<'static, Vec<Outbox>> {
    EARS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Turns the news about the sound on or off for one window. While no window wants it nothing is measured.
pub fn want(out: &Outbox, on: bool) {
    let mut all = ears();
    let had = all.iter().any(|o| o.hwnd == out.hwnd);
    if had == on {
        return;
    }
    if on {
        all.push(out.clone());
        STARTED.call_once(|| spawn("spectrum", run));
    } else {
        all.retain(|o| o.hwnd != out.hwnd);
        out.send(News::Spectrum([0.0; BANDS]));
    }
    CHANGED.notify_all();
}

/// False if nobody listens any more.
fn tell(levels: Levels) -> bool {
    let mut all = ears();
    all.retain(|o| o.send(News::Spectrum(levels)));
    !all.is_empty()
}

fn run() -> Result<()> {
    let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    loop {
        drop(CHANGED.wait_while(ears(), |all| all.is_empty()).unwrap_or_else(PoisonError::into_inner));
        // Asked every time: the user may have moved the sound to another device, or there may be none.
        if let Ok(device) = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }
            && peak(&device).is_ok_and(|p| p > HEARD)
        {
            let done = listen(&device);
            tell([0.0; BANDS]);
            done?;
        }
        std::thread::sleep(LOOK);
    }
}
fn peak(device: &IMMDevice) -> Result<f32> {
    unsafe { device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)?.GetPeakValue() }
}

/// Sends levels until it has been quiet for a while or nobody listens.
fn listen(device: &IMMDevice) -> Result<()> {
    let tap = Tap::open(device)?;
    let mut bands = Analyser::new(tap.rate);
    let (mut last, mut heard, mut new) = (Instant::now(), Instant::now(), Vec::new());
    loop {
        std::thread::sleep(FRAME);
        if heard.elapsed() > QUIET {
            return Ok(());
        }
        new.clear();
        tap.read(&mut new)?;
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        if new.iter().any(|s| s.abs() > HEARD) {
            heard = last;
        } else if new.is_empty() && heard.elapsed() > Duration::from_millis(100) {
            // Windows sends nothing while no program plays.
            new.resize((dt * tap.rate as f32) as usize, 0.0);
        }
        bands.hear(&new);
        let levels: Levels = bands.levels(dt);
        if !tell(levels) {
            return Ok(());
        }
    }
}

/// Open stream of what a device plays.
struct Tap {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    rate: u32,
    channels: usize,
}

impl Tap {
    fn open(device: &IMMDevice) -> Result<Self> {
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let f = *format;
            // Windows mixes in 32-bit floats; anything else is not read wrongly but reported.
            let known = f.wBitsPerSample == 32 && matches!(f.wFormatTag, FLOAT | EXTENSIBLE) && f.nChannels > 0;
            let opened = if known { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, format, None) } else { Err(E_NOTIMPL.into()) };
            CoTaskMemFree(Some(format as _));
            opened?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, rate: f.nSamplesPerSec, channels: f.nChannels as usize })
        }
    }

    /// Adds what has played since the last call, all channels mixed into one.
    fn read(&self, to: &mut Vec<f32>) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let n = frames as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    to.resize(to.len() + n, 0.0);
                } else {
                    let all = std::slice::from_raw_parts(data as *const f32, n * self.channels);
                    to.extend(all.chunks_exact(self.channels).map(|c| c.iter().sum::<f32>() / self.channels as f32));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
            Ok(())
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// Needs a speaker. Plays nothing itself: with sound on the computer it also shows how often levels come.
    #[test]
    #[ignore]
    fn listens_only_while_turned_on() {
        let ((tx, news), (tx2, second)) = (channel(), channel());
        let (one, two) = (Outbox { tx, hwnd: 0 }, Outbox { tx: tx2, hwnd: 1 });
        want(&two, false);
        assert!(news.try_recv().is_err() && second.try_recv().is_err());
        want(&two, true);
        want(&two, false);
        assert!(second.try_iter().last().is_some_and(|n| matches!(n, News::Spectrum(l) if l == [0.0; BANDS])));
        want(&one, true);
        want(&one, true);
        assert_eq!(ears().len(), 1);
        std::thread::sleep(Duration::from_secs(3));
        want(&one, false);
        std::thread::sleep(Duration::from_millis(400));
        let all: Vec<Levels> = news.try_iter().filter_map(|n| if let News::Spectrum(l) = n { Some(l) } else { None }).collect();
        println!("{} levels in 3 s, highest {:.2}", all.len(), all.iter().flatten().copied().fold(0.0, f32::max));
        // Whatever was shown last, the bars are down when it stops.
        assert!(all.last().is_none_or(|l| *l == [0.0; BANDS]));
        std::thread::sleep(Duration::from_millis(300));
        assert!(news.try_recv().is_err());
    }

    /// The stream can be opened and read even while nothing plays.
    #[test]
    #[ignore]
    fn the_speaker_can_be_tapped() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.unwrap();
        let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.unwrap();
        println!("meter {:.4}", peak(&device).unwrap());
        let tap = Tap::open(&device).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let mut heard = Vec::new();
        tap.read(&mut heard).unwrap();
        println!("{} Hz, {} channels, {} samples", tap.rate, tap.channels, heard.len());
        assert!(tap.rate >= 8_000 && heard.iter().all(|s| s.is_finite()));
    }
}
