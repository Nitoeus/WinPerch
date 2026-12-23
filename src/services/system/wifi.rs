//! The dock's network panel: connection name and nearby Wi-Fi networks. Runs only while the panel is open.

use crate::service::{News, Outbox, spawn};
use crate::{log, sys};
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::core::{GUID, HSTRING, PCWSTR};

const LOOK: Duration = Duration::from_secs(2);
const SCAN: Duration = Duration::from_secs(15);
/// If connecting does not finish within this time the "connecting" text goes away.
const PATIENCE: Duration = Duration::from_secs(20);

pub enum Cmd {
    Show(bool),
    /// Disconnects if connected, connects if saved; opens the Windows list if a password is needed.
    Press(String),
}

#[derive(Clone, Default, PartialEq)]
pub struct State {
    /// Name of the connection to the internet.
    pub name: Option<String>,
    /// On Windows 11 the network list needs location permission.
    pub denied: bool,
    pub all: Vec<Network>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Network {
    pub ssid: String,
    /// 0..100
    pub signal: u32,
    pub locked: bool,
    pub on: bool,
    pub joining: bool,
    /// Name saved in Windows; empty if never connected.
    profile: String,
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("network panel", move || {
        loop {
            match rx.recv() {
                Ok(Cmd::Show(true)) => watch(&out, &rx),
                Ok(_) => {}
                Err(_) => return Ok(()),
            }
        }
    });
}

/// Until the panel closes.
fn watch(out: &Outbox, rx: &Receiver<Cmd>) {
    let card = Card::open();
    let mut last = None;
    let mut scanned: Option<Instant> = None;
    let mut joining: Option<(String, Instant)> = None;
    loop {
        if let Some(c) = card.as_ref().filter(|_| scanned.is_none_or(|t| t.elapsed() > SCAN)) {
            c.scan();
            scanned = Some(Instant::now());
        }
        let mut now = State { name: name(), ..Default::default() };
        if let Some(c) = &card {
            match c.networks() {
                Ok(all) => now.all = all,
                Err(code) => now.denied = code == ERROR_ACCESS_DENIED.0,
            }
        }
        if joining.as_ref().is_some_and(|(s, t)| t.elapsed() > PATIENCE || now.all.iter().any(|n| n.on && n.ssid == *s)) {
            joining = None;
        }
        now.all.iter_mut().for_each(|n| n.joining = joining.as_ref().is_some_and(|(s, _)| *s == n.ssid));
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            out.send(News::Wifi(now));
        }
        match rx.recv_timeout(LOOK) {
            Ok(Cmd::Press(ssid)) => {
                let found = last.iter().flat_map(|s| &s.all).find(|n| n.ssid == ssid);
                let (Some(c), Some(n)) = (&card, found) else { continue };
                if n.on {
                    c.leave();
                } else if n.profile.is_empty() {
                    sys::open("ms-availablenetworks:".into(), false);
                } else if c.join(&n.profile) {
                    joining = Some((ssid, Instant::now()));
                }
            }
            Ok(Cmd::Show(false)) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Cmd::Show(true)) => last = None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn name() -> Option<String> {
    let name = NetworkInformation::GetInternetConnectionProfile().ok()?.ProfileName().ok()?.to_string_lossy();
    Some(name).filter(|n| !n.is_empty())
}

/// Gateway to the Wi-Fi card and the Windows wireless service.
struct Card {
    service: HANDLE,
    id: GUID,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.service, None) };
    }
}

impl Card {
    /// None if there is no card or the service is off.
    fn open() -> Option<Self> {
        unsafe {
            let (mut version, mut service) = (0, HANDLE::default());
            if WlanOpenHandle(2, None, &mut version, &mut service) != 0 {
                return None;
            }
            let mut card = Self { service, id: GUID::zeroed() };
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(service, None, &mut list) != 0 || list.is_null() {
                return None;
            }
            let found = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list as _);
            card.id = found?;
            Some(card)
        }
    }

    fn scan(&self) {
        unsafe { WlanScan(self.service, &self.id, None, None, None) };
    }

    fn networks(&self) -> Result<Vec<Network>, u32> {
        unsafe {
            let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = null_mut();
            let code = WlanGetAvailableNetworkList(self.service, &self.id, 0, None, &mut list);
            if code != 0 || list.is_null() {
                return Err(code);
            }
            // The list follows the heading and takes room for its count.
            let first = &raw const (*list).Network as *const WLAN_AVAILABLE_NETWORK;
            let raw = std::slice::from_raw_parts(first, (*list).dwNumberOfItems as usize);
            let all = raw.iter().map(network).collect();
            WlanFreeMemory(list as _);
            Ok(tidy(all))
        }
    }

    fn join(&self, profile: &str) -> bool {
        let profile = HSTRING::from(profile);
        let how = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(profile.as_ptr()), pDot11Ssid: null_mut(), pDesiredBssidList: null_mut(), dot11BssType: dot11_BSS_type_any, dwFlags: 0 };
        let code = unsafe { WlanConnect(self.service, &self.id, &how, None) };
        if code != 0 {
            log::line(&format!("could not connect to Wi-Fi network: code {code}"));
        }
        code == 0
    }

    fn leave(&self) {
        unsafe { WlanDisconnect(self.service, &self.id, None) };
    }
}

fn network(n: &WLAN_AVAILABLE_NETWORK) -> Network {
    let ssid = &n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)];
    let end = n.strProfileName.iter().position(|c| *c == 0).unwrap_or(0);
    Network {
        ssid: String::from_utf8_lossy(ssid).into_owned(),
        signal: n.wlanSignalQuality.min(100),
        locked: n.bSecurityEnabled.as_bool(),
        on: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        joining: false,
        profile: String::from_utf16_lossy(&n.strProfileName[..end]),
    }
}

/// Hidden networks are dropped, a name stays once: connected, saved, strong ones first.
fn tidy(mut all: Vec<Network>) -> Vec<Network> {
    all.retain(|n| !n.ssid.trim().is_empty());
    all.sort_by_key(|n| (!n.on, n.profile.is_empty(), std::cmp::Reverse(n.signal)));
    let mut out: Vec<Network> = Vec::new();
    for n in all {
        if !out.iter().any(|o| o.ssid == n.ssid) {
            out.push(n);
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn network(ssid: &str, signal: u32, on: bool, known: bool) -> Network {
        Network { ssid: ssid.into(), signal, locked: true, on, joining: false, profile: if known { ssid.into() } else { String::new() } }
    }

    #[test]
    fn nearby_networks_are_listed_once_and_in_order() {
        let all = tidy(vec![network("Komşu", 90, false, false), network("", 99, false, false), network("Ev", 40, false, true), network("Ev", 60, true, true), network("Kafe", 95, false, false)]);
        assert_eq!(all.iter().map(|n| (n.ssid.as_str(), n.signal)).collect::<Vec<_>>(), [("Ev", 60), ("Kafe", 95), ("Komşu", 90)]);
    }

    /// Only reads; does not write network names: `cargo test real_network -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this computer's network"]
    fn real_network() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let card = Card::open();
        println!("bağlantı adı var: {}, Wi-Fi kartı var: {}, ağ sayısı: {:?}", name().is_some(), card.is_some(), card.map(|c| c.networks().map(|n| n.len())));
    }
}
