<p align="center">
  <img src="assets/brand/png/app-icon-128.png" width="96" alt="ThinkVision Control icon">
</p>

<h1 align="center">ThinkVision Control</h1>

<p align="center">
  Control your external monitors from the computer instead of their buttons:<br>
  brightness, contrast, input, colour modes and more, over DDC/CI. One display or several, any brand.
</p>

<p align="center">
  <a href="LICENSE"><img alt="Licence: GPL-2.0-or-later" src="https://img.shields.io/badge/licence-GPL--2.0--or--later-blue"></a>
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-x64-FCC624">
  <img alt="macOS" src="https://img.shields.io/badge/macOS-build%20from%20source-000000">
  <a href="https://slint.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-dark.svg">
      <img alt="Made with Slint" src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg" height="20">
    </picture>
  </a>
</p>

<p align="center">
  <img src="docs/screenshots/display.png" width="460" alt="The Display tab for two monitors and a laptop screen: one brightness slider that opens into one per display, Day and Night, input and colour mode">
</p>

> Unofficial project, not affiliated with or endorsed by Lenovo.

## What it does

- **Any monitor with DDC/CI:** brightness, contrast, input and colour, plus the picture mode, menu language and resets the monitor says it has. On the ThinkVision P32p-20 also Over Drive, Dynamic Contrast, aspect ratio and USB charging. Other maker-specific settings can be found and named with **Monitor → Find hidden settings**.
- **Knows Dell, HP, Lenovo, LG and Samsung:** their own names for inputs, colour and picture modes. Extra settings that other monitors of the brand have, such as response time, appear under **Monitor → Suggested settings**. The app doesn't use one until you try it on your monitor.
- **Several displays:** pick one from the list at the top, or **All displays** to change them together. Every shared control opens to show one per display, and the shared slider keeps the difference between them.
- **Your laptop's own screen too:** its brightness joins the shared slider, Day/Night and shortcuts.
- **Brightness keys (Windows):** the brightness keys of your laptop, or of a keyboard that sends the standard USB brightness codes, can change your monitors as well (**Settings → Brightness keys**, off by default). Keyboards whose keys only work through their maker's software can't be heard; use a shortcut instead.
- **Day and Night values for each display,** because the same number isn't equally bright on two panels.
- **Keyboard shortcuts** with an on-screen indicator, and a **tray menu**, so you rarely open the window.
- **Two PCs, one monitor:** "Switch to this PC" brings the screen back to the computer you're at.
- **Automatic Day/Night** at set times, or at sunrise and sunset for a place you type.
- **Careful with your monitor:** resets ask first and save a backup; it never turns the monitor off and never writes settings it doesn't understand; it waits while the monitor sleeps or the PC is locked.
- **In your language:** English, Español, 简体中文, Français and Deutsch. It follows your system, or choose one under **Settings → Language**.
- **Small:** one 10 MB program, no runtime; about 3 MB of memory in the tray.

| | |
|---|---|
| ![Monitor tab](docs/screenshots/monitor.png) | ![Settings tab](docs/screenshots/settings.png) |

## Install

Download from [Releases](../../releases).

