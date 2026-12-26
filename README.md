<div align="center">
  <img src="assets/logo.png" alt="" width="96" height="96" />
  <h1>WinPerch</h1>
  <p><strong>A calmer, more useful desktop for Windows 11.</strong></p>
  <p>A glass dock instead of the taskbar, a start menu that finds what you mean,<br />and the Perch: a panel that drops from the top of the screen when you need it.</p>
  <p>
    <a href="https://github.com/Nitoeus/WinPerch/releases/latest"><strong>Download</strong></a> ·
    <a href="docs/guide.md">Guide</a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><strong>English</strong> · <a href="README.tr.md">Türkçe</a></p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-en-dark.png" />
    <img src="docs/images/hero-en-light.png" alt="WinPerch: music and quick settings in the Perch, the start menu and the dock" width="1000" />
  </picture>
</p>

## What it does

### Dock

Takes the place of the Windows taskbar, on every display. Drag to pin, group apps into folders, and rest the pointer on an app to see its windows live.

Sound, Wi-Fi, notifications and quick settings open right above it: set the volume of each app, switch networks or clear what you have read.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/dock-en-dark.png" />
    <img src="docs/images/dock-en-light.png" alt="Sound, network and notification panels above the dock" width="900" />
  </picture>
</p>

### Sound bars

Bars above the dock move with whatever is playing. Use your accent colour, a rainbow, plain white and black or any colour you pick, and set their height, density and thickness with a live preview.

They are off at first: turn them on in Settings, **Sound bars**. Only what the speakers play is measured, the microphone is not used and nothing is recorded.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/bars-en-dark.png" />
    <img src="docs/images/bars-en-light.png" alt="Sound bars above the dock in three looks, and their settings page" width="900" />
  </picture>
</p>

### Start menu

Your pinned apps, folders, new programs and recent files on one page. Search forgives typing mistakes, works out `125*8` and converts `100 f c` or `20 usd eur`.

Icon size, menu size, first page and what is shown are up to you. The Win key opens it.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/start-en-dark.png" />
    <img src="docs/images/start-en-light.png" alt="All programs and the customise page of the start menu" width="900" />
  </picture>
</p>

### Perch

Move the pointer to the top centre of the screen and it opens; move away and it is gone.

- **Music and quick settings** without opening another window
- **Search** with <kbd>Alt</kbd> + <kbd>Space</kbd>
- **Clipboard history** with the last 30 texts and pictures
- **Tasks and calendar:** type "turn off the oven 25 min" and it reminds you
- **File converter:** drop a picture, video, sound or document and pick a format
- **Screenshots** with Print Screen, Win+Print Screen (whole screen) or Win+Shift+S, with an editor, text recognition and a colour picker

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/perch-en-dark.png" />
    <img src="docs/images/perch-en-light.png" alt="Search, clipboard, tasks, calendar, file converter and system status in the Perch" width="900" />
  </picture>
</p>

### Six small apps

**Calc, Paint, Notes, Pictures, Clock and Snip** match the rest of the desktop, open in their own windows and use no memory while closed. Notes can be pinned to the desktop, and the Perch rings your alarms.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/apps-en-dark.png" />
    <img src="docs/images/apps-en-light.png" alt="WinPerch Paint, Pictures, Notes, Calc and Clock" width="900" />
  </picture>
</p>

### Themes

Every theme has a light and a dark form. Pick one, mix your own accent and background with the colour picker, or let WinPerch take its colour from your wallpaper.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/themes-en-dark.png" />
    <img src="docs/images/themes-en-light.png" alt="Six of the WinPerch themes" width="900" />
  </picture>
</p>

### Stays out of the way

It is silent while a full-screen game or video is open, then sums up what you missed in one line. If WinPerch closes or crashes, the Windows taskbar comes back by itself.

Everything is described in the **[guide](docs/guide.md)**.

## Download

Needs Windows 11 (64-bit). Get one of these from the [latest release](https://github.com/Nitoeus/WinPerch/releases/latest):

| File | |
| --- | --- |
| `WinPerch-*-Setup.exe` | Installer, no administrator rights |
| `WinPerch-*-Portable.zip` | Portable, nothing to install |

The files are not signed, so Windows SmartScreen may warn you. To check a download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\WinPerch-*-Setup.exe
```

## Getting started

At the first start the dock takes the place of the Windows taskbar. To turn it off, right-click the WinPerch icon in the tray and untick **Dock**.
Move the pointer to the top centre of the screen to open the Perch. Settings are on its gear page.

## Updates

WinPerch looks for a newer version on GitHub at start and once a day, and only tells you about it. Nothing is downloaded until you press **Update**; the installer is then checked against its SHA-256 sum before it runs. The portable version opens the download page instead.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/update-en-dark.png" />
    <img src="docs/images/update-en-light.png" alt="Update page" width="560" />
  </picture>
</p>

A mark appears on the dock as well, only while there is a newer version.

## Security and privacy

- No account, no tracking. WinPerch goes online for two things: to look for updates on GitHub, and to download the daily rates of the central bank of Türkiye when you convert a currency. Nothing you type is sent. The rates can be turned off in Settings, General.
- The Win key and screenshot key options use a keyboard hook that only looks for the Win key pressed alone, Print Screen (with or without Win) and Win+Shift+S. Keys are not recorded.
- Notification texts are read only while their panel is open and are not written anywhere.
- Settings, tasks, notes, search history and pinned clipboard items stay in `%LOCALAPPDATA%\WinPerch`. They are **not encrypted**.
- Text in pictures is read on your computer.

## Building

Needs [Rust](https://rustup.rs) with the MSVC build tools and [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
cargo test
powershell -ExecutionPolicy Bypass -File scripts/package.ps1
```

The packages are written to `releases/`. The structure of the code is in [Developing WinPerch](docs/development.md).

## Thanks

The idea and look were inspired by [PixelPerch](https://github.com/Rover1218/PixelPerch); the code was written separately.

## License

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.
