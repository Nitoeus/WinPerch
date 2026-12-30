//! Network: its sign on the button; its page has the Wi-Fi switch, the connection and nearby networks.

use super::*;
use crate::tile::OUTSIDE;
use crate::{i18n, radios, wifi};
use std::sync::mpsc::Sender;

const GAP: f32 = 8.0;
/// Card of the connection.
const LINK: f32 = 52.0;
const ROW: f32 = 40.0;
const ROWS: usize = 6;
/// Clickable place of the Wi-Fi switch.
const SWITCH_W: f32 = 56.0;
/// Button at the bottom that leads to Windows' settings.
const FOOT: f32 = 40.0;

const SWITCH: u8 = 0;
const JOIN: u8 = 1;
/// 0 network, 1 location permission
const SETTINGS: u8 = 2;

pub struct Network {
    radios: Sender<radios::Cmd>,
    list: Sender<wifi::Cmd>,
    wifi: Option<bool>,
    state: wifi::State,
    top: usize,
}

/// How a connection is shown and told about.
pub struct Look {
    pub icon: char,
    /// In a word, on the first page.
    pub word: &'static str,
    /// On the button.
    says: &'static str,
    /// Below its name, on its card.
    status: &'static str,
}

pub fn look(net: Net) -> Look {
    let look = |icon, word, says, status| Look { icon, word, says: i18n::t(says), status: i18n::t(status) };
    match net {
        Net::Wifi => look('\u{E701}', "Wi-Fi", "dock.modules.network.wi_fi_connected", "dock.modules.network.connected"),
        Net::Wired => look('\u{E839}', i18n::t("dock.modules.network.wired"), "dock.modules.network.wired_network_connected", "dock.modules.network.connected_by_cable"),
        Net::Mobile => look('\u{E870}', i18n::t("dock.modules.network.mobile_data"), "dock.modules.network.mobile_data_connected", "dock.modules.network.connected_by_mobile_data"),
        Net::Vpn => look('\u{E705}', "VPN", "dock.modules.network.vpn_connected", "dock.modules.network.connected_through_a_vpn"),
        Net::Offline => look('\u{F384}', i18n::t("dock.modules.network.no_internet"), "dock.modules.network.no_internet", "dock.modules.network.no_internet"),
    }
}

impl Network {
    pub fn new(w: &Wires) -> Self {
        Self { radios: w.radios.clone(), list: w.wifi.clone(), wifi: None, state: Default::default(), top: 0 }
    }

    fn list(&self) -> List {
        List::new(if self.wifi == Some(false) { 0 } else { self.state.all.len() }, ROWS, self.top)
    }

    /// The connection has a card of its own unless it is marked in the list.
    fn link_h(&self, f: &Facts) -> f32 {
        let marked = self.list().all > 0 && self.state.all.iter().any(|n| n.on);
        if f.net == Net::Wifi && marked { 0.0 } else { LINK + GAP }
    }

    /// Text shown instead of the Wi-Fi list.
    fn note(&self) -> Option<&'static str> {
        match self.wifi {
            Some(true) if self.state.denied => Some(i18n::t("dock.modules.network.turn_on_location_to")),
            Some(true) if self.state.all.is_empty() => Some(i18n::t("dock.modules.network.looking_for_networks")),
            _ => None,
        }
    }

    /// What the rows take, with the space below them.
    fn rows_h(&self) -> f32 {
        match if self.note().is_some() { 1 } else { self.list().shown } {
            0 => 0.0,
            n => n as f32 * ROW - 2.0 + GAP,
        }
    }

    fn link(&self, g: &mut Gfx, t: &Theme, f: &Facts, r: Rect) {
        let look = look(f.net);
        plate::card(g, t, r, R_LARGE);
        g.icon(look.icon, Rect::new(r.x + 6.0, r.y, 28.0, r.h), 160, if f.net == Net::Offline { t.dim } else { t.accent() });
        let text = Rect::new(r.x + 44.0, r.y, r.w - 56.0, r.h);
        match self.state.name.as_deref().filter(|_| f.net != Net::Offline) {
            Some(name) => {
                g.text(name, Rect { y: r.y + 8.0, h: 19.0, ..text }, NAME, t.ink);
                g.text(look.status, Rect { y: r.y + 27.0, h: 16.0, ..text }, SMALL, t.dim);
            }
            None => g.text(look.status, text, NAME, t.ink),
        }
    }

    fn row(&self, g: &mut Gfx, t: &Theme, r: Rect, i: usize, over: bool) {
        let n = &self.state.all[i];
        if n.on {
            plate::chosen(g, t, r, R_MEDIUM);
        }
        lit(g, t, r, R_MEDIUM, over);
        let icon = match n.signal {
            ..25 => '\u{E872}',
            ..50 => '\u{E873}',
            ..75 => '\u{E874}',
            _ => '\u{E701}',
        };
        g.icon(icon, Rect::new(r.x + 6.0, r.y, 28.0, r.h), 150, if n.on { t.accent() } else { t.ink });
        g.text(&n.ssid, Rect::new(r.x + 44.0, r.y, r.w - 160.0, r.h), if n.on { NAME } else { BODY }, t.ink);
        let text = match () {
            _ if n.joining => Some(i18n::t("dock.modules.network.connecting")),
            _ if n.on && over => Some(i18n::t("dock.modules.network.disconnect")),
            _ if n.on => Some(i18n::t("dock.modules.network.connected")),
            _ if over => Some(i18n::t("dock.modules.network.connect")),
            _ => None,
        };
        match text {
            Some(text) => g.text(text, Rect::new(r.x + r.w - 116.0, r.y, 104.0, r.h), SMALL.align(Align::Right), if n.on { t.accent() } else { t.dim }),
            None if n.locked => g.icon('\u{E72E}', Rect::new(r.x + r.w - 30.0, r.y, 24.0, r.h), 110, t.dim),
            None => {}
        }
    }
}

