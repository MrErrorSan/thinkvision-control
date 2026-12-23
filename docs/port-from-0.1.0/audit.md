# What release/0.1.0 has that feature/any-monitor doesn't: audit and proposal

Status: approved by Saad on 23 Dec 2026, with every recommendation under [Your calls](#your-calls). The work is in
[plan.md](plan.md). Mode: normal change (selective port).

`feature/any-monitor` is the next release. `release/0.1.0` is deprecated. This compares what 0.1.0 added over 0.0.8 with
what any-monitor has, and proposes what to bring over. **any-monitor's UI and UX stay as they are.** Only fixes and
features come across, rebuilt in any-monitor's design. Nothing reverts to 0.1.0's screens.

How this was checked: four read-only passes compared every item in 0.1.0's
[verified issue register](https://github.com/MrErrorSan/thinkvision-control/blob/release/0.1.0/docs/plans/2026-11-14-issues.md),
its Linux review and every commit after it with the code on any-monitor (69ff5f9). Any-monitor's CI build was then
installed on Home-PC and run against both monitors.

## In short

- **0.1.0's engine and parser fixes are almost all missing.** Of 27 core issues, 1 is fixed, 6 are partly fixed and 20 are
  still there. They matter more now: any-monitor's `generic.json` gives every unknown monitor factory reset, input and
  language, and allows writes that 0.1.0 kept to verified monitors only.
- **The UI-side fixes are mostly in already.** Any-monitor's rewrite already fixed the Monitor-tab rebuild, stale values,
  hard-coded model text, input names and the Day/Night CLI bug.
- **The platform layer is untouched since 0.0.8** (`instance.rs`, `autostart.rs`, `setup.rs`, `hotkey.rs`, …), so every
  platform, security and Linux issue is still open. Most 0.1.0 fixes there copy across almost as they are.
- **Large features missing:** localisation (5 languages), Linux setup from the app (one password prompt), the `tvc`
  console program, CI with 3-OS clippy, third-party licence notices.
- **0.1.0 never shipped.** Winget has 0.0.7, and v0.1.0 was never tagged. So the next release can be called 0.1.0, and
  0.1.0's data layout (`monitors/<id>/`) needs no migration: it exists only on this PC.

## Live check on Home-PC (23 Dec)

Any-monitor's CI build (run 51366700689) was installed per user. 0.1.0 is still installed for all users in
`C:\Program Files\ThinkVision Control`. Removing it needs an admin prompt.

| Check | Result |
|---|---|
| `--list` / `--list --json` | Both monitors listed, with ids `LEN62A2-1b9612fb` and `DELA03D-d929fb0a` |
| `--get all --display p32p` | brightness 0, contrast 20, DisplayPort, Neutral. Exit 0 |
| `--step brightness=+10`, then `-10` | 0 → 10 → 0, each write verified by read-back (A2 part) |
| The Dell through the HDMI-to-VGA converter | "DELL 1909W isn't responding. DDC/CI may be off", exit 5. The capability read fails (`0xC0262582`). 0.1.0 read its capability list once in November, but no value read ever worked |
| `--display lenovo` / `--display dell` | **New finding F1:** `lenovo` isn't found, because the monitor's name is "ThinkVision P32p-20". 0.1.0 had the same gap |
| `--get bogus` | Opens the window instead of failing (APP-01, reproduced) |
| Log | `Cli Some(16) None: Ok …`, debug formatting (APP-22, reproduced) |
| Settings | 0.1.0's `settings.json` was read and left unchanged |
| The "Turn on DDC/CI" banner (Saad) | Too big: 5 lines of steps. **Shortened** to the title plus one line (`view.rs`, spec A15); not built yet |

Not checked yet: the window itself (All displays, the Dell's "looks off" card and its 5 s recheck, the Monitor tab), and
unplugging and replugging.

## The items, with a proposal for each

**Proposal** is **Bring** (port it), **Skip** (don't), or **You** (your call, listed under
[Your calls](#your-calls)). Effort is S (under an hour), M (a few hours) or L (a day or more). Line numbers refer to
any-monitor's working tree.

### Safety: what may be written to a monitor (tvc-core)

These are the reason to port at all. A wrong write can switch the input, reset the monitor or change its OSD language.

| ID | Still on any-monitor | Effort | Proposal |
|---|---|---|---|
| CORE-08 | An input switch (0x60) from Set or Step needs no confirmation (`safety.rs:182`) | S | Bring. The callers (window, hotkey, CLI) then pass the confirmation |
| CORE-27 | A Step on input adds a raw number and lands on whatever code is next (`engine.rs:944`) | S | Bring: step only through the listed inputs |
| CORE-09 | No hard floor: 0xCA/0xD6 are protected only by profile JSON; unnamed E0–FF could be written | S | Bring the floor. The 0x04 part follows call 2 |
| CORE-23 | An Enum code listed without values accepts any value. `generic.json` makes 0x14, 0xDC, 0xCC and 0x60 Enums on every monitor | S | Bring, gated by call 2 |
| CORE-07 | A corrupt capability cache leads to synthesised capabilities that allow a factory reset on any monitor | S | Bring `write_gate`: no writes until a real capability list has been read |
| CORE-02 | A second `60(...)` in a capability string replaces the first; real inputs become "out of range" | M | Bring (parser) |
| CORE-05, 25 | A restore writes brightness before colour mode, stops at the first refusal, and restores the OSD language | S | Bring |
| DDC-03 | A refused input write can go out up to 20 times on Linux (4 × 5 retries) | S | Bring: write actions and input once |
| DDC-02 | macOS sends every write twice, 10 ms apart: an input switch or reset can happen twice | S | Bring |

### Reliability: engine, parser, store (tvc-core)

| ID | Still on any-monitor | Effort | Proposal |
|---|---|---|---|
| CORE-01, 03, 04 | Parser: a nested list drops the code silently. 3-digit tokens, NUL bytes, `vcp (` and a bad `model(` are fatal. Error positions are wrong. Fake "firmware" on non-Lenovo monitors | M | Bring 0.1.0's `mccs.rs`, keeping any-monitor's B16 change. Firmware shown only per call 2 |
| CORE-06 | A corrupt `capabilities.txt` blocks the live read for good in CLI runs and safe mode. The cache write isn't atomic | S | Bring |
| CORE-10, 11 | A drag with no end freezes polling for that control; coalescing can reorder a Set | S | Bring |
| CORE-12 | One crash marker per display, shared by the app and CLI runs: one process clears the other's | M | Bring (per-process marker) |
| CORE-13, 21 | A dead engine is silent; a thread that can't start panics (the hotplug path) | S | Bring |
| CORE-14 | A monitor that answers "unsupported" to everything shows as connected | S | Bring |
| CORE-15, 16 | Settings: a BOM, a missing Day/Night or a read error resets everything. One bad entry drops the whole user profile overlay, which now also holds accepted suggestions | S | Bring |
| CORE-17, 26 | Backups are never pruned; a corrupt newest backup isn't skipped | S | Bring |
| CORE-18 | Shutdown waits 1 s, but an input switch takes 1.5 s | S | Bring |
| CORE-19 | The colour-mode lock note is hard-coded in the engine | S | Bring |
| CORE-20 | The UTC offset is frozen at start (wrong after DST) | S | Bring |
| CORE-22, 24 | The capability re-read is never retried; the ~2.3 s read repeats on every reconnect | S | Bring |
| Extras | Read-only after 3 failed writes; per-engine log prefix and thread name; `pause_until` (waits wake on shutdown) | S | Bring |
| Extra | `--get brightness` reads only brightness (APP-23, `ConnectReading`) | M | Bring |

### DDC backends (tvc-ddc)

| ID | Still on any-monitor | Effort | Proposal |
|---|---|---|---|
| DDC-01 | The null reply `6E 80 BE` isn't recognised on Linux and macOS: about 50 tries, then "lost" | S | Bring |
| DDC-04 | Capability strings cut at 1024 bytes on Linux and macOS, without a warning | S | Bring |
| DDC-06 | Windows pairs device ids and physical monitors by index (cloned displays) | S-M | Bring |
| DDC-07 | Linux, with no connector-to-bus link: "first that answers" wins | M | Bring |
| DDC-08 | Linux returns "no displays" when it can't list (NVIDIA without KMS) | M | Bring, within any-monitor's `displays()` |
| DDC-10 | DisplayLink, Miracast and virtual screens are treated as DDC monitors | S | Bring (a no-DDC flag) |
| DDC-11 | EDID checksum unchecked; name read only from the base block; `DP-10` sorts before `DP-2`, which now decides the numbering of identical monitors | S | Bring |
| DDC-12 | Linux reads every bus's EDID on every connect, without flock | M | You decide later. It conflicts with the full scan that makes NVIDIA work today |
| DDC-05, 09 | – | – | Already fixed by any-monitor's redesign |

### Platform, security, hotkeys (tvc-app/platform, tvc-core/hotkey)

| ID | Still on any-monitor | Effort | Proposal |
|---|---|---|---|
| PLAT-01 | Without `XDG_RUNTIME_DIR`, every Linux user shares `/tmp/CoreFxPipe_tvc-cmd` (squatting, dropped commands) | S | Bring |
| PLAT-02, 03 | The Windows pipe can be squatted; one slow client blocks the listener | S-M | Bring |
| PLAT-04 | Mutex per session but pipe per user (`runas` does nothing) | S | Bring, with the installer's `AppMutexName` |
| PLAT-05 | Linux autostart can point to "…(deleted)" after an update | S | Bring |
| CLI-01 | Default Linux shortcuts Ctrl+Alt+F1–F3 switch to a text console; Ctrl+Alt+arrows switch workspaces | S | Bring |
| CLI-02 | Shift-only global shortcuts are accepted | S | Bring |
| APP-20 | `WM_DEVICECHANGE` reads the struct before checking its type (undefined behaviour) | S | Bring |
| APP-25 | Clippy fails on Linux and macOS for Windows-only items; the new `brightness_keys.rs` and `panel/*` are unchecked | S | Bring (comes with CI) |
| APP-12, 13 | Linux setup checks run on the UI thread; macOS opens Login Items on every start | S | Bring |

### App behaviour (tvc-app), fitted to any-monitor's UI

| ID | Still on any-monitor | Effort | Proposal |
|---|---|---|---|
| APP-01, 02, N5 | A bad argument opens the window (live); no `--version` | M | Bring: exit 2 with a one-line message on stderr |
| APP-06 | A CLI timeout prints nothing, not even JSON | S | Bring |
| APP-03, 07, N1 | `--get` runs beside the open app (two processes talking DDC); a verb handed to the open app exits 0 with no output and no `--json`; overlapping runs | L | **You**, call 3 |
| APP-09 | Automatic Day/Night re-applies the preset on every start, undoing a manual change | S-M | Bring (save the last phase per display) |
| APP-10 | Ctrl+1/2/3 tab keys work only after something has focus | S | Bring |
| APP-11 | No live regions for toasts and status; dialogs don't trap focus | M | Bring, fitted to any-monitor's widgets |
| APP-14, 24 | "Try again" stacks timers; a second question while a dialog is open is dropped | S | Bring |
| APP-15 | The shortcut editor assumes a US keyboard | S | Bring |
| APP-16 | The on-screen indicator always shows on the primary monitor | M | Bring: show it on the changed display's screen. With All, on the screen under the pointer |
| APP-18 | No progress during the capability read; a disabled card gives no reason; some failures are only toasts | S-M | Bring, in any-monitor's card notes |
| APP-21, 17 | Comment "264x64" (the size is 320); "For example Over Drive" | S | Bring |
| APP-22, N4 | Debug-formatted log lines; no start, exit or CLI lines; only brightness logs "verified" | S | Bring |
| F1 (new) | `--display lenovo` / `dell` doesn't match "ThinkVision P32p-20" | S | Bring: also match the brand from the EDID maker code |
| APP-04, 05, 08, 19, CLI-03, CLI-04, N3 | – | – | Already fixed on any-monitor |

### Command line and the `tvc` program

| Item | Any-monitor | Effort | Proposal |
|---|---|---|---|
| `tvc.exe` console program (PLAT-06): cmd and PowerShell wait, and get output and exit codes | Missing; the app is a GUI program | S | Bring |
| `--yes` and exit code 3 for an input switch from the CLI | Missing | S-M | **You**, call 4 |
| JSON array for several displays; `--list`; `--display` | Has; `--list` exists only on any-monitor | – | Keep any-monitor's |
| `--input 1\|2\|3` slots; `thinkvision://display/<x>/…` links | Missing | S | Skip: any-monitor's `--input hdmi\|dp\|usbc\|this` plus `--display` covers it |

### Build, CI, packaging

| Item | Any-monitor | Effort | Proposal |
|---|---|---|---|
| `ci.yml`: tests and clippy `-D warnings --locked` on Windows, Linux and macOS | Missing (only `release.yml`) | S | Bring **first**, as the safety net. Expect Linux and macOS clippy fixes |
| `rust-toolchain.toml` 1.100.0, `--locked`, pinned toolchain in `release.yml`, 10 MB size warning ("a target, not a limit") | Missing | S | Bring |
| Third-party notices via cargo-about, GPL-3 text in every package | Missing | S-M | Bring, **keeping hipp's licence and credit**. 0.1.0 dropped hipp; any-monitor needs it |
| Release notes attached from `docs/releases/<version>.md` | Missing | S | Bring |
| PKG-02 `.desktop` absolute Exec; PKG-03 uninstaller cleans the user's HKCU, not the admin's; PKG-04 udev rule update, filtered trigger, sudo-else-pkexec, `uninstall.sh` | Missing | S-M | Bring, keeping any-monitor's generic wording |
| PKG-06 README build packages; font subsetter checks glyphs before saving | Missing | S | Bring (the reorder, not 0.1.0's glyph list) |
| `settings-0.0.8.json` kept before the first rewrite | Missing | S | Bring: 0.0.8 users upgrade straight to this release |
| Linux runtime libraries and glibc note in README (LNX-15, 16) | Missing | S | Bring |
| PKG-07 screenshots; PKG-08 winget | Re-shot on any-monitor; winget is set up | – | Re-shoot at the end |

### Linux

| Item | Any-monitor | Effort | Proposal |
|---|---|---|---|
| Setup cards with a **Fix** button: one pkexec password prompt; apt, dnf, zypper, pacman, xbps, apk; the app checks the result | 5 hint cards with commands to copy | M-L | **You**, call 5 |
| Cards for NVIDIA, ddcci, backlight permission, tray host, other DDC tools (LNX-01, 03, 04) | Missing | S each | Bring with call 5, or as copy-only hints |
| The laptop backlight can pick `ddcci*` before `intel_backlight` (LNX-04) | Present (`panel/linux.rs:17`) | S | Bring |
| zbus instead of `gdbus`/`busctl`, arboard clipboard, app id, Wayland activation, OSD focus (LNX-05..13) | Missing | M | **You**, call 5 (they come as one Linux pass) |
| udev ACL race: retry EACCES on new device nodes (LNX-12) | Missing | S | Bring |

### Localisation

| Item | Any-monitor | Effort | Proposal |
|---|---|---|---|
| `tvc_core::i18n` (.po parser, `tr`), Language setting, system-language pick, Slint bundled translations | Missing | S-M | **You**, call 1 |
| Wrapping every UI string (about 205 Slint strings and 150+ Rust messages) | 0 wrapped | L | With call 1, done last, once the text has settled |
| Spanish, Simplified Chinese, French and German catalogs | – | M | With call 1: about half of 0.1.0's entries carry over unchanged. About 150 to 250 new entries per language, machine-drafted, best reviewed by native speakers |

### Not brought over

- 0.1.0's UI: the "Together" page, the narrow layout and its tray experiments. Any-monitor's All displays view and layout
  stay.
- 0.1.0's architecture: `support.rs` (support levels), `identity.rs`, `hub.rs`, `wire.rs` and the `backlight/` module.
  Any-monitor has its own display ids, per-display engines, profile layers and `panel/`. The ideas are rebuilt in those
  where a row above says so.
- 0.1.0's data layout `monitors/<id>/` and its settings migration: 0.1.0 never shipped.
- Over-engineering removed in 88986b1: that code exists only on 0.1.0. A KISS review of any-monitor after the port is
  proposed instead.
- 0.1.0's release notes and README wording centred on the P32p-20. They get rewritten for any-monitor.

## Your calls

1. **Localisation.** Bring the 5 languages back? Recommended: **yes, as the last step** before release, because every other
   change rewrites UI text. Cost: about 2 days, plus native-speaker review if you want it. Brand-profile labels ("Movie",
   "Game", …) are treated like text from the monitor and **not translated**. Reversing it later means unwrapping
   every string.
2. **What "verified" means without support levels.** 0.1.0 allowed factory reset (0x04), value-less Enum writes and
   showing firmware only on a Verified monitor. Recommended: **verified = the monitor has its own model profile** (today
   the P32p-20; brand and generic layers don't count). Every other monitor gets reset only when its capability list
   names 0x04, after a confirmation, and Enum writes only to listed values. This is easy to reverse: one function.
3. **Answers from the open app (reply channel).** Today a CLI verb handed to the open app exits 0 with no output, and
   `--get` runs beside it. Recommended: **yes**, port the reply channel into any-monitor's `instance.rs`. Scripts, the
   Stream Deck and `tvc` depend on real exit codes. Cost: about a day; it's the largest single item.
4. **`--yes` for input switches from the command line.** Any-monitor switches at once (input is "Normal" in its
   profiles); 0.1.0 asked for `--yes` and exit 3. Recommended: **no `--yes`**. The command line is already deliberate,
   and CORE-08 still makes the window and hotkeys confirm. Cheap to add later.
5. **Linux setup from the app (pkexec Fix button and the Linux pass).** Recommended: **yes, but after everything
   else**, because none of it can be run on real Linux hardware here. It ships as untested, as 0.1.0 did. Cost: about
   1.5 days.
6. **Version number.** Recommended: **0.1.0**. It was never published, and winget has 0.0.7.

## Proposed order (becomes the plan once approved)

Each step lands with its tests and a commit on `feature/any-monitor`. CI runs on every push from step 1.

1. **CI and build:** `ci.yml`, toolchain pin, `--locked`, then fix whatever Linux and macOS clippy reports.
2. **Safety and parser:** CORE-02, 03, 05, 07, 08, 09, 23, 25, 27, DDC-02, 03, call 2.
3. **Engine, store and DDC reliability:** the rest of tvc-core and tvc-ddc.
4. **Platform and hotkeys:** PLAT-01..05, CLI-01/02, APP-20, 12, 13, LNX-12, the panel's ddcci pick.
5. **App behaviour and command line:** APP-01/02/06/09/10/11/14/15/16/18/21/22/24, F1, `tvc.exe`, call 3 (call 4 if yes).
6. **Packaging and docs:** notices (with hipp), installer and Linux install fixes, README.
7. **Linux setup pass** (call 5).
8. **Localisation** (call 1).
9. **Release check:** the window on both monitors, re-shot screenshots, release notes, version.

Can't be checked here: Linux and macOS on hardware; any monitor other than the P32p-20 (the Dell doesn't answer
through its converter; over its DVI input it probably would).
