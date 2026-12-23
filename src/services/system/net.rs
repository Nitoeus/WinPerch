//! Type of the network connection; reports when it changes.

use crate::service::{News, Outbox, spawn};
use std::sync::mpsc::channel;
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};

#[derive(Clone, Copy, PartialEq)]
pub enum Net {
    Offline,
    Wired,
    Wifi,
}

pub fn start(out: Outbox) {
    spawn("network", move || {
        let (tx, rx) = channel();
        let token = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = tx.send(());
            Ok(())
        }))?;
        loop {
            let net = match NetworkInformation::GetInternetConnectionProfile() {
                Ok(p) if p.IsWlanConnectionProfile().unwrap_or(false) => Net::Wifi,
                Ok(_) => Net::Wired,
                Err(_) => Net::Offline,
            };
            if !out.send(News::Net(net)) || rx.recv().is_err() {
                NetworkInformation::RemoveNetworkStatusChanged(token)?;
                return Ok(());
            }
        }
    });
}
