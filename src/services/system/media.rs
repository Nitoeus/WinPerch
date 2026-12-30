//! Music/video playing in Windows (GSMTC). Works with events, does not poll.

use crate::image::{self, Pixels};
use crate::packed;
use crate::service::{News, Outbox, spawn};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::Result;

#[derive(Clone)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_seek: bool,
    pub cover: Option<Arc<Pixels>>,
    pub accent: Option<[f32; 3]>,
    /// The cover's colours to stand behind the page, for a dark and a light theme.
    pub haze: Option<[Arc<Pixels>; 2]>,
    /// Seconds; position at the moment `stamp` (FILETIME, 100 ns).
    position: f64,
    pub duration: f64,
    stamp: i64,
}

impl Media {
    pub fn position(&self) -> f64 {
        self.position_at(now())
    }

    fn position_at(&self, now: i64) -> f64 {
        let moved = if self.playing && self.stamp > 0 { (now - self.stamp).max(0) as f64 / 1e7 } else { 0.0 };
        (self.position + moved).min(self.duration.max(0.0))
    }

    pub fn progress(&self) -> f32 {
        if self.duration > 0.0 { (self.position() / self.duration) as f32 } else { 0.0 }
    }

    /// While dragging, the indicator must not jump back until the player responds.
    pub fn assume_position(&mut self, seconds: f64) {
        self.position = seconds;
        self.stamp = now();
    }
}

#[cfg(test)]
pub fn sample(title: &str, artist: &str, cover: Arc<Pixels>) -> Media {
    Media { title: title.into(), artist: artist.into(), playing: true, can_seek: true, accent: image::accent(&cover), haze: Some(hazes(&cover)), cover: Some(cover), position: 83.0, duration: 214.0, stamp: 0 }
}

fn hazes(cover: &Pixels) -> [Arc<Pixels>; 2] {
    [false, true].map(|light| image::haze(cover, light))
}

fn now() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}

pub enum Cmd {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    /// Switched to another player.
    Session,
    /// Track info or cover changed.
    Track,
    /// Play/pause or position changed.
    State,
}

pub fn start(out: Outbox, tx: Sender<Cmd>, rx: Receiver<Cmd>) {
    spawn("media", move || run(&out, &tx, &rx));
}

type Session = GlobalSystemMediaTransportControlsSession;

fn run(out: &Outbox, tx: &Sender<Cmd>, rx: &Receiver<Cmd>) -> Result<()> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
    let t = tx.clone();
    let manager_token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Cmd::Session);
        Ok(())
    }))?;
    let mut hooked = Hooked::new(manager.GetCurrentSession().ok(), tx);
    let mut track = None;
    let (mut new_track, mut new_state) = (true, true);
    loop {
        if new_track {
            track = hooked.session.as_ref().and_then(|s| read_track(s).ok());
        }
        if new_track || new_state {
            out.send(News::Media(hooked.session.as_ref().zip(track.as_ref()).and_then(|(s, t)| read_state(s, t).ok())));
        }
        (new_track, new_state) = (false, false);
        // Players send events in batches; gather them all in one update.
        let Ok(first) = rx.recv() else { break };
        if matches!(first, Cmd::Session | Cmd::Track | Cmd::State) {
            std::thread::sleep(Duration::from_millis(40));
        }
        for cmd in std::iter::once(first).chain(rx.try_iter()) {
            let s = hooked.session.as_ref();
            // The player may have closed right then; a command error does not bring the service down.
            match cmd {
                Cmd::Toggle => drop(s.map(|s| s.TryTogglePlayPauseAsync())),
                Cmd::Next => drop(s.map(|s| s.TrySkipNextAsync())),
                Cmd::Previous => drop(s.map(|s| s.TrySkipPreviousAsync())),
                Cmd::Seek(sec) => drop(s.map(|s| s.TryChangePlaybackPositionAsync((sec * 1e7) as i64))),
                Cmd::Track => new_track = true,
                Cmd::State => new_state = true,
                Cmd::Session => {
                    hooked = Hooked::new(manager.GetCurrentSession().ok(), tx);
                    new_track = true;
                }
            }
        }
    }
    manager.RemoveCurrentSessionChanged(manager_token)
}

/// Session and event registrations; dropped registrations are removed.
struct Hooked {
    session: Option<Session>,
    tokens: [Option<i64>; 3],
}

impl Hooked {
    fn new(session: Option<Session>, tx: &Sender<Cmd>) -> Self {
        let mut tokens = [None; 3];
        if let Some(s) = &session {
            let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
            tokens[0] = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Cmd::Track); Ok(()) })).ok();
            tokens[1] = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Cmd::State); Ok(()) })).ok();
            tokens[2] = s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = c.send(Cmd::State); Ok(()) })).ok();
        }
        Self { session, tokens }
    }
}

impl Drop for Hooked {
    fn drop(&mut self) {
        let Some(s) = &self.session else { return };
        let [a, b, c] = self.tokens;
        a.map(|t| s.RemoveMediaPropertiesChanged(t));
        b.map(|t| s.RemovePlaybackInfoChanged(t));
        c.map(|t| s.RemoveTimelinePropertiesChanged(t));
    }
}

struct Track {
    title: String,
    artist: String,
    cover: Option<Arc<Pixels>>,
    accent: Option<[f32; 3]>,
    haze: Option<[Arc<Pixels>; 2]>,
}

fn read_track(s: &Session) -> Result<Track> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let cover = read_cover(&p).ok();
    Ok(Track { title: p.Title()?.to_string_lossy(), artist: p.Artist()?.to_string_lossy(), accent: cover.as_ref().and_then(|c| image::accent(c)), haze: cover.as_ref().map(|c| hazes(c)), cover })
}

fn read_cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Arc<Pixels>> {
    let stream = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?.min(16 << 20) as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let got = reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; got as usize];
    reader.ReadBytes(&mut bytes)?;
    packed::decode_square(&bytes, 176)
}

fn read_state(s: &Session, t: &Track) -> Result<Media> {
    let info = s.GetPlaybackInfo()?;
    let line = s.GetTimelineProperties()?;
    let seconds = |t: windows_time::TimeSpan| t.duration as f64 / 1e7;
    let begin = seconds(line.StartTime()?);
    Ok(Media {
        title: t.title.clone(),
        artist: t.artist.clone(),
        cover: t.cover.clone(),
        accent: t.accent,
        haze: t.haze.clone(),
        playing: info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
        can_seek: info.Controls()?.IsPlaybackPositionEnabled()?,
        position: seconds(line.Position()?) - begin,
        duration: seconds(line.EndTime()?) - begin,
        stamp: line.LastUpdatedTime()?.universal_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_runs_only_while_playing_and_stops_at_the_end() {
        let mut m = Media { title: String::new(), artist: String::new(), playing: true, can_seek: true, cover: None, accent: None, haze: None, position: 10.0, duration: 60.0, stamp: 1_000 };
        assert_eq!(m.position_at(1_000 + 50_000_000), 15.0);
        assert_eq!(m.position_at(i64::MAX), 60.0);
        m.playing = false;
        assert_eq!(m.position_at(i64::MAX), 10.0);
    }
}
