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

## Install

### Windows 10 and 11

1. **[Download the setup](../../releases/latest/download/ThinkVisionControl-Setup.exe)** and open it.
2. If Windows says it "protected your PC", choose **More info → Run anyway**. It says that because the setup isn't code-signed yet.
3. Follow the steps, then open **ThinkVision Control** and move a slider.

<details>
<summary><strong>Alternative: install with a command</strong></summary>

<br>

With winget, Microsoft's package manager:

```powershell
winget install MrErrorSan.ThinkVisionControl
```

New versions reach winget a little later. For the newest one right away, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.ps1 | iex
```

</details>

### Linux

Paste this into a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.sh | sh
```

It asks before it installs anything extra or sets up access to your monitor. It's for 64-bit PCs with Ubuntu 22.04, Debian 12, Fedora 41 or newer, and similar. [More about Linux](docs/linux.md)

**Updates:** on Windows, the app updates itself. It downloads a new version quietly and installs it the next time it starts, or right away with **Settings → About → Restart now**. Version 0.0.9 and older can't do that yet, so install the newest one by hand once. On Linux, install it again the same way. [More about updates](docs/guide.md#updates)

Changed your mind? [How to uninstall](docs/guide.md#uninstall)

## What it does

- **One slider for all your screens**, or one for each. Your laptop's own screen too.
- **Day and Night:** switch by hand, at set times, or at sunrise and sunset.
- **Two computers, one monitor:** bring the picture to the computer you're using.
- **Keyboard shortcuts and a tray icon**, so you rarely open the window.
- **More for Dell, HP, Lenovo, LG and Samsung**, such as their own picture modes.
- **Five languages:** English, Español, 简体中文, Français and Deutsch.

It never turns your monitor off, and it asks before it resets anything. On Windows it goes online only to check GitHub for an update once a week, and you can turn that off. On Linux it never does.

## Will it work with my monitor?

Most likely, whatever the brand, if the cable goes straight from your computer to the monitor. Docks, KVM switches and DisplayLink adapters usually get in the way.

Tested with a ThinkVision P32p-20, an HP E243 and a laptop screen on Windows 11, and on Fedora with niri and KDE Plasma.

## Keyboard shortcuts

Turn on **Settings → Run in background** first. That also gives you the tray icon.

| | Windows | Linux |
|---|---|---|
| Brightness up / down | `Ctrl+Alt+↑` / `↓` | `Ctrl+Alt+PageUp` / `PageDown` |
| Day / Night | `Ctrl+Alt+Home` / `End` | `Ctrl+Alt+Home` / `End` |
| Switch the monitor to this PC | `Ctrl+Alt+M` | `Ctrl+Alt+M` |

You can change them in **Settings → Keyboard shortcuts**. On Linux with Wayland, add them in your desktop's settings; [here's how](docs/linux.md#shortcuts-on-wayland).

## If something doesn't work

- **"DDC/CI looks off":** DDC/CI is how your computer talks to the monitor. Turn it on in the monitor's own menu. On the P32p-20, hold its **Exit** key for 10 seconds.
- **"This connection can't control it":** try a direct cable or another port.
- **Brightness won't change:** some colour modes, such as sRGB, lock it. Choose another one.
- **Linux:** **Settings → System setup** shows what's missing and how to fix it.

[More help](docs/guide.md#troubleshooting) · [Full guide](docs/guide.md) · Still stuck, or something missing on your monitor? [Tell us](../../issues)

---

## For advanced users and developers

### Use it from scripts

```bash
thinkvision-control --preset night
thinkvision-control --step brightness=+10 --display all
```

[All commands and links](docs/command-line.md)

### Build from source

With [Rust](https://rustup.rs) installed:

```bash
cargo run --release -p tvc-app
```

Linux needs a few packages first; see [Building](docs/building.md).

## Licence

[GPL-2.0-or-later](LICENSE); the distributed program is [GPLv3](LICENSE-GPL-3.0.txt), because it's made with [Slint](https://slint.dev). [Credits](docs/credits.md)

Unofficial project, not affiliated with or endorsed by Lenovo. Lenovo and ThinkVision are trademarks of Lenovo.
