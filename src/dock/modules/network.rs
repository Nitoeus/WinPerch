//! Network: Wi-Fi switch, the connection and nearby networks.

use super::*;
use crate::i18n;
use crate::{radios, wifi};
use std::sync::mpsc::Sender;

/// Card of the connection, with the space below it.
const LINK: f32 = 50.0;
const ROW: f32 = 38.0;
const ROWS: usize = 6;
/// Clickable place of the Wi-Fi switch.
const SWITCH_W: f32 = 56.0;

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
        if f.net == Net::Wifi && marked { 0.0 } else { LINK }
    }

    /// Text shown instead of the Wi-Fi list.
    fn note(&self) -> Option<&'static str> {
        match self.wifi {
            Some(true) if self.state.denied => Some(i18n::t("dock.modules.network.turn_on_location_to")),
            Some(true) if self.state.all.is_empty() => Some(i18n::t("dock.modules.network.looking_for_networks")),
            _ => None,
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
        g.icon(icon, Rect::new(r.x + 4.0, r.y, 28.0, r.h), 150, if n.on { t.accent() } else { t.ink });
        g.text(&n.ssid, Rect::new(r.x + 42.0, r.y, r.w - 154.0, r.h), if n.on { NAME } else { BODY }, t.ink);
        let text = match () {
            _ if n.joining => Some(i18n::t("dock.modules.network.connecting")),
            _ if n.on && over => Some(i18n::t("dock.modules.network.disconnect")),
            _ if n.on => Some(i18n::t("dock.modules.network.connected")),
            _ if over => Some(i18n::t("dock.modules.network.connect")),
            _ => None,
        };
        match text {
            Some(text) => g.text(text, Rect::new(r.x + r.w - 112.0, r.y, 104.0, r.h), SMALL.align(Align::Right), if n.on { t.accent() } else { t.dim }),
            None if n.locked => g.icon('\u{E72E}', Rect::new(r.x + r.w - 28.0, r.y, 24.0, r.h), 110, t.dim),
            None => {}
        }
    }
}

impl Module for Network {
    fn name(&self) -> &'static str {
        "network"
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        match f.net {
            Net::Wifi => g.icon('\u{E701}', r, 150, t.ink),
            Net::Wired => g.icon('\u{E839}', r, 150, t.ink),
            Net::Offline => g.icon('\u{E701}', r, 150, t.dim.a(0.4)),
        }
    }

    fn label(&self, f: &Facts) -> String {
        match f.net {
            Net::Wifi => i18n::t("dock.modules.network.wi_fi_connected"),
            Net::Wired => i18n::t("dock.modules.network.wired_network_connected"),
            Net::Offline => i18n::t("dock.modules.network.no_internet"),
        }
        .into()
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
        let rows = if self.note().is_some() { 1 } else { self.list().shown };
        (W, 2.0 * PAD + HEAD + self.link_h(f) + rows as f32 * ROW - 2.0 + FOOT)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let (x, y) = (p.x + PAD, p.y + PAD);
        let mut z: Vec<(Rect, Hit)> = self.wifi.map(|_| (Rect::new(x + INNER - SWITCH_W, y - 2.0, SWITCH_W, 28.0), (SWITCH, 0))).into_iter().collect();
        let row = |at: usize| Rect::new(x, y + HEAD + self.link_h(f) + at as f32 * ROW, INNER, ROW - 2.0);
        if self.wifi == Some(true) && self.state.denied {
            z.push((row(0), (SETTINGS, 1)));
        } else {
            z.extend(self.list().rows().map(|(at, i)| (row(at), (JOIN, i))));
        }
        z.push((foot(p, 0, 1), (SETTINGS, 0)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        let (icon, status) = match f.net {
            Net::Wifi => ('\u{E701}', i18n::t("dock.modules.network.connected")),
            Net::Wired => ('\u{E839}', i18n::t("dock.modules.network.connected_by_cable")),
            Net::Offline => ('\u{F384}', i18n::t("dock.modules.network.no_internet")),
        };
        head(g, t, p, i18n::t("dock.modules.network.network"));
        let r = Rect::new(p.x + PAD, p.y + PAD + HEAD, INNER, LINK - 8.0);
        if self.link_h(f) > 0.0 {
            plate::card(g, t, r, R_MEDIUM);
            g.icon(icon, Rect::new(r.x + 4.0, r.y, 28.0, r.h), 160, if f.net == Net::Offline { t.dim } else { t.accent() });
            let text = Rect::new(r.x + 42.0, r.y, r.w - 54.0, r.h);
            match self.state.name.as_deref().filter(|_| f.net != Net::Offline) {
                Some(name) => {
                    g.text(name, Rect { y: r.y + 4.0, h: 18.0, ..text }, NAME, t.ink);
                    g.text(status, Rect { y: r.y + 21.0, h: 16.0, ..text }, SMALL, t.dim);
                }
                None => g.text(status, text, NAME, t.ink),
            }
        }
        let from = r.y + self.link_h(f);
        let list = self.list();
        list.mark(g, t, p, from, list.shown as f32 * ROW);
        for (r, hit) in parts {
            let over = hover == Some(*hit);
            match *hit {
                (SWITCH, _) => plate::switch(g, t, Rect::new(r.x + r.w - 36.0, r.y + (r.h - 20.0) / 2.0, 36.0, 20.0), self.wifi == Some(true), over),
                (JOIN, i) => self.row(g, t, *r, i, over),
                (_, 0) => plate::button(g, t, *r, i18n::t("dock.modules.network.network_settings"), over),
                // Its text is below.
                _ => lit(g, t, *r, R_MEDIUM, over),
            }
        }
        if let Some(text) = self.note() {
            g.text(text, Rect::new(r.x, from, INNER, ROW - 2.0), SMALL.align(Align::Center), t.dim);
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
