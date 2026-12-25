//! Settings: sections on the left, the open section's cards on the right.
//!
//! To add an option: a row in its group in `rows`. Layout, drawing and clicking are shared.

mod draw;
pub(super) mod layout;
mod rows;
mod tabs;

use super::sketch::{self, Sketch};
use super::*;
use crate::dock::bar::DockStyle;
use crate::perch;
use crate::options::{self, Opt};
use crate::size::Dye;
use crate::sides::{Mode, ScreenInfo};
use crate::window::{self, WM_SIZES};
use crate::{defaults, dock, log, sides, size};
pub use rows::side_of;

pub struct Settings;

/// Game mode comes on by default; the file says when it is off.
pub const GAME_OFF: &str = "game-mode-off";

#[cfg(test)]
pub const SECTIONS: [Section; 9] = [Section::Look, Section::Perch, Section::Popups, Section::Tabs, Section::Dock, Section::Wave, Section::Screens, Section::Defaults, Section::General];
impl Page for Settings {
    fn view(&self) -> View {
        View::Settings
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.settings.settings")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E713}')
    }

    fn height(&self, _: &Scene) -> f32 {
        layout::HEIGHT
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.extend(layout::nav().items.into_iter().map(|(r, n)| (r, Act::Section(n))));
        z.extend(draw::put_back(s.section).map(|(act, ..)| (layout::head_button(), act)));
        if let Some(p) = &s.tint {
            return tint::zones(p, z);
        }
        match s.section {
            Section::Look => look::zones(s, z),
            Section::Tabs => z.extend(tabs::tab_pages().enumerate().map(|(i, (v, ..))| (tabs::tab_chip(i), Act::Tab(v)))),
            _ => {
                let view = layout::view(s.section);
                let rows = layout::laid(s, rows::groups(s)).rows;
                let places = rows.iter().filter(|(_, l)| l.on).flat_map(|(r, l)| layout::places(*r, l));
                z.extend(places.filter_map(|(r, act)| Some((layout::seen(r, view)?, act))));
            }
        }
    }
    fn draw(&self, g: &mut Gfx, s: &Scene) {
        draw::settings(g, s);
    }

    fn opened(&self, app: &mut App) {
        app.scene.read_settings();
        app.scene.autostart = sys::autostart();
        // It may have been changed in Windows since.
        read_defaults(&mut app.scene);
        app.play_preview();
    }

    fn closed(&self, app: &mut App) {
        app.leave_tint();
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        // What to tell the dock and perches: 1 layout, 2 drawing only, 3 options.
        let (mut to_dock, mut to_perches) = (Some(1), Some(3));
        match act {
            Act::Section(n) => {
                app.leave_tint();
                (app.scene.section, app.scene.top, app.scene.hover) = (n, 0, None);
                read_defaults(&mut app.scene);
                app.play_preview();
                (to_dock, to_perches) = (None, None);
            }
            Act::ChooseDefault(o) => {
                match defaults::choose(o) {
                    // The page of Windows comes to the front; the perch makes way.
                    Ok(()) => app.close(false),
                    Err(e) => {
                        log::line(&format!("could not offer the default apps: {e}"));
                        app.close(false);
                        app.say('\u{E783}', i18n::t("perch.pages.settings.defaults_failed"));
                    }
                }
                return true;
            }
            Act::Pick(p) => {
                app.pick(p);
                return true;
            }
            // These open the picker, with the colour already on.
            Act::Accent(size::OWN_ACCENT) => {
                Dye::Accent.wear(!app.scene.dark);
                app.open_tint(Dye::Accent);
                (to_dock, to_perches) = (Some(2), Some(2));
            }
            Act::Ground(size::OWN_GROUND) => {
                Dye::Ground.wear(!app.scene.dark);
                app.open_tint(Dye::Ground);
                (to_dock, to_perches) = (Some(2), Some(2));
            }
            Act::Set(Opt::WaveColor, options::OWN_BARS) => {
                Dye::Bars.wear(!app.scene.dark);
                app.open_tint(Dye::Bars);
                (to_dock, to_perches) = (Some(2), Some(2));
            }
            Act::Accent(i) => {
                size::set_accent(i);
                (to_dock, to_perches) = (Some(2), Some(2));
            }
            Act::Ground(i) => {
                size::set_ground(i);
                (to_dock, to_perches) = (Some(2), Some(2));
            }
            Act::ResetLook => {
                app.leave_tint();
                size::reset();
                (to_perches, app.hold) = (Some(1), HOLD);
            }
            Act::Set(Opt::Language, v) => {
                // Texts are read all over at start; reopening is simpler and leaves nothing half-translated.
                if options::get(Opt::Language) != v {
                    options::set(Opt::Language, v);
                    crate::supervisor::reopen();
                }
                return true;
            }
            Act::Set(o, v) => {
                options::set(o, v);
                // These buttons come and go: the bar is laid out again.
                to_dock = Some(if matches!(o, Opt::Desktops | Opt::Tools | Opt::Quick) { 1 } else { 2 });
                dock::winkey::sync();
                app.play_preview();
            }
            Act::ResetOptions => {
                options::reset();
                ALL.iter().for_each(|p| set_tab(p.view(), true));
                reset_order();
                to_dock = Some(2);
                dock::winkey::sync();
            }
            Act::Tab(v) => {
                set_tab(v, !tab_on(v));
                to_dock = None;
            }
            Act::Dock => {
                app.switch_dock();
                to_dock = None;
            }
            Act::Tuck => sides::set_all_tuck(!app.scene.tucks),
            Act::ScreenMode(i, m) => {
                let Some(sc) = app.scene.screen_list.get(i) else { return true };
                sides::set_mode(&sc.name, sc.main, m);
            }
            Act::PerchOn(i) => {
                let Some(sc) = app.scene.screen_list.get(i) else { return true };
                others::set(&sc.name, !sc.perch);
                to_dock = None;
            }
            Act::DockStyle(st) => st.set(),
            Act::OwnWindows => sys::set_setting(sides::OWN_WINDOWS, !app.scene.own_windows),
            Act::GameMode => {
                sys::set_setting(GAME_OFF, app.scene.game_mode);
                to_dock = None;
            }
            Act::Autostart => {
                sys::set_autostart(!sys::autostart());
                app.scene.autostart = sys::autostart();
                (to_dock, to_perches) = (None, None);
            }
            _ => return false,
        }
        app.scene.read_settings();
        // Perch first: laying out the dock may take a while.
        if let Some(n) = to_perches {
            window::tell(perch::CLASS, WM_SIZES, n);
        }
        if let Some(n) = to_dock {
            window::tell(dock::CLASS, WM_SIZES, n);
        }
        app.dirty = true;
        true
    }

