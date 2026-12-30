# WinPerch guide

**English** · [Türkçe](guide.tr.md) · [Back to the README](../README.md)

## Dock

- **Apps:** left click opens, brings to the front or minimises. Middle click opens a new window.
- **Right-click menu:** drawn on the dock's own glass; arrow keys, Enter and Esc work too. It lists the app's recent files and own shortcuts, then run as administrator, pin, close and end task. Ending a task loses unsaved work.
- **Right click on an empty part:** Task Manager, WinPerch settings, sound bars and customising the start menu.
- **Right click on the Start button:** the menu Windows opens with Win+X: Device Manager, Disk Management, Terminal, Run, shut down and the rest.
- **Unread count:** unread notifications are written on the icon and cleared when the app comes to the front.
- **Order:** drag pinned icons to arrange them. An app that wants attention gets a red dot.
- **Drag to pin:** drag a shortcut, program, folder or file from the desktop or Explorer onto the dock; it is pinned where the line shows. The original stays in place.
- **Folders:** hold a pinned icon over another one for a moment and let go, or right-click and choose to add it to a folder. Click opens it, clicking its name renames it. Right click takes an app out or dissolves the folder.
- **Previews:** rest the pointer on an open app to see its windows live.
- **Background apps:** the arrow button shows the tray icons; single, double and right clicks are passed on to the app.
- **Every display:** each monitor has its own dock. Background apps are on the main display only.
- **Quick settings:** the network, sound, microphone and battery signs at the right are one button with one panel: Wi-Fi, Bluetooth, microphone, dark mode, night light (opens Windows' own setting), WinPerch settings, volume and, if the screen allows it, the brightness of that screen. Right click on the microphone sign turns the microphone off or on; a red dot means it is off.
- **Volume:** the mouse wheel over the dock changes the volume, right click on the speaker mutes. The arrow beside the volume in quick settings opens the sound page: output device and the volume of each app.
- **Network:** the arrow on the Wi-Fi button in quick settings opens the connection, the Wi-Fi switch and nearby networks. Click a known network to connect; the password of a new one is typed in Windows' own window.
- **Sound bars:** off at first. When on, bars above the dock move with the sound: bass in the middle, treble at both ends (or bass on the left). Only what the speakers play is measured; the microphone is not used and nothing is recorded. They stop in full-screen games. Their look is chosen in Settings, **Sound bars**, with a live preview; **Your own** under Colour opens the colour picker.
- **Notifications:** the bell lists Windows notifications. Click opens the app, the cross removes one, **Clear all** removes all.
- **Virtual desktops:** each dot is a desktop, the long one is the current one. Click to switch, add or close.
- **WinPerch apps:** a button that opens Calc, Paint, Notes, Pictures, Clock and Snip. Off at first; turn it on in Settings, Dock.
- **Calendar:** click the clock.
- **Update mark:** appears only when a newer WinPerch is out, and opens the update page.
- **Desktop:** the thin line at the far right shows the desktop; click again to bring the windows back. Hold a dragged file or folder on it for a moment to show the desktop and drop it there.

## Start menu

The Start button on the dock opens it. Type to search apps, files and Windows settings; up and down choose, Enter opens, Tab changes the page.
Close names are found even with typing mistakes.
Windows' own programs are also found by their file names and by their English and Turkish names: `cmd`, `taskmgr`, `regedit`.
Commands run as in Windows' Run box: `services.msc`, `ping 1.1.1.1`, `%appdata%`, `shell:startup`. A command that only prints text closes when it is done; `cmd /k ipconfig` keeps its window open.
Ctrl+Shift+Enter, or a click with Ctrl+Shift held, runs a program as administrator. The Perch search does all of this too.
Calculations (`125*8`, `(3.5+2)/4`, `2^10`, `200+%15`) show the result at the top and Enter copies it. The Perch search does the same.
Units and currencies are converted too, such as `5 mil km`, `100 f c` or `20 usd eur`.

- **Home:** pinned apps, folders, programs added in the last month and recent files.
- **All programs:** opened by the button at the top right, in alphabetical order; the letters on the right jump to a section.
- **Folders:** made with the new folder button or by dropping one program on another. Click the name to rename.
- **Right click:** pin to Start or to the dock, add to a folder, run as administrator, open the file location, open Windows' uninstall page. Copies the path of a file.
- **Customise:** the brush in the search box sets the icon size, menu size, first page and what is shown.
- **Bottom row:** account, this PC, documents, downloads, pictures, Recycle Bin, Windows settings and the power button: lock, sleep, restart, shut down.

The install date of Store apps is not known: those that appear after WinPerch first ran count as new.

The Win key and Ctrl+Esc open this menu instead of Windows' own. Shortcuts such as Win+E do not change. Turn it off in Settings, General.
A keyboard hook is used for this: it only looks for the Win key pressed alone and the [screenshot keys](#screenshots), and does not record keys. It is not installed while both options are off.

## WinPerch apps

They are on the Apps page of the Perch, in the start menu and in search, and can be pinned to the dock; a button that opens them all can be added too (Settings, Dock). Each runs in its own window and uses no memory while closed.

- **WinPerch Calc:** the four operations, percent, brackets, powers and square root, with buttons or the keyboard. Enter writes the result, Ctrl+C copies, Esc clears.
  The last 50 calculations stay at the side until the window closes. The converter (Ctrl+Tab) handles currency, length, weight, temperature, area, volume, speed and data size.
  Rates are the daily selling rates of the central bank of Türkiye, not live market prices; their date is shown.
- **WinPerch Paint:** pen, highlighter, eraser, line, arrow, box, circle, fill, text, crop and colour picker. Shift straightens lines and squares boxes.
  Ctrl+wheel zooms, dragging with the space bar moves the picture. Saves PNG or JPG and never overwrites the opened picture without asking.
- **WinPerch Notes:** saves as you type. The pin button puts a note on the desktop, and it returns after a restart. Ctrl+N new note, Ctrl+F search.
  Deleted notes are kept for 30 days. Notes are plain text files in `%LOCALAPPDATA%\WinPerch\notes` and are not encrypted.
  - **To-dos:** type `[] ` at the start of a line or use the box button; Enter starts another line with a box.
  - **Reminders:** choose a time from the bell button or type one. The Perch tells you when it is time. Notes may be closed, but WinPerch must be running; a missed reminder is shown at the next start.
  - **Text files:** TXT, LOG and MD open in their own window. Encoding and line endings stay as they are. Files over 2 MB or that are not text are not opened.
- **WinPerch Pictures:** browse a folder with the arrow keys. The wheel zooms, dragging moves; R and L rotate, C crops, P sends to Paint.
  Saved files do not keep photo details such as place and date. Only the first frame of an animated GIF is shown.
- **WinPerch Clock:** alarms with the time and the next alarm on top, a stopwatch with laps and world clocks. The Perch rings the alarm: the Clock window may be closed, but WinPerch must be running.
  It does not ring while the computer is off or asleep; a missed alarm is reported later.
- **WinPerch Snip:** takes an area or window, one display or all displays, at once or after 3, 5 or 10 seconds. The last six pictures in your screenshots folder are listed: edit, copy, copy the text or show in the folder. Also picks a colour from the screen.
  Arrow keys choose a picture, Enter edits it, Ctrl+C copies it, Esc gives up the countdown or closes.

**Making them the default:** in Settings, Default apps, **Choose** opens that app's page in Windows Settings; the choice is made there, because Windows does not let programs make themselves the default.
In the portable version the first **Choose** registers the apps; run `winperch.exe --withdraw-defaults` before deleting the folder to remove the entries.

## Perch

| What | How |
|---|---|
| Open | Move the pointer to the pill at the top centre |
| Search | Alt+Space (Ctrl+Alt+Space if taken). Enter opens, Ctrl+Enter shows in the folder, Ctrl+Shift+Enter runs as administrator, right click shows the rest, Esc closes |
| Volume | Volume keys, or the mouse wheel over the music page |
| Clipboard | The last 30 texts and pictures (at most 8 pictures). Click pastes into the app in front. The pin keeps an item for good; the others are only in memory |
| Tasks | Type a task with a time, and it reminds you when the time comes |
| Calendar | Dots under a day are tasks. Click a day and use + to add one. The wheel changes the month |

It hides in full-screen games and videos and lets go of its shortcuts, except the screenshot keys. Over a maximised window it shrinks to a thin line.
It can be shown on every display (Settings, Displays). While closed it shows the time and date, and the cover with moving bars while music plays.

### File converter

Drop a file on the Perch at the top centre of the screen and choose a format. The new file is saved next to the original, which does not change.

| Type | Can become |
|---|---|
| Picture | PNG, JPG, PDF (several pictures make one PDF), TIFF, BMP. All pages of a TIFF are converted: into one PDF or a folder of pictures |
| Sound | MP3, M4A, WAV, FLAC |
| Video | MP4, MP4 720p, MP3, M4A, WAV |
| PDF | JPG, PNG (one picture per page) |
| Word, Excel, PowerPoint | PDF (with Microsoft Office or LibreOffice installed) |

Everything happens on your computer. HEIC, AVIF and some videos may need a codec extension from the Microsoft Store.

### Screenshots

Print Screen, Win+Shift+S, WinPerch Snip or the camera page starts one. Drag for an area, click for a window, Esc cancels. The picture goes to the clipboard and is saved as PNG in the `Screenshots` folder of your pictures.

The keys open this instead of Windows' own tool; no Windows setting is changed. With **Screenshot keys** off in Settings, General, they go back to Windows and Ctrl+Print Screen starts ours. Alt+Print Screen always belongs to Windows.

Win+Print Screen takes the whole screen in use at once. In a full-screen game or video Print Screen and Win+Shift+S do the same, so the game is not minimised.

A white light at the edges of what was taken tells that the picture is saved. It is not in the picture, and may not be visible over games in exclusive full screen.

- **Edit:** draw arrows and boxes, blur an area. The result is a new file.
- **Copy text:** copies the text in the picture, using Windows' own text recognition; the language must be installed in Windows.
- **Pick a colour:** Ctrl+Shift+Print Screen. Click copies a code such as `#1E88E5`.

### Sound mixer

The volume of each app is set separately, and clicking its icon mutes it. Open it with the arrow beside the volume, in the quick settings of the Perch or of the dock.

## Settings

Open them from the gear page of the Perch, the tray menu, or by right-clicking an empty part of the dock.

- **Look:** theme, accent colour, glass transparency; sizes of the Perch, dock and icons.
- **Perch:** date, seconds and music, how it opens, first page, how it looks over a maximised window.
- **Popups:** which ones are shown, and for how long.
- **Tabs:** which pages are on the Perch (click) and their order (drag).
- **Dock:** shape, hiding, icon growth, previews, unread counts, app names, and which buttons are on it.
- **Sound bars:** look and motion of the bars.
- **Displays:** Perch and dock for each monitor.
- **Default apps:** see above.
- **General:** start with Windows, Win key, screenshot keys, game mode, clock format, exchange rates, animation speed, language, and the version with its update check.

**Language:** Turkish if Windows is in Turkish, otherwise English. The choice in Settings, General comes first; WinPerch reopens when it changes.

**Game mode:** while a full-screen game or video is on the main display, WinPerch shows no popups and does less work. Back on the desktop it sums up what you missed in one line.

**Themes:** Windows (its own colours and accent), black/white, sea, forest, sunset, rose and violet; the **wallpaper** theme takes its colour from your desktop picture. Every theme has a light and a dark form.

**Your own colours:** the last theme (**Your own**) and the last accent open the colour picker. Drag over the area and the hue bar, or type a code such as `#4CC2FF`. Only the shade is adjusted when text would be hard to read. The last nine colours are kept.

## Known limits

- Converting Word, Excel and PowerPoint files needs Microsoft Office or LibreOffice. Documents with a password are not converted.
- Recent files stay empty if recently used items are turned off in Windows' Start settings.
- Unread counts appear only for apps that notify through Windows or write the number in their window title.
- Files cannot be dropped on the Perch while a full-screen app hides it.
- While a window running as administrator is in front, only Windows hears the Win key: its menu shows first, and WinPerch opens its own right after. Screenshot keys open Windows' tool then.
- Tray icons of some apps running as administrator may not respond to clicks.
