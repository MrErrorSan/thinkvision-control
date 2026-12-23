# Any monitor, several monitors: spec and plan

Status: approved by Saad on 23 Dec 2026, with the app name unchanged. Mode: normal change. Mock: [round 2](mocks/b-all-displays-r2.html)
([round 1](mocks/index.html), [what changed](mocks/FLAWS.md)).

## What is wrong today

The app opens exactly one monitor: the one in its only built-in profile, `LEN62A2` / `P32p-20`
([main.rs](../../crates/tvc-app/src/main.rs), [p32p20.json](../../crates/tvc-core/src/profile/p32p20.json)).
It never lists what is plugged in, so any other monitor gives "ThinkVision P32p-20 isn't connected".

Checked on the HP E243 over HDMI with the read-only probe:

| Probe | Result |
|---|---|
| Looking for `LEN62A2`, as the app does | `NotFound`, 2 of 2 runs |
| Looking for `HPN3469`, the HP | Connected, 2 of 2 runs: brightness 90/100, contrast 80/100, input HDMI |
| The laptop's own panel | No DDC/CI (error 0xC0262589) |

The cable, port, driver and monitor are fine. No monitor write was tested.

Removing the name check alone would be unsafe. The same code can mean different things: colour mode 0x0B is
"sRGB" on the Lenovo and "User" in the MCCS standard, and 0xEA is Dynamic Contrast on the Lenovo and unknown on the HP. The
saved capability list, named hidden settings and backups are also one shared file set, so a Lenovo backup could be
restored onto the HP.

## Decisions

1. **Layout:** B, round 2. Approved 23 Dec.
2. **App name:** stays **ThinkVision Control** for now, because it is published on winget under that name (Saad, 23 Dec). The mocks' "Display Control" title does not apply.
3. **What shortcuts control:** the display chosen in the app by default, with "All displays" and "Display under the pointer" as settings.

## Goals and limits

- Goals: any external DDC/CI monitor works without a profile; several work at once; no brand in the app's text apart from the app's own name.
- Not included: the laptop panel's brightness, a profile editor, moving or arranging displays.
- Never: write a vendor code whose meaning isn't known for that model, or apply one display's data to another.

## Acceptance

- **A1** The HP E243 is found and named "HP E243"; brightness, contrast, input and colour mode work.
- **A2** The P32p-20 keeps every control, label and saved setting it has now.
- **A3** A monitor without a profile gets the standard MCCS controls it advertises, with standard labels. Vendor codes stay read-only until named.
- **A4** The dropdown lists every external display with its state. The choice is remembered, and plugging or unplugging updates the list without a restart.
- **A5** Two identical monitors appear as two entries and are controlled separately.
- **A6** *(replaced 23 Dec by B1 to B9 of [the laptop spec](../laptop-screen-and-monitor-library/spec.md))* The built-in panel is listed but can't be chosen, with the reason.
- **A7** Presets, "this PC" input, capability list, named settings and backups are stored per display. Existing files move to the P32p-20 only.
- **A8** *(changed 23 Dec)* In All displays each category (brightness, contrast, colour, input, monitor settings) has one control and opens to show one per display. The shared slider moves every display and keeps the difference between them, because equal percentages don't look equally bright. A display that doesn't answer doesn't block the others.
- **A9** Shortcuts, tray and automatic Day/Night follow the target in Settings. An input shortcut the display lacks says so on screen.
- **A10** Apart from the app's own name, no brand or model appears in general text, including the finder and the DDC/CI help. Model names come from the monitor or its profile.
- **A11** The command line gets `--list` and `--display <name>`. Without `--display` it uses the chosen display.

- **A12** *(added 23 Dec)* While looking, or with nothing connected, the controls stay visible and disabled, without values.
- **A13** *(added 23 Dec)* The Monitor tab always shows controls. In All, a setting only one display has names that display. Factory reset is always per display.
- **A14** *(added 23 Dec)* Day and Night brightness and contrast are set per display, by slider or from what's on now. A display seen for the first time starts with Day as it looks now and Night at 30 %.
- **A15** *(added 23 Dec)* A display Windows sees but that doesn't answer says "DDC/CI looks off" with one line on where to turn it on *(changed 23 Dec from numbered steps: the banner was too big; the README keeps the detail)*; its controls stay visible and disabled. While the window is open the app rechecks every 5 s, and the controls turn on by themselves.
- **A16** *(added 23 Dec)* Every display shows how it is connected and offers the inputs it advertises.

**Limits behind these**

- The app can't turn DDC/CI on: with it off, the monitor ignores all commands, including that one. A dock, adapter or KVM can look the same from the PC, so the text says "looks off".
- Shared colour modes are Warm, Neutral, Cool and Custom, mapped to each display's nearest mode. Modes only some displays have are in the opened list. Unknown modes are never guessed.

## How it gets built

1. **List displays** (`tvc-ddc`: `lib.rs`, `dxva2.rs`, `linux/`, `macos/`): return id, name, connection, built-in or not. The id is the EDID id plus a hash of the serial; displays of one model without serials are numbered in port order (changed 2026-12-23 from the device path, which changes when a cable moves). A link opens by that id.
2. **Profiles as data** (`tvc-core/profile.rs`, new `profile/generic.json`): choose by EDID id, else generic. Each profile maps its colour modes to the shared names. `p32p20.json` stays as the Lenovo's own.
3. **Storage per display** (`store.rs`, `crash.rs`): `displays/<id>/` for each file set, with the move from A7. Old files are copied, not deleted.
4. **One engine per display** (`engine.rs`, `main.rs`, `controller.rs`): the existing worker already handles one monitor, so run one each and tag its events with the display id.
5. **Window, tray, shortcuts, command line** (`view.rs`, `ui/*.slint`, `osd.rs`, `cli.rs`): the chosen mock, then text and README.

Steps 1 to 3 come first and in order; the build is inline.

## Tests and checks

- Repro first: with only an HP attached, the app picks it. Fails today.
- Keep: profile choice and generic labels (A3), vendor codes blocked on an unknown model (A3), files never cross displays and migration (A7), two identical ids (A5), All with one silent display and kept differences (A8).
- `cargo test --workspace`, then the real app on the HP: move brightness and put it back, unplug and replug.
- The Lenovo has to be reconnected to confirm A2, and both together for A4 and A8.
- Linux and macOS can't be run on this PC, so they stay untested on hardware, as today.
