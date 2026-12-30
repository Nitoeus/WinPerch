//! Service news: how `News` messages from services show up on the perch.

use super::*;

impl App {
    pub(super) fn on_news(&mut self, n: News) {
        self.dirty = true;
        if self.side.is_none() {
            others::share(&n);
        }
        match n {
            News::Media(m) => {
                if self.drag == Some(Act::Seek) {
                    return;
                }
                let old = std::mem::replace(&mut self.scene.media, m);
                let title = |m: &Option<media::Media>| m.as_ref().map(|m| m.title.clone()).unwrap_or_default();
                let new_track = title(&old) != title(&self.scene.media) && self.scene.media.as_ref().is_some_and(|m| m.playing && !m.title.is_empty());
                self.progress_timer();
                if new_track && options::on(Opt::SayTrack) {
                    self.popup(Popup { icon: ' ', title: String::new(), level: None, track: true, ms: 2600, target: Some(Goal::Page(View::Home)) });
                } else if old.is_some() != self.scene.media.is_some() || old.is_some_and(|m| m.playing) != self.scene.playing().is_some() {
                    self.animate();
                }
            }
            News::Volume { level, muted } => {
                if self.drag == Some(Act::Volume) {
                    return;
                }
                let old = self.scene.volume.replace((level, muted));
                if old.is_some_and(|o| o != (level, muted)) && options::on(Opt::SayVolume) {
                    self.popup(Popup { icon: theme::speaker_icon(level, muted), title: String::new(), level: Some(if muted { 0.0 } else { level }), track: false, ms: 1500, target: None });
                }
            }
            News::Mixer(m) => {
                // While dragging the old value must not slide from under the cursor; the new one comes on
                // release.
                if matches!(self.drag, Some(Act::AppVolume(_))) {
                    return;
                }
                self.scene.mixer = m;
                if self.scene.view == View::Mixer {
                    self.scene.top = self.scene.top.min(self.scene.rows().saturating_sub(view::ROWS));
                    self.animate();
                }
            }
            News::Mic(m) => {
                let old = std::mem::replace(&mut self.scene.mic_muted, m);
                match (old, m) {
                    _ if !options::on(Opt::SayRadio) => {}
                    (Some(false), Some(true)) => self.say('\u{EC54}', i18n::t("perch.news.microphone_off")),
                    (Some(true), Some(false)) => self.say('\u{E720}', i18n::t("perch.news.microphone_on")),
                    _ => {}
                }
            }
            News::Clip(c) => {
                clips::remember(&mut self.scene.clips, c);
                if self.scene.view == View::Clips {
                    self.list_changed();
                }
            }
            News::Kept(all) => {
                clips::bring_back(&mut self.scene.clips, all);
                if self.scene.view == View::Clips {
                    self.list_changed();
                }
            }
            News::Notes(s) => {
                if self.scene.view == View::Notes {
                    let old_shown = self.scene.notes.all.len().min(pages::NOTES_SHOWN);
                    let was_empty = self.scene.notes.all.is_empty();
                    self.scene.notes = s;
                    let new_shown = self.scene.notes.all.len().min(pages::NOTES_SHOWN);
                    self.scene.top = self.scene.top.min(self.scene.notes.all.len().saturating_sub(pages::NOTES_SHOWN));
                    if new_shown != old_shown || self.scene.notes.all.is_empty() != was_empty {
                        self.animate();
                    }
                }
            }
            News::Counts(c) => {
                let count = c.get(badges::BELL).copied().unwrap_or(0);
                let old = std::mem::replace(&mut self.scene.unread_notes, count);
                // The summary tells what came during and right after full screen.
                let known = std::mem::replace(&mut self.counted, true);
                if count > old && known && options::on(Opt::SayNotes) && self.scene.view != View::Notes && self.away.is_none() {
                    let title = if count == 1 { i18n::t("perch.news.new_notification").into() } else { i18n::tf("common.n_new_notifications", &[("n", &count)]) };
                    self.popup(Popup { icon: '\u{EA8F}', title, level: None, track: false, ms: 3000, target: Some(Goal::Page(View::Notes)) });
                }
            }
            News::Stats(st) => self.scene.stats = st,
            News::Update(state) => {
                if let update::State::Available(v) = state
                    && self.side.is_none()
                    && update::tell(v)
                {
                    self.announce('\u{E896}', i18n::tf("update.available", &[("version", &v)]), SUMMARY_MS, Some(Goal::Page(View::Update)));
                }
                self.scene.update = state;
            }
            News::Apps(_) | News::Catalog { .. } | News::Tray(_) | News::Net(_) | News::Desktops(_) | News::Wifi(_) | News::Pinning(_) | News::Pinned(_) | News::Spectrum(_) => {}
            News::Joined(out) => {
                let s = &self.scene;
                let first = [
                    Some(News::Media(s.media.clone())),
                    s.volume.map(|(level, muted)| News::Volume { level, muted }),
                    Some(News::Mic(s.mic_muted)),
                    Some(News::Brightness(s.brightness)),
                    Some(News::Radios { wifi: s.wifi, network: s.network.clone(), bluetooth: s.bluetooth }),
                    Some(News::Counts([(badges::BELL.to_string(), s.unread_notes)].into())),
                    Some(News::Clips(s.clips.clone())),
                    Some(News::Timer(s.timer)),
                    Some(News::Update(s.update.clone())),
                ];
                for n in first.into_iter().flatten() {
                    out.send(n);
                }
            }
            News::Tasks(all) => {
                self.scene.tasks = all;
                if matches!(self.scene.view, View::Tasks | View::Calendar) {
                    self.list_changed();
                }
                if self.side.is_none() {
                    self.ring();
                }
            }
            News::Clips(all) => {
                self.scene.clips = all;
                if self.scene.view == View::Clips {
                    self.list_changed();
                }
            }
            News::Timer(t) => {
                let was = std::mem::replace(&mut self.scene.timer, t).running;
                self.run_timer();
                if was != t.running {
                    self.animate();
                }
            }
            News::Say { icon, title, ms, target } => self.popup(Popup { icon, title, level: None, track: false, ms, target }),
            News::Dragged(over) => {
                self.scene.over = over;
                if over.is_some() && self.scene.view != View::Convert {
                    self.open_page(View::Convert);
                }
            }
            News::Dropped(all) => {
                if !matches!(self.scene.job, Job::Running { .. }) && all.iter().any(|p| convert::kind_of(p).is_some()) {
                    self.put_on_desk(all);
                }
            }
            News::Shot(done) => {
                self.in_pictures(true);
                match done {
                    Ok(Some(s)) => {
                        let copied = s.copied;
                        self.scene.shot = Some(s);
                        if !copied {
                            // What was copied before is still there: pasting would give the wrong thing.
                            let title = i18n::t("perch.news.saved_not_copied").into();
                            self.popup(Popup { icon: '\u{E783}', title, level: None, track: false, ms: 3500, target: Some(Goal::Page(View::Shot)) });
                        } else if !self.covered() {
                            // It is on the clipboard and saved; the page does not come over a game.
                            self.open_page(View::Shot);
                            self.hold = HOLD;
                        }
                    }
                    Ok(None) => {}
                    Err(()) => self.say('\u{E783}', i18n::t("perch.news.couldnt_take_the_picture")),
                }
            }
            News::Color(done) => {
                self.in_pictures(true);
                match done {
                    Ok(Some(c)) => {
                        self.popup(Popup { icon: '\u{E790}', title: c.words(), level: None, track: false, ms: 2500, target: None });
                    }
                    Ok(None) => {}
                    Err(()) => self.say('\u{E783}', i18n::t("perch.news.couldnt_take_the_picture")),
                }
            }
            News::Converting { job, part: now } => {
                if let Job::Running { part, .. } = &mut self.scene.job
                    && job == self.job_id
                {
                    *part = now;
                }
            }
            News::Converted { job, outcome } => {
                if job != self.job_id {
                    return;
                }
                drops::BUSY.store(false, Ordering::Relaxed);
                let (icon, title) = (if outcome.made.is_empty() { '\u{E783}' } else { '\u{E73E}' }, pages::done_title(&outcome));
                self.scene.job = Job::Done(outcome);
                if self.scene.view != View::Convert {
                    self.popup(Popup { icon, title, level: None, track: false, ms: 3500, target: Some(Goal::Page(View::Convert)) });
                }
            }
            // A slider that is being moved knows better.
            News::Brightness(b) => {
                if self.drag != Some(Act::Brightness) {
                    self.scene.brightness = b;
                }
            }
            News::Radios { wifi, network, bluetooth } => {
                self.scene.network = network;
                let old = (std::mem::replace(&mut self.scene.wifi, wifi), std::mem::replace(&mut self.scene.bluetooth, bluetooth));
                if !options::on(Opt::SayRadio) {
                    return;
                }
                match (old.0, wifi) {
                    (Some(true), Some(false)) => self.say('\u{E701}', i18n::t("perch.news.wi_fi_off")),
                    (Some(false), Some(true)) => self.say('\u{E701}', i18n::t("perch.news.wi_fi_on")),
                    _ => {}
                }
                match (old.1, bluetooth) {
                    (Some(true), Some(false)) => self.say('\u{E702}', i18n::t("perch.news.bluetooth_off")),
                    (Some(false), Some(true)) => self.say('\u{E702}', i18n::t("perch.news.bluetooth_on")),
                    _ => {}
                }
            }
            News::Hits { query, hits, more } => self.found(query, hits, more),
        }
    }

    pub(super) fn on_power(&mut self) {
        let new = sys::battery();
        let old = std::mem::replace(&mut self.scene.battery, new);
        self.dirty = true;
        let (Some(o), Some(n)) = (old, new) else { return };
        if !options::on(Opt::SayPower) {
            return;
        }
        let percent = i18n::tf("common.percent", &[("n", &n.percent)]);
        if n.plugged {
            self.waiting.retain(|p| p.icon != BATTERY);
        }
        if n.plugged != o.plugged {
            let text = if n.plugged { i18n::t("perch.news.charging") } else { i18n::t("perch.news.on_battery") };
            self.say(BATTERY, &format!("{text} · {percent}"));
        } else if !n.plugged && n.percent <= LOW_BATTERY && o.percent > LOW_BATTERY {
            let title = format!("{} · {percent}", i18n::t("perch.news.battery_low"));
            self.popup(Popup { icon: BATTERY, title, level: None, track: false, ms: SUMMARY_MS, target: None });
        }
        self.dirty = true;
    }
}
