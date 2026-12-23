<div align="center">
  <img src="assets/logo.png" alt="" width="88" height="88" />
  <h1>WinPerch</h1>
  <p>A light glass dock, a start menu and the Perch, a panel that opens at the top of the screen, for Windows 11.</p>
  <p>
    <a href="https://github.com/Nitoeus/WinPerch/releases/latest"><strong>Download</strong></a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><strong>English</strong> · <a href="README.tr.md">Türkçe</a></p>
  <img src="docs/images/en.png" alt="WinPerch" width="900" />
</div>

## Features

- **Dock** in place of the Windows taskbar: folders, live window previews, unread counts, sound, network and notification panels, on every display.
- **Start menu** with folders, recent files and a search that forgives typing mistakes, calculates and converts units.
- **Perch:** music, search, quick settings, clipboard history, tasks with reminders, calendar and system status, a move of the mouse away.
- **Tools:** file converter, screenshots with an editor and text recognition, colour picker, sound mixer.
- **WinPerch apps:** Calc, Paint, Notes, Pictures and Clock.
- **Themes** in light and dark, or in the colours of your wallpaper. English and Turkish.
- **Stays out of the way:** silent in full-screen games. If it closes or crashes, the Windows taskbar comes back by itself.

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

<p align="center"><img src="docs/images/update-en.png" alt="Update panel" width="900" /></p>

A mark appears on the dock as well, only while there is a newer version.

## Security and privacy

- No account, no tracking. WinPerch goes online for two things: to look for updates on GitHub, and to download the daily rates of the central bank of Türkiye when you convert a currency. Nothing you type is sent. The rates can be turned off in Settings, General.
- The Win key option uses a keyboard hook that only looks at whether the Win key was pressed alone. Keys are not recorded.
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
