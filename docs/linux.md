# ThinkVision Control on Linux

[Back to the README](../README.md)

## What it needs

- An x64 PC with glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 41, Linux Mint 22 and later, and current Arch and openSUSE Tumbleweed.
- `libfontconfig.so.1` and `libxkbcommon.so.0`.
- On Wayland, `libwayland-client.so.0`.
- On X11, `libxcb.so.1`, `libX11.so.6`, `libX11-xcb.so.1`, `libXcursor.so.1`, `libXi.so.6` and `libxkbcommon-x11.so.0`.

A desktop install normally has all of these. The install command checks for them, shows the command that installs what's missing (dnf, apt, pacman or zypper), and asks before running it.

## What the installer does

It downloads the release, checks it against the release's `SHA256SUMS.txt`, and installs the app for your user, in `~/.local`. A running copy is closed and started again.

Then it offers to set up access to the monitor. That needs your password once (on openSUSE, and on Debian with a root account, root's), through sudo or, without it, pkexec. It loads the `i2c-dev` kernel module now and at every start, and adds a udev rule, `/etc/udev/rules.d/60-thinkvision-i2c.rules`, that lets the logged-in user reach the graphics card's display channels.

Without a terminal, for example in a script, it never asks and never uses sudo; it prints the commands instead.

## Install by hand

Download `thinkvision-control-<version>-linux-x64.tar.gz` from [Releases](https://github.com/MrErrorSan/thinkvision-control/releases), then, with your version in place of 0.0.9:

```bash
tar xzf thinkvision-control-0.0.9-linux-x64.tar.gz && ./thinkvision-control-0.0.9-linux-x64/install.sh
```

To uninstall, see the [guide](guide.md#uninstall).

## System setup

When something gets in the way, **Settings → System setup** in the app shows a card for it. A button fixes what the app can fix; otherwise the card says what to do. There are cards for:

- no access to the monitor, or the `i2c-dev` module not loaded;
- no access to the laptop screen's brightness;
- NVIDIA's driver not offering the monitor's control channel;
- the `ddcci` kernel driver, KDE's PowerDevil or another app controlling the monitor at the same time;
- no system tray, such as on GNOME without the AppIndicator extension;
- a desktop that doesn't let apps register shortcuts.

## Shortcuts on Wayland

Under Wayland, apps can't register shortcuts themselves. **Settings → System setup** lists the commands to add to your desktop's own shortcuts:

- **GNOME:** Settings → Keyboard → Custom Shortcuts
- **KDE Plasma:** System Settings → Keyboard → Shortcuts → Add New → Command or Script

For example, `thinkvision-control --step brightness=+5`. See the [command line](command-line.md) for the rest.
