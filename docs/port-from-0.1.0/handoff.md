# Handoff: 0.0.9, the port of 0.1.0 onto any-monitor (updated 24 Dec 2026)

Where the work stands, so the next session can carry on. The plan, its task list and the decision log are in
[plan.md](plan.md); the audit is in [audit.md](audit.md). It ships as **0.0.9**: the last released tag is v0.0.8.

## State

Saad approved the release on 24 Dec. `feature/any-monitor` goes into `main` and is tagged `v0.0.9`; the tag builds a
draft release. After publishing, submit 0.0.9 to winget with a new description: it has 0.0.7, described for the
P32p-20 only.

| Wave | Commit | State |
|---|---|---|
| 0 CI, toolchain | `9ebad96` | Done |
| 1 safety, DDC, platform | `374f2b3` | Done |
| 2 engine, store, packaging | `7e3234e` | Done |
| 3 command line, reply channel | `facd808` | Done |
| 4 app behaviour | `1dab70b` | Done |
| 5 Linux setup pass | `b2253f9` | Done |
| 6 localisation | `1f407db`, `a3bdf9c` | Done, with the fixes from the port check |
| 7 release | `c76b04a`, `13689b8`, `6b35b37` | Version, release notes, README, install scripts, screenshots and the final review are done |

Saad tested the app on Fedora with niri and KDE before the last fixes.

## The final review (24 Dec)

Three fresh reviews of the whole diff: engine and DDC, app and window, platform and packaging. What was fixed:

- **Linux, AMD card with DisplayPort:** the app could bind the wrong one of the connector's two I²C buses and never reach
  the monitor. It now takes the one that answers with the monitor's EDID. Not tried on an AMD card yet.
- A monitor that answers "maximum 0" for brightness no longer gets 0 written to it.
- The stop after three failed writes counts writes only, and "Try again" or waking the PC ends it.
- Saving a named control keeps a hand-edited `profile.user.json` that has a typo (as `.bak`) and reads one with a BOM.
- One unreadable old file no longer stops the rest of the 0.0.8 files from being copied.
- A monitor first seen through a DisplayLink dock or Miracast works once it's on a direct cable (Windows).
- Leaving safe mode asks for the capability list again; another display's banner no longer sticks on "Checking…".
- Screen readers hear which setting and which display a slider belongs to.
- The Linux installer closes a running copy and starts it again; the uninstaller removes the link handler and the
  PowerDevil setting; that setting is in a file of its own.

## Tests on hardware

Done on 24 Dec with the installer built from `13689b8`: updating over a running 0.0.8 on Windows, settings in the 0.0.8
format carrying over, and the HP E243 and the laptop screen. No record yet of these with the final build:

- **Windows, P32p-20:** brightness, input, Day and Night. Home-PC has the 0.1.0 test build installed; remove it first.
- **Fedora, niri and KDE:** the tray after login, its icon on a light panel, the indicator, the setup cards, KDE's
  "Keyboard → Shortcuts" path, installing over a running copy, and a DisplayPort monitor on an AMD card if there is one.

The installers come from a manual run of the Release workflow (it makes a draft only for a tag). Merge, tag and publish
only when Saad asks.

## Left open, smaller

- two identical monitors without serial numbers on NVIDIA under Linux;
- a refused manual Day/Night is only a toast;
- keyboard focus is lost when a row is expanded;
- an elevated and a normal copy can run at once;
- a Day/Night change applied to the laptop screen right after waking may be taken for the brightness keys, when "follow
  the laptop" is on (suspected, not seen);
- a few untranslated words: "Input 0x..", "Wireless" and some setup phrases;
- unused code: a command-line run that turns into the open app (`controller.rs`), `cli::format` and `cli::parse_url`.

Known and accepted: text already on screen (card notes, finder status, setup results) switches language only at its
next refresh; `--get` sent to the open app shows English values on the OSD.

## Things to know

- **Local builds:** the PC used on 24 Dec has a native MSVC Rust 1.100, so `cargo test` and `cargo clippy` run directly.
  `cargo test` doesn't rebuild the program in `target/debug`; run `cargo build -p tvc-app` before trying it. The Linux
  and macOS parts only compile in CI.
- **Catalogs:** `python -I scripts/extract-rust-strings.py` rewrites `translations/tvc.pot`; a test fails when a catalog
  misses an entry. The `#:` line numbers in the `.po` files are out of date, which is harmless.
- **Home-PC's monitors:** P32p-20 over DisplayPort works; the Dell 1909W behind an HDMI-to-VGA adapter never answers
  DDC/CI (0xC0262582), which is expected. 0.1.0 is installed there per machine, the any-monitor build per user.
- **Line endings:** source files are CRLF in this checkout; `.po`/`.pot` are LF (`.gitattributes`).
