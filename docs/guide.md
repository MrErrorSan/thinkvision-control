# Using ThinkVision Control

[Back to the README](../README.md)

## Before you start

- Connect monitors directly. Docks, KVM switches and DisplayLink adapters usually block DDC/CI, the channel the app uses.
- Keep DDC/CI on in each monitor's own menu. It usually is.
- A laptop's built-in screen needs neither, but it only offers brightness.

## The window

| Monitor | Settings |
|---|---|
| ![Monitor tab](screenshots/monitor.png) | ![Settings tab](screenshots/settings.png) |

**Several displays.** Pick one from the list at the top, or **All displays** to change them together. Every shared control opens to show one per display, and the shared slider keeps the difference between them.

**Laptop screen.** Its brightness joins the shared slider, Day and Night, and the shortcuts.

**Day and Night.** Each display has its own values, because the same number isn't equally bright on two panels. The app can switch by itself at set times, or at sunrise and sunset for a place you type.

**Two PCs, one monitor.** "Switch to this PC" brings the screen back to the computer you're at.

**Monitor settings.** Besides brightness, contrast, input and colour, the app shows the picture mode, menu language and resets the monitor says it has. The ThinkVision P32p-20 also has Over Drive, Dynamic Contrast, aspect ratio and USB charging.

- **Dell, HP, Lenovo, LG and Samsung:** the app knows their own names for inputs, colour and picture modes. Settings that other monitors of the brand have, such as response time, appear under **Monitor → Suggested settings**. The app doesn't use one until you try it on your monitor.
- **Other settings:** find and name them with **Monitor → Find hidden settings**.

**Brightness keys (Windows).** The brightness keys of your laptop, or of a keyboard that sends the standard USB brightness codes, can change your monitors as well: **Settings → Brightness keys**, off by default. Keyboards whose keys only work through their maker's software can't be heard; use a shortcut instead.

**Language.** The app follows your system, or choose one under **Settings → Language**.

**Careful with your monitor.** Resets ask first and save a backup. The app never turns the monitor off and never writes settings it doesn't understand, and it waits while the monitor sleeps or the PC is locked.

**Small.** One program with no runtime to install: about 10 MB on Windows and 15 MB on Linux, with about 3 MB of memory in the tray.

## Shortcuts

They work while **Settings → Run in background** is on, and an on-screen indicator shows each change. Change them in **Settings → Keyboard shortcuts**.

| Action | Windows, macOS | Linux |
|---|---|---|
| Brightness up / down | `Ctrl+Alt+↑` / `↓` | `Ctrl+Alt+PageUp` / `PageDown` |
| Contrast up / down | `Ctrl+Alt+←` / `→` | `Ctrl+Super+PageUp` / `PageDown` |
| Day / Night preset | `Ctrl+Alt+Home` / `End` | the same |
| Input HDMI / DisplayPort / USB-C | `Ctrl+Alt+F1` / `F2` / `F3` | `Ctrl+Super+1` / `2` / `3` |
| Switch the monitor to this PC | `Ctrl+Alt+M` | the same |
| Open the app | `Ctrl+Alt+O` | the same |

Linux has its own keys because desktops there use some of the others themselves. An update keeps the shortcuts you had. On Wayland, apps can't register shortcuts; [add them to your desktop](linux.md#shortcuts-on-wayland) instead.

Shortcuts act on the display chosen in the app. **Shortcuts control** in Settings can make that all displays or, on Windows, the one under the pointer.

## Troubleshooting

- **"DDC/CI looks off":** turn DDC/CI on in the monitor's own menu, often under Management, Setup or Other. On the P32p-20, hold the **Exit** key for 10 seconds. The app can't turn it on for you, but it notices by itself once it's on. If it was already on, try a direct cable.
- **"This connection can't control it":** try another cable or port. On a Mac, use USB-C or Thunderbolt: the built-in HDMI port of M1 and base M2 Macs doesn't pass monitor controls through.
- **Brightness won't change:** some colour modes lock it (on the P32p-20: sRGB, DCI-P3 and BT.709). Switch to another one.
- **Linux:** see [System setup](linux.md#system-setup).

If that doesn't help, [open an issue](https://github.com/MrErrorSan/thinkvision-control/issues) with the log.

## Settings and log

| | Folder |
|---|---|
| Windows | `%APPDATA%\ThinkVisionControl` |
| Linux, macOS | `~/.config/ThinkVisionControl` |

The log is `log.txt` in that folder.

## Install a chosen version

Set `TVC_VERSION` for the install command, for example for 0.0.8.

Windows:

```powershell
$env:TVC_VERSION = '0.0.8'; irm https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.ps1 | iex
```

Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.sh | TVC_VERSION=0.0.8 sh
```

## Uninstall

Your settings stay in the folder above; delete it too for a clean slate.

- **Windows:** Settings → Apps → Installed apps → ThinkVision Control → Uninstall. It also removes the "Start with Windows" entry and the `thinkvision://` link handler.
- **Linux:** quit the app from its tray menu, then run `~/.local/share/thinkvision-control/uninstall.sh`. It removes the app, the launcher entry, the icon and the start-at-login entry, then offers to remove the monitor access rule, which asks for your password.
- **macOS:** turn off **Settings → Start when you log in** if you use it, quit the app from the menu bar, then drag **ThinkVision Control** from Applications to the Bin.
