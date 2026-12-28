<p align="center">
  <img src="assets/brand/png/app-icon-128.png" width="96" alt="">
</p>

<h1 align="center">ThinkVision Control</h1>

<p align="center">
  Change your monitors' brightness, contrast, input and colour from your computer, not their buttons.<br>
  One display or several, any brand. For Windows and Linux.
</p>

<p align="center">
  <a href="https://mrerrorsan.github.io/thinkvision-control/"><img src="https://img.shields.io/badge/website-visit-blue" alt="Visit the website"></a>
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/MrErrorSan/thinkvision-control?label=download" alt="Download the latest release"></a>
  <a href="../../actions/workflows/ci.yml"><img src="https://github.com/MrErrorSan/thinkvision-control/actions/workflows/ci.yml/badge.svg?branch=main" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--2.0--or--later-blue" alt="Licence: GPL 2.0 or later"></a>
</p>

<p align="center">
  <img src="docs/screenshots/display.png" width="440" alt="The Display tab with one brightness slider for all displays, opened to show one for each of two monitors and a laptop screen">
</p>

## Features

- **Any monitor with DDC/CI**, the standard most external monitors speak, plus your laptop's own screen.
- **One slider for all displays**, or one for each.
- **Day and Night presets**, by hand, at set times, or at sunrise and sunset.
- **Keyboard shortcuts and a tray menu**, so you rarely open the window.
- **Two computers, one monitor:** switch its input to the one you're using.
- **More for Dell, HP, Lenovo, LG and Samsung**, such as their own picture modes.
- **Five languages:** English, Español, 简体中文, Français and Deutsch.

## Install

Run the same command again to update.

**Windows 10 and 11**, with winget, Microsoft's package manager:

```powershell
winget install MrErrorSan.ThinkVisionControl
```

New versions reach winget a little later. For the newest one right away, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.ps1 | iex
```

Or download the setup from [Releases](../../releases). It isn't code-signed yet, so if SmartScreen warns, choose **More info → Run anyway**.

**Linux (x64)**, in a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.sh | sh
```

It asks before it installs missing libraries or sets up access to your monitor. [More about Linux](docs/linux.md)

[How to uninstall](docs/guide.md#uninstall)

## Everyday use

Open the app and move a slider. For the shortcuts and the tray icon, turn on **Settings → Run in background**.

| | Windows | Linux |
|---|---|---|
| Brightness up / down | `Ctrl+Alt+↑` / `↓` | `Ctrl+Alt+PageUp` / `PageDown` |
| Day / Night | `Ctrl+Alt+Home` / `End` | `Ctrl+Alt+Home` / `End` |
| Switch the monitor to this PC | `Ctrl+Alt+M` | `Ctrl+Alt+M` |

On Wayland, add the shortcuts in your desktop's settings; [here's how](docs/linux.md#shortcuts-on-wayland).

It works from scripts too:

```bash
thinkvision-control --preset night
thinkvision-control --step brightness=+10 --display all
```

More: [guide](docs/guide.md) · [command line and links](docs/command-line.md)

## Will it work with my monitor?

Most likely, if it's connected directly: docks, KVM switches and DisplayLink adapters usually block DDC/CI.

Tested with a ThinkVision P32p-20, an HP E243 and a laptop screen on Windows 11, and on Fedora with niri and KDE Plasma. Something missing on yours? [Open an issue](../../issues).

## Troubleshooting

- **"DDC/CI looks off":** turn on DDC/CI in the monitor's own menu. On the P32p-20, hold its **Exit** key for 10 seconds.
- **"This connection can't control it":** try a direct cable or another port.
- **Brightness won't change:** some colour modes, such as sRGB, lock it. Choose another one.
- **Linux:** **Settings → System setup** shows what's missing and how to fix it.

[More help, and where the log is](docs/guide.md#troubleshooting)

## Build from source

With [Rust](https://rustup.rs) installed:

```bash
cargo run --release -p tvc-app
```

Linux needs a few packages first; see [Building](docs/building.md).

## Licence

[GPL-2.0-or-later](LICENSE); the distributed program is [GPLv3](LICENSE-GPL-3.0.txt), because it's made with [Slint](https://slint.dev). [Credits](docs/credits.md)

Unofficial project, not affiliated with or endorsed by Lenovo. Lenovo and ThinkVision are trademarks of Lenovo.
