//! Type of the network connection; reports when it changes.

use crate::service::{News, Outbox, spawn};
use std::sync::mpsc::channel;
use windows::Networking::Connectivity::{ConnectionProfile, NetworkInformation, NetworkStatusChangedEventHandler};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Net {
    Offline,
    Wired,
    Wifi,
    /// Mobile data.
    Mobile,
    /// Everything goes through a VPN, whatever carries it.
    Vpn,
}

impl Net {
    fn of(p: &ConnectionProfile) -> Self {
        let adapter = p.NetworkAdapter().and_then(|a| a.IanaInterfaceType()).unwrap_or(0);
        Self::kind(p.IsWlanConnectionProfile().unwrap_or(false), p.IsWwanConnectionProfile().unwrap_or(false), adapter)
    }

    /// `adapter`: its number on the list of the IANA.
    fn kind(wifi: bool, mobile: bool, adapter: u32) -> Self {
        match adapter {
            _ if wifi => Net::Wifi,
            _ if mobile => Net::Mobile,
            // Dialled (PPP), virtual (WireGuard, OpenVPN) and tunnel (IKEv2) adapters.
            23 | 53 | 131 => Net::Vpn,
            _ => Net::Wired,
        }
    }
}

pub fn start(out: Outbox) {
    spawn("network", move || {
        let (tx, rx) = channel();
        let token = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = tx.send(());
            Ok(())
        }))?;
        loop {
            let net = NetworkInformation::GetInternetConnectionProfile().map_or(Net::Offline, |p| Net::of(&p));
            if !out.send(News::Net(net)) || rx.recv().is_err() {
                NetworkInformation::RemoveNetworkStatusChanged(token)?;
                return Ok(());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vpn_and_mobile_data_are_not_a_cable() {
        assert_eq!([(true, false, 71), (false, true, 243), (false, false, 6)].map(|(w, m, a)| Net::kind(w, m, a)), [Net::Wifi, Net::Mobile, Net::Wired]);
        assert!([23, 53, 131].iter().all(|a| Net::kind(false, false, *a) == Net::Vpn));
        // An adapter that says nothing about itself.
        assert_eq!(Net::kind(false, false, 0), Net::Wired);
    }
}
