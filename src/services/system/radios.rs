//! Wi-Fi and Bluetooth switches, and the Wi-Fi network this computer is on.

use crate::service::{News, Outbox, spawn};
use std::sync::mpsc::{Receiver, Sender};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler};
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
    if wifi.is_some() {
        // It joins and leaves networks without its switch being touched.
        let t = tx.clone();
        NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| { let _ = t.send(Cmd::Read); Ok(()) }))?;
    }
    let is_on = |r: Option<&Radio>| r.and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    let flip = |r: Option<&Radio>| -> Result<()> {
        let Some(r) = r else { return Ok(()) };
        let to = if r.State()? == RadioState::On { RadioState::Off } else { RadioState::On };
        r.SetStateAsync(to)?.join().map(drop)
    };
    loop {
        let network = wifi.and_then(|_| network());
        out.send(News::Radios { wifi: is_on(wifi), network, bluetooth: is_on(bluetooth) });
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

/// Name of the Wi-Fi network this computer is on, whether or not the internet comes through it.
fn network() -> Option<String> {
    let all = NetworkInformation::GetConnectionProfiles().ok()?;
    let joined = |l: NetworkConnectivityLevel| l != NetworkConnectivityLevel::None;
    let on = all.into_iter().find(|p| p.IsWlanConnectionProfile().unwrap_or(false) && p.GetNetworkConnectivityLevel().is_ok_and(joined))?;
    on.ProfileName().ok().map(|n| n.to_string_lossy()).filter(|n| !n.is_empty())
}