**Windows 10/11:** run `ThinkVisionControl-Setup-<version>.exe`. If SmartScreen warns (the setup isn't code-signed yet), choose **More info → Run anyway**.

**Linux (x64):** download `thinkvision-control-<version>-linux-x64.tar.gz`, then, with your version in place of 0.0.9:

```bash
tar xzf thinkvision-control-0.0.9-linux-x64.tar.gz && ./thinkvision-control-0.0.9-linux-x64/install.sh
```

The same steps update an older version; a running copy is closed and started again. It installs for your user and offers to set up access to the monitor. That asks for your password once (on openSUSE, and on Debian with a root account, root's), through sudo or, without it, pkexec. Then start **ThinkVision Control** from your app launcher.

It needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 41, Linux Mint 22 and later; current Arch and openSUSE Tumbleweed) and `libfontconfig.so.1`. It loads the rest when it starts, all present on a desktop install: `libxkbcommon.so.0`, and `libwayland-client.so.0` and `libwayland-cursor.so.0` on Wayland, or `libxcb.so.1`, `libX11.so.6`, `libX11-xcb.so.1`, `libXcursor.so.1`, `libXrandr.so.2`, `libXi.so.6` and `libxkbcommon-x11.so.0` on X11.

**macOS (Apple Silicon):** there's no download yet. Build and install it with:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust, if you don't have it
git clone https://github.com/MrErrorSan/thinkvision-control.git && cd thinkvision-control
./scripts/make-macos-app.sh
```

The script installs the app in Applications and starts it in the menu bar. macOS hasn't been tested with a monitor on real hardware yet; [reports](../../issues) are welcome.

**Uninstall:**

- **Windows:** Settings → Apps → Installed apps → ThinkVision Control → Uninstall. It also removes the "Start with Windows" entry and the `thinkvision://` link handler. Your settings stay in `%APPDATA%\ThinkVisionControl`; delete that folder too for a clean slate.
- **Linux:** run `~/.local/share/thinkvision-control/uninstall.sh`. It removes the app, the launcher entry, the icon and the start-at-login entry, then offers to remove the monitor access rule (asks for your password). Your settings stay in `~/.config/ThinkVisionControl`.
- **macOS:** turn off **Settings → Start when you log in** if you use it, quit the app from the menu bar, then drag **ThinkVision Control** from Applications to the Bin. Your settings stay in `~/.config/ThinkVisionControl`.

**Before you start:** connect monitors directly (docks, KVMs and DisplayLink usually block DDC/CI), and keep DDC/CI on in each monitor's own menu (it usually is). A laptop's built-in screen needs none of this, but it only offers brightness.

## Shortcuts

Active while **Settings → Run in background** is on; change them in **Settings → Keyboard shortcuts**. They act on the display chosen in the app; **Shortcuts control** there can make that all displays, or (on Windows) the one under the pointer.

| Action | Keys |
|---|---|
| Brightness up / down | `Ctrl+Alt+↑` / `Ctrl+Alt+↓` |
| Contrast up / down | `Ctrl+Alt+←` / `Ctrl+Alt+→` |
| Day / Night preset | `Ctrl+Alt+Home` / `Ctrl+Alt+End` |
| Input HDMI / DisplayPort / USB-C | `Ctrl+Alt+F1` / `F2` / `F3` |
| Switch the monitor to this PC | `Ctrl+Alt+M` |
| Open the app | `Ctrl+Alt+O` |

On Linux, where desktops use some of these themselves, a new install starts with `Ctrl+Alt+PageUp` / `PageDown` for brightness, `Ctrl+Super+PageUp` / `PageDown` for contrast and `Ctrl+Super+1` / `2` / `3` for the inputs. Under Wayland, apps can't register shortcuts; **Settings → System setup** lists the commands to add to your desktop's own shortcuts.

## Command line and links

For scripts, launchers and Stream Deck. If the app is running, the command is handed to it.

```bash
thinkvision-control --preset night          # or day
thinkvision-control --input this            # hdmi, dp, usbc, this
thinkvision-control --step brightness=+10   # or contrast=-5
thinkvision-control --get all --json        # brightness, contrast, input, colour-mode, all
thinkvision-control --list                  # the displays attached to this PC
thinkvision-control --step brightness=-10 --display e243   # part of a name, a brand (hp), or all
thinkvision-control --version
thinkvision-control --help                  # everything, including exit codes
```

**From scripts on Windows, use `tvc`:** it's installed next to the app, e.g. `& "$env:ProgramFiles\ThinkVision Control\tvc.exe" --get all` in PowerShell. It takes the same arguments, waits for the result and passes on its output and exit code. `thinkvision-control.exe` is a windowed program, so cmd and PowerShell don't wait for it and drop its exit code.

The same as links: `thinkvision://preset/night`, `thinkvision://input/this`, `thinkvision://step/brightness/+10`.

## Troubleshooting

- **"DDC/CI looks off":** turn DDC/CI on in the monitor's own menu, often under Management, Setup or Other (on the P32p-20, hold the **Exit** key for 10 s). The app can't turn it on for you, but it notices by itself once it's on. If it was already on, try a direct cable.
- **"This connection can't control it":** try another cable or port; on a Mac, USB-C or Thunderbolt rather than HDMI.
- **Brightness won't change:** some colour modes lock it (on the P32p-20: sRGB, DCI-P3 and BT.709). Switch to another one.
- **Linux:** if something is missing, such as access to the monitor or the tray, **Settings → System setup** says so. A button fixes what the app can fix; otherwise the card says what to do.
- **Logs:** `%APPDATA%\ThinkVisionControl\log.txt` (Windows), `~/.config/ThinkVisionControl/log.txt` (Linux, macOS).

## Build from source

With [Rust](https://rustup.rs): `cargo run --release -p tvc-app`. The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use. On Linux, first install the system packages:

```bash
sudo apt-get install pkg-config libfontconfig1-dev libxkbcommon-dev       # Debian, Ubuntu
sudo dnf install pkgconf-pkg-config fontconfig-devel libxkbcommon-devel  # Fedora
```

Installers: `scripts/make-windows-setup.ps1` (needs [Inno Setup](https://jrsoftware.org/isinfo.php)), `scripts/make-linux-tarball.sh`, `scripts/make-macos-app.sh`. They add `THIRD-PARTY-NOTICES.txt` when [cargo-about](https://github.com/EmbarkStudios/cargo-about) is installed (`cargo install cargo-about --locked --features cli`). Tests: `cargo test --workspace`.

Tested on the ThinkVision P32p-20 and the HP E243, on Windows 11 and on Fedora (niri and KDE Plasma). If something is missing or wrong on your model, open an issue with its capabilities string: `cargo run -p tvc-ddc --example probe` prints it without changing anything on the monitor.

## Licence

GPL-2.0-or-later; see [LICENSE](LICENSE). Built with [Slint](https://slint.dev/) under its GPLv3 option, so the distributed program is GPLv3 ([LICENSE-GPL-3.0.txt](LICENSE-GPL-3.0.txt)). The packages ship both texts, the icon font's and hipp's licences, and `THIRD-PARTY-NOTICES.txt` with the licences of every bundled Rust crate (generated with cargo-about). Includes the [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) font (© Microsoft, MIT), setting names for Dell, HP, Lenovo, LG and Samsung monitors from [hipp](https://github.com/herostrat/hipp) (© Sebastian Englbrecht, MIT), and uses [global-hotkey](https://github.com/tauri-apps/global-hotkey) (MIT/Apache-2.0). The Linux and macOS monitor code was informed by [MonitorControl](https://github.com/MonitorControl/MonitorControl), [m1ddc](https://github.com/waydabber/m1ddc) and [ddcutil](https://www.ddcutil.com/).

Lenovo and ThinkVision are trademarks of Lenovo.