impl Module for Network {
    fn name(&self) -> &'static str {
        "network"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        Some(SIGN)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        match f.net {
            Net::Offline => g.icon('\u{E701}', r, 150, t.dim.a(0.4)),
            net => g.icon(look(net).icon, r, 150, t.ink),
        }
    }

    fn label(&self, f: &Facts, _: f32) -> String {
        look(f.net).says.into()
    }

    fn news(&mut self, n: &News) {
        match n {
            News::Radios { wifi, .. } => self.wifi = *wifi,
            News::Wifi(s) => self.state = s.clone(),
            _ => {}
        }
    }

    fn serve(&self, on: bool) {
        let _ = self.list.send(wifi::Cmd::Show(on));
    }

    fn opened(&mut self) {
        self.top = 0;
    }

    fn size(&self, f: &Facts) -> (f32, f32) {
        (W, 2.0 * PAD + HEAD + self.link_h(f) + self.rows_h() + FOOT)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let mut z: Vec<(Rect, Hit)> = self.wifi.map(|_| (corner(p, SWITCH_W), (SWITCH, 0))).into_iter().collect();
        let from = p.y + PAD + HEAD + self.link_h(f);
        let row = |at: usize| Rect::new(p.x + PAD, from + at as f32 * ROW, INNER, ROW - 2.0);
        if self.wifi == Some(true) && self.state.denied {
            z.push((row(0), (SETTINGS, 1)));
        } else {
            z.extend(self.list().rows().map(|(at, i)| (row(at), (JOIN, i))));
        }
        z.push((Rect::new(p.x + PAD, p.y + p.h - PAD - FOOT, INNER, FOOT), (SETTINGS, 0)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        title(g, t, p, i18n::t("dock.modules.network.network"));
        let (x, y) = (p.x + PAD, p.y + PAD + HEAD);
        let from = y + self.link_h(f);
        if from > y {
            self.link(g, t, f, Rect::new(x, y, INNER, LINK));
        }
        let list = self.list();
        list.mark(g, t, p, from, list.shown as f32 * ROW);
        for (r, hit) in parts {
            let (r, over) = (*r, hover == Some(*hit));
            match *hit {
                (SWITCH, _) => plate::switch(g, t, Rect::new(r.x + r.w - 38.0, r.y + (r.h - 20.0) / 2.0, 36.0, 20.0), self.wifi == Some(true), over),
                (JOIN, i) => self.row(g, t, r, i, over),
                (_, 0) => {
                    plate::card(g, t, r, R_MEDIUM);
                    lit(g, t, r, R_MEDIUM, over);
                    g.text(i18n::t("dock.modules.network.network_settings"), Rect::new(r.x + 12.0, r.y, r.w - 52.0, r.h), NAME, t.ink);
                    g.icon(OUTSIDE, Rect::new(r.x + r.w - 34.0, r.y, 28.0, r.h), 120, t.dim);
                }
                // Its text is below.
                _ => lit(g, t, r, R_MEDIUM, over),
            }
        }
        if let Some(text) = self.note() {
            g.text(text, Rect::new(x, from, INNER, ROW - 2.0), SMALL.align(Align::Center), t.dim);
        }
    }

    fn press(&mut self, hit: Hit, right: bool, _: &Facts) -> After {
        match hit {
            _ if right => {}
            (SWITCH, _) => drop(self.radios.send(radios::Cmd::Wifi)),
            (JOIN, i) => {
                if let Some(n) = self.state.all.get(i) {
                    let _ = self.list.send(wifi::Cmd::Press(n.ssid.clone()));
                }
            }
            (_, i) => return After::Open(["ms-settings:network-status", "ms-settings:privacy-location"][i].into()),
        }
        After::Stay
    }

    fn scroll(&mut self, by: i64, _: Option<Hit>, _: &Facts) -> bool {
        let top = self.list().scroll(by);
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }
}