    fn drag(&self, app: &mut App, act: Act, x: f32) {
        if let Act::Tab(v) = act {
            return tabs::lift(&mut app.scene, v, app.cursor);
        }
        if let Act::Pick(p) = act {
            return app.drag_tint(p);
        }
        let Act::Size(i) = act else { return };
        // The perch takes its own size when released, so it does not grow and run away from under the
        // cursor.
        if size::slide(i, part(look::bar(i), x)) && i != size::PERCH {
            window::tell(dock::CLASS, WM_SIZES, if i == size::GLASS { 2 } else { 0 });
        }
    }

    fn dropped(&self, app: &mut App, act: Act) {
        if let (Act::Tab(_), Some(l)) = (act, app.scene.lift.take()) {
            if !l.moved {
                self.press(app, act);
            } else {
                save_order();
                app.scene.hover = None;
                window::tell(perch::CLASS, WM_SIZES, 3);
            }
            app.dirty = true;
            return;
        }
        if let Act::Pick(_) = act {
            return app.drop_tint();
        }
        let Act::Size(i) = act else { return };
        size::save();
        if i == size::PERCH {
            app.hold = HOLD;
        }
        window::tell(perch::CLASS, WM_SIZES, if i == size::PERCH { 1 } else { 2 });
        if matches!(i, size::DOCK | size::ICON) {
            window::tell(dock::CLASS, WM_SIZES, 1);
        }
    }

    fn scroll(&self, app: &mut App, up: bool) -> bool {
        let section = app.scene.section;
        // The picker fits: the wheel must not change the volume over it either.
        if app.scene.tint.is_some() {
            return true;
        }
        let high = if section == Section::Look { look::HIGH } else { layout::laid(&app.scene, rows::groups(&app.scene)).high };
        let last = layout::last_top(section, high);
        if last == 0 {
            return false;
        }
        let s = &mut app.scene;
        s.top = if up { s.top.saturating_sub(1) } else { (s.top + 1).min(last) };
        s.hover = None;
        app.dirty = true;
        true
    }
}

fn read_defaults(s: &mut Scene) {
    if s.section == Section::Defaults {
        s.defaults = defaults::ALL.map(defaults::now).into();
    }
}

impl App {
    pub(in crate::perch) fn switch_dock(&mut self) {
        dock::set(!sys::setting(dock::SETTING));
        self.scene.dock = sys::setting(dock::SETTING);
        self.dirty = true;
    }

    pub(in crate::perch) fn open_settings(&mut self) {
        self.open_page(View::Settings);
        self.hold = HOLD;
    }
}
