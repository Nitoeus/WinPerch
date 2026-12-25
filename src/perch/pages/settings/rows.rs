//! Rows of the sections. To add an option: a row in its group here. Layout, drawing and clicking are shared.

use super::*;

pub enum Control {
    Switch(bool, Act),
    /// Options side by side: name, selected or not, action.
    Pick(Vec<(&'static str, bool, Act)>),
    /// Options shown as small pictures, over two rows.
    Show(Vec<(&'static str, bool, Act)>, Sketch),
    Button(&'static str, Act),
}

pub struct Line {
    pub title: String,
    pub note: String,
    pub control: Control,
    /// While the dock is off its rows stay faint and cannot be clicked.
    pub on: bool,
}

impl Line {
    /// Rows it takes.
    pub fn rows(&self) -> usize {
        if matches!(self.control, Control::Show(..)) { 2 } else { 1 }
    }
}

fn line(title: &str, note: &str, control: Control) -> Line {
    Line { title: title.into(), note: note.into(), control, on: true }
}

fn switch(title: &str, note: &str, o: Opt) -> Line {
    line(title, note, Control::Switch(options::on(o), Act::Set(o, !options::on(o) as u32)))
}

fn pick(title: &str, note: &str, o: Opt, names: &[&'static str]) -> Line {
    line(title, note, Control::Pick(names.iter().enumerate().map(|(i, n)| (*n, options::get(o) == i as u32, Act::Set(o, i as u32))).collect()))
}

/// Like `pick`, with a small picture of each choice.
fn show(title: &str, o: Opt, names: &[&'static str], sketch: Sketch) -> Line {
    match pick(title, "", o, names) {
        Line { control: Control::Pick(all), .. } => line(title, "", Control::Show(all, sketch)),
        other => other,
    }
}

/// Rows in one card, with a name above it.
pub struct Group {
    pub title: String,
    pub lines: Vec<Line>,
}

fn group(title: &str, lines: Vec<Line>) -> Group {
    Group { title: title.into(), lines }
}

/// What the open section shows. Two of them have a layout of their own.
pub fn groups(s: &Scene) -> Vec<Group> {
    match s.section {
        Section::Look | Section::Tabs => Vec::new(),
        Section::Perch => perch_groups(),
        Section::Popups => popup_groups(),
        Section::Dock => dock_groups(s),
        Section::Wave => wave_groups(),
        Section::Screens => screen_groups(s),
        Section::Defaults => default_groups(s),
        Section::General => general_groups(s),
    }
}

fn perch_groups() -> Vec<Group> {
    vec![
        group(
            i18n::t("perch.pages.settings.closed_perch"),
            vec![
                switch(i18n::t("perch.pages.settings.date"), i18n::t("perch.pages.settings.next_to_the_clock"), Opt::Day),
                switch(i18n::t("perch.pages.settings.seconds"), "", Opt::Seconds),
                switch(i18n::t("perch.pages.settings.music"), i18n::t("perch.pages.settings.cover_and_bars"), Opt::Music),
                show(i18n::t("perch.pages.settings.maximised_window"), Opt::Big, &[i18n::t("perch.pages.settings.line"), i18n::t("perch.pages.settings.perch"), i18n::t("perch.pages.settings.hidden")], sketch::over_window),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.opening"),
            vec![
                pick(i18n::t("perch.pages.settings.opens"), "", Opt::Open, &[i18n::t("perch.pages.settings.fast"), "Normal", i18n::t("perch.pages.settings.slow"), i18n::t("perch.pages.settings.click")]),
                pick(i18n::t("perch.pages.settings.first_page"), "", Opt::First, &[i18n::t("perch.pages.settings.music_2"), i18n::t("perch.pages.settings.last_one")]),
            ],
        ),
    ]
}

fn popup_groups() -> Vec<Group> {
    vec![
        group(
            i18n::t("perch.pages.settings.shown_for"),
            vec![
                switch(i18n::t("perch.pages.settings.volume"), "", Opt::SayVolume),
                switch(i18n::t("perch.pages.settings.new_track"), "", Opt::SayTrack),
                switch(i18n::t("perch.pages.settings.notifications"), "", Opt::SayNotes),
                switch("Caps Lock", "", Opt::SayCaps),
                switch(i18n::t("perch.pages.settings.wi_fi_bluetooth_microphone"), "", Opt::SayRadio),
                switch(i18n::t("perch.pages.settings.battery"), "", Opt::SayPower),
            ],
        ),
        group("", vec![pick(i18n::t("perch.pages.settings.duration"), i18n::t("perch.pages.settings.reminders_always_10_s"), Opt::SayTime, &[i18n::t("perch.pages.settings.short"), "Normal", i18n::t("perch.pages.settings.long")])]),
    ]
}

fn general_groups(s: &Scene) -> Vec<Group> {
    vec![
        group(
            i18n::t("perch.pages.settings.start"),
            vec![
                line(i18n::t("perch.pages.settings.start_with_windows"), "", Control::Switch(s.autostart, Act::Autostart)),
                Line { on: s.dock, ..switch(i18n::t("perch.pages.settings.win_key"), i18n::t("perch.pages.settings.opens_the_winperch_menu"), Opt::WinKey) },
                switch(i18n::t("perch.pages.settings.shot_keys"), i18n::t("perch.pages.settings.shot_keys_note"), Opt::ShotKeys),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.clock_and_language"),
            vec![
                pick(i18n::t("perch.pages.settings.clock"), "", Opt::Clock12, &[i18n::t("perch.pages.settings.24_h"), i18n::t("perch.pages.settings.12_h")]),
                pick(
                    i18n::t("perch.pages.settings.language"),
                    i18n::t("perch.pages.settings.language_note"),
                    Opt::Language,
                    &[i18n::t("perch.pages.settings.language_system"), i18n::t("perch.pages.settings.language_english"), i18n::t("perch.pages.settings.language_turkish")],
                ),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.other"),
            vec![
                line(i18n::t("perch.pages.settings.game_mode"), i18n::t("perch.pages.settings.quiet_in_full_screen"), Control::Switch(s.game_mode, Act::GameMode)),
                switch(i18n::t("perch.pages.settings.rates"), i18n::t("perch.pages.settings.rates_note"), Opt::Rates),
                pick(i18n::t("perch.pages.settings.animation"), "", Opt::Motion, &["Normal", i18n::t("perch.pages.settings.fast"), i18n::t("perch.pages.settings.none")]),
                line("WinPerch", &update::status(s), version_button(s)),
            ],
        ),
    ]
}

fn version_button(s: &Scene) -> Control {
    use crate::update::State;
    match s.update {
        State::Available(_) | State::Failed(..) | State::Downloading { .. } => Control::Button(i18n::t("update.show"), Act::Page(View::Update)),
        _ => Control::Button(i18n::t("update.check"), Act::CheckUpdate),
    }
}

fn dock_groups(s: &Scene) -> Vec<Group> {
    let style = [(DockStyle::Floating, i18n::t("perch.pages.settings.floating")), (DockStyle::Docked, i18n::t("perch.pages.settings.docked")), (DockStyle::Full, i18n::t("perch.pages.settings.full"))];
    let mut all = vec![
        group("", vec![line("Dock", i18n::t("perch.pages.settings.replaces_the_windows_taskbar"), Control::Switch(s.dock, Act::Dock))]),
        group(
            i18n::t("perch.pages.settings.shape"),
            vec![
                line(i18n::t("perch.pages.settings.place"), "", Control::Show(style.map(|(st, n)| (n, s.dock_style == st, Act::DockStyle(st))).into(), sketch::dock_shape)),
                line(i18n::t("perch.pages.settings.hide_automatically"), i18n::t("perch.pages.settings.appears_at_the_bottom"), Control::Switch(s.tucks, Act::Tuck)),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.icons"),
            vec![
                show(i18n::t("perch.pages.settings.icon_growth"), Opt::Growth, &[i18n::t("perch.pages.settings.none"), i18n::t("perch.pages.settings.subtle"), i18n::t("perch.pages.settings.strong")], sketch::growth),
                switch(i18n::t("perch.pages.settings.window_previews"), "", Opt::Preview),
                switch(i18n::t("perch.pages.settings.unread_counts"), "", Opt::Badges),
                switch(i18n::t("perch.pages.settings.app_names"), i18n::t("perch.pages.settings.while_pointing"), Opt::Names),
                line(i18n::t("perch.pages.settings.own_display_only"), i18n::t("perch.pages.settings.each_dock_lists_its"), Control::Switch(s.own_windows, Act::OwnWindows)),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.buttons"),
            vec![
                switch(i18n::t("perch.pages.settings.virtual_desktops"), "", Opt::Desktops),
                switch(i18n::t("dock.modules.tools.apps"), "", Opt::Tools),
                switch(i18n::t("dock.modules.quick.quick_settings"), "", Opt::Quick),
            ],
        ),
    ];
    all.iter_mut().skip(1).flat_map(|g| &mut g.lines).for_each(|l| l.on = s.dock);
    all
}

/// Below the preview, so a choice and its effect are seen together.
fn wave_groups() -> Vec<Group> {
    let mut all = vec![
        group("", vec![switch(i18n::t("perch.pages.wave.show"), "", Opt::Wave)]),
        group(
            i18n::t("perch.pages.settings.shape"),
            vec![
                pick(i18n::t("perch.pages.wave.height"), "", Opt::WaveHeight, &[i18n::t("perch.pages.settings.short"), i18n::t("perch.pages.wave.medium"), i18n::t("perch.pages.settings.long")]),
                pick(i18n::t("perch.pages.wave.density"), "", Opt::WaveDensity, &[i18n::t("perch.pages.wave.sparse"), "Normal", i18n::t("perch.pages.wave.dense")]),
                pick(i18n::t("perch.pages.wave.width"), "", Opt::WaveWidth, &[i18n::t("perch.pages.wave.thin"), "Normal", i18n::t("perch.pages.wave.thick")]),
                pick(i18n::t("perch.pages.wave.bass"), "", Opt::WaveMiddle, &[i18n::t("perch.pages.wave.left"), i18n::t("perch.pages.wave.middle")]),
            ],
        ),
        group(
            i18n::t("perch.pages.settings.colour_and_motion"),
            vec![
                pick(i18n::t("perch.pages.wave.colour"), "", Opt::WaveColor, &[i18n::t("perch.pages.wave.accent"), i18n::t("perch.pages.wave.rainbow"), i18n::t("perch.pages.wave.plain"), i18n::t("size.own")]),
                pick(i18n::t("perch.pages.wave.solidity"), "", Opt::WaveSolid, &[i18n::t("perch.pages.wave.faint"), "Normal", i18n::t("perch.pages.wave.solid")]),
                pick(i18n::t("perch.pages.wave.pace"), "", Opt::WavePace, &[i18n::t("perch.pages.wave.soft"), "Normal", i18n::t("perch.pages.settings.fast")]),
            ],
        ),
    ];
    let on = options::on(Opt::Wave);
    all.iter_mut().skip(1).flat_map(|g| &mut g.lines).for_each(|l| l.on = on);
    all
}

/// Programs that can be chosen as defaults in Windows, and what is chosen now.
fn default_groups(s: &Scene) -> Vec<Group> {
    let now = s.defaults.iter().map(String::as_str).chain(std::iter::repeat(""));
    let all = defaults::ALL.into_iter().zip(now).map(|(o, now)| line(o.name(), now, Control::Button(i18n::t("perch.pages.settings.choose"), Act::ChooseDefault(o)))).collect();
    vec![group(i18n::t("perch.pages.settings.defaults_how_more"), all)]
}

/// A card for each screen: the perch and the dock on it.
fn screen_groups(s: &Scene) -> Vec<Group> {
    let main = s.screen_list.iter().find(|x| x.main);
    let card = |(i, sc): (usize, &ScreenInfo)| {
        let modes: &[Mode] = if sc.main { &[Mode::Show, Mode::Tuck] } else { &[Mode::Show, Mode::Tuck, Mode::Off] };
        let modes = modes.iter().map(|m| (mode_name(*m), sc.mode == *m, Act::ScreenMode(i, *m))).collect();
        let title = format!("{}  ·  {}", i18n::tf("perch.pages.settings.display_n", &[("n", &(i + 1))]), place(sc, main));
        group(&title, vec![line(i18n::t("perch.pages.settings.perch"), "", Control::Switch(sc.perch, Act::PerchOn(i))), Line { on: s.dock, ..line("Dock", "", Control::Pick(modes)) }])
    };
    s.screen_list.iter().enumerate().map(card).collect()
}
fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Show => i18n::t("perch.pages.settings.open"),
        Mode::Tuck => i18n::t("perch.pages.settings.hide"),
        Mode::Off => i18n::t("perch.pages.settings.off"),
    }
}

/// "Right, 1920×1080"
fn place(sc: &ScreenInfo, main: Option<&ScreenInfo>) -> String {
    format!("{}, {}×{}", side_of(sc, main), sc.rect.2 - sc.rect.0, sc.rect.3 - sc.rect.1)
}

/// Position of the screen relative to the main screen.
pub fn side_of(sc: &ScreenInfo, main: Option<&ScreenInfo>) -> &'static str {
    let Some(m) = main.filter(|_| !sc.main) else {
        return i18n::t("perch.pages.settings.main");
    };
    let (dx, dy) = ((sc.rect.0 + sc.rect.2 - m.rect.0 - m.rect.2) / 2, (sc.rect.1 + sc.rect.3 - m.rect.1 - m.rect.3) / 2);
    match (dx.abs() >= dy.abs(), dx < 0, dy < 0) {
        (true, true, _) => i18n::t("perch.pages.settings.left"),
        (true, false, _) => i18n::t("perch.pages.settings.right"),
        (_, _, true) => i18n::t("perch.pages.settings.above"),
        _ => i18n::t("perch.pages.settings.below"),
    }
}
