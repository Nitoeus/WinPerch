#![cfg_attr(not(test), windows_subsystem = "windows")]

mod base;
mod dock;
mod editor;
mod perch;
mod services;
mod tools;

// Every file reaches the others by short name: `crate::sys`, `crate::audio`.
use base::runtime::{disk, i18n, keys, log, options, quiet, reg, service, supervisor, sys};
use base::ui::{anim, blocks, checks, flow, focus, gfx, glass, glide, hue, image, input, letters, measure, packed, page, plate, popup, profile, ruler, shadow, size, surface, theme, tile, window};
use dock::sides;
use services::files::{clips, convert, drop, held, kept, marks, notes, ocr, office, picker, shot};
use services::shell::{actions, alarms, aliases, apps, badges, calc, commands, defaults, desks, ending, jump, own, pins, rates, recent, reminders, search, taskbar, tasks, tray, typo, units, versions};
use services::system::{audio, bands, brightness, media, mixer, net, radios, spectrum, stats, update, web, wifi};

fn main() {
    std::panic::set_hook(Box::new(|info| log::line(&format!("PANIC: {info}"))));
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.first().is_some_and(|a| a == "--quit") {
        // The installer goes on only if everything is closed.
        std::process::exit(!supervisor::quit() as i32);
    }
    if let Some(tool) = args.first().and_then(|a| own::Own::of_option(a)) {
        return tools::run(tool, args.get(1).map(String::as_str));
    }
    if args.first().is_some_and(|a| a == own::NOTES_ON_DESK) {
        return tools::put_notes_on_desk();
    }
    if args.first().is_some_and(|a| a == defaults::OFFER) {
        options::load();
        return defaults::register().unwrap_or_else(|e| log::line(&format!("could not offer the default apps: {e}")));
    }
    if args.first().is_some_and(|a| a == defaults::WITHDRAW) {
        return defaults::unregister();
    }
    if args.first().is_none_or(|a| a != "--ui") {
        return supervisor::run();
    }
    let done = perch::run(args.get(1).and_then(|p| p.parse().ok()).unwrap_or(0));
    if let Err(e) = done {
        log::line(&format!("{} exited: {e}", args[0]));
        std::process::exit(1);
    }
    if supervisor::reopen_asked() {
        std::process::exit(supervisor::REOPEN_CODE);
    }
}
