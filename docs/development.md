# Developing WinPerch

**English** · [Türkçe](development.tr.md) · [Back to the README](../README.md)

`cargo test screens -- --ignored` draws every view into `target/screens` without opening a window.
`WINPERCH_TEST_LANG=en` draws them in English instead of Turkish, `WINPERCH_TEST_ONLY=home,controls` only those whose names begin so.

## Structure

```
src/
  base/
    runtime/   log, options, language, supervisor process, service frame, Windows helpers
    ui/        window, drawing, glass, shadow, motion, theme, menus
  services/    talk to Windows; draw nothing, send `News`
    system/    sound, brightness, media, mixer, network, wireless, statistics, updates
    shell/     apps, alarms, badges, pins, jump lists, search, units and rates, reminders, taskbar, tray
    files/     clipboard, converter, drop, notes, Office, screenshots, colour picker, text recognition
  dock/        bar, previews, other displays
    modules/   dock features, one file each; quick/ is the quick settings button with its pages
    start/     start menu
  editor/      screenshot editor
  tools/       WinPerch apps: calculator, paint, notes, pictures, clock, snip
  perch/       the panel at the top of the screen
    pages/     its pages, one file each
```

Services do not draw; they send `News`. If one fails, only that one restarts.
The dock and the Perch run on separate threads of one process and share the graphics device, because the driver keeps about 50 MB per process.

## Adding things

- **Dock feature:** a file implementing `Module` in `dock/modules/`, and a line in `all` in `modules/mod.rs`. Its width, drawing, panel and clicks are in that file.
- **Perch page:** its name in `View` (and `Act` if needed), a file implementing `Page` in `perch/pages/`, and a line in `ALL`.
- **Option:** a line in the table in `base/runtime/options.rs`, and one in its group in `perch/pages/settings/rows.rs`.
- **Text:** the same key in `locales/en.json` and `locales/tr.json`, used with `i18n::t("key")` or `i18n::tf("key", &[("n", &number)])`. `cargo test` checks both files.

To remove a feature or page, delete its line.

## Releasing

Set the version in `Cargo.toml`, add its section at the top of `CHANGELOG.md`, and push a tag such as `v1.2.0`.
GitHub Actions tests, builds and publishes the packages with that section as the release notes.
