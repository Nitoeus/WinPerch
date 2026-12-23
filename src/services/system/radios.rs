//! Wi-Fi and Bluetooth switches.

use crate::service::{News, Outbox, spawn};
use std::sync::mpsc::{Receiver, Sender};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::core::Result;

pub enum Cmd {
    Wifi,
    Bluetooth,
    Read,
}

pub fn start(out: Outbox, tx: Sender<Cmd>, rx: Receiver<Cmd>) {
    spawn("radios", move || run(&out, &tx, &rx));
}

fn run(out: &Outbox, tx: &Sender<Cmd>, rx: &Receiver<Cmd>) -> Result<()> {
    Radio::RequestAccessAsync()?.join()?;
    let all: Vec<Radio> = Radio::GetRadiosAsync()?.join()?.into_iter().collect();
    let find = |kind| all.iter().find(|r| r.Kind().is_ok_and(|k| k == kind));
    let (wifi, bluetooth) = (find(RadioKind::WiFi), find(RadioKind::Bluetooth));
    for r in [wifi, bluetooth].into_iter().flatten() {
        let t = tx.clone();
        r.StateChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Cmd::Read); Ok(()) }))?;
    }
    let is_on = |r: Option<&Radio>| r.and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    let flip = |r: Option<&Radio>| -> Result<()> {
        let Some(r) = r else { return Ok(()) };
        let to = if r.State()? == RadioState::On { RadioState::Off } else { RadioState::On };
        r.SetStateAsync(to)?.join().map(drop)
    };
    loop {
        out.send(News::Radios { wifi: is_on(wifi), bluetooth: is_on(bluetooth) });
        let done = match rx.recv() {
            Ok(Cmd::Wifi) => flip(wifi),
            Ok(Cmd::Bluetooth) => flip(bluetooth),
            Ok(Cmd::Read) => Ok(()),
            Err(_) => return Ok(()),
        };
        if let Err(e) = done {
            crate::log::line(&format!("radios: could not change: {e}"));
        }
    }
}
