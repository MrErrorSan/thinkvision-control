---
name: Port the useful parts of release/0.1.0 onto feature/any-monitor
overview: Bring 0.1.0's verified fixes, CI, packaging, the tvc console program, the reply channel, Linux setup and the five languages onto any-monitor, in any-monitor's design, and release it as 0.1.0.
todos:
  - id: w0-ci
    content: ci.yml (test + clippy -D warnings --locked on Windows, Linux, macOS), rust-toolchain.toml 1.100.0, --locked and a pinned toolchain in release.yml and the build scripts, size wording. Fix what Linux/macOS clippy reports (APP-25).
    status: completed
    wave: 0
  - id: w1-safety
    content: Parser and write rules. CORE-01/02/03/04 (parser side), 08, 09, 23; Profile.verified; mccs extras (input names, no FF in 0x60, parse warnings).
    status: completed
    wave: 1
  - id: w1-ddc
    content: DDC backends. DDC-01, 02, 03 (Linux side), 04, 06, 07, 10, 11; Linux EACCES retry (LNX-12); panel ignores ddcci backlights (LNX-04).
    status: completed
    wave: 1
  - id: w1-platform
    content: Platform and hotkeys. PLAT-01..05 (+ installer AppMutexName), CLI-01, CLI-02, APP-12, 13, 20.
    status: completed
    wave: 1
  - id: w2-engine
    content: Engine, store, crash marker, clock. CORE-05/06/07/10..22/24..27, DDC-03 (engine side), write_gate, read-only after 3 failures, pause_until, log prefix, ConnectReading, per-process marker, settings-0.0.8.json.
    status: completed
    wave: 2
  - id: w2-packaging
    content: tvc-launch crate (tvc.exe), cargo-about notices (keep hipp), GPL-3 text, release notes file, .iss HKU uninstall, Linux install.sh/uninstall.sh/udev/.desktop, subset-font reorder, README build/uninstall/libs.
    status: completed
    wave: 2
  - id: w3-cli
    content: Command line and reply channel. APP-01/02/06, N5, F1 (--display matches the brand), DDC-08 app side, reply channel (APP-03/07, N1), exit codes from the open app.
    status: completed
    wave: 3
  - id: w3-app
    content: App behaviour in any-monitor's UI. APP-09/10/11/14/15/16/18/21/22/24, N4, CORE-08 callers confirm.
    status: completed
    wave: 4
  - id: w5-linux
    content: Linux setup pass. privileged.rs (one pkexec prompt) + Fix buttons, cards for NVIDIA/ddcci/backlight/tray host/other DDC tools, zbus, arboard, app id, Wayland activation, OSD focus (LNX-01..13).
    status: completed
    wave: 5
  - id: w6-i18n
    content: Localisation. tvc_core::i18n, Language setting, bundled Slint translations, wrap every string, extraction scripts, es/zh_CN/fr/de catalogs merged from 0.1.0.
    status: completed
    wave: 6
  - id: w7-release
    content: Version 0.0.9, release notes, README, screenshots, final review (KISS included), live test of the CI-built installers on Windows and Fedora.
    status: in_progress
    wave: 7
---

# Plan: port the useful parts of release/0.1.0

Approved by Saad on 23 Dec 2026, with every recommendation in [audit.md](audit.md#your-calls). Item ids (CORE-xx, APP-xx…) are
the audit's. Source for each fix: `git show release/0.1.0:<path>` and `git diff main release/0.1.0 -- <path>`.

## Goal

- Every audit row marked **Bring** is in any-monitor, with tests, and works in any-monitor's UI.
- any-monitor's screens, layout and multi-display model stay as they are. Nothing of 0.1.0's UI comes back.
- CI is green on Windows, Linux and macOS after every wave.
- The result ships as 0.0.9 (changed 24 Dec from 0.1.0).

## Decisions (from the audit's calls)

1. Localisation comes back, last. Brand-profile labels aren't translated.
2. **Verified = the monitor has its own model profile** (`MODELS`, today the P32p-20). Brand and generic layers don't count.
   On any other monitor: an Enum write needs a value list from the monitor; unnamed E0–FF are never written; firmware
   (0x04 ASCII) isn't shown. Factory reset stays allowed when the capability list names it, after confirmation.
3. The reply channel is ported into any-monitor's `instance.rs`.
4. No `--yes`. The command line, hotkeys and links switch input at once; the window asks first (CORE-08 guards every
   other path). *(Changed 23 Dec: hotkeys no longer ask; decision log 1.)*
5. Linux setup pass, after everything else. *(24 Dec: Saad tested the app on Fedora with niri and KDE, so it no longer
   ships as untested.)*
6. Version 0.1.0. *(24 Dec, Saad: it ships as **0.0.9**, the version after the last released tag, v0.0.8. "0.1.0" in this
   folder names the branch the fixes came from.)*

## Pinned contracts

- `Profile` gains `pub verified: bool`, true only on the `MODELS` branch of `ProfileStore::new`.
- `safety::evaluate(def, caps, code, value, max, confirmed, verified: bool) -> Decision`. w1-safety updates the call
  sites in `engine.rs` mechanically (nothing else there).
- Input (0x60) from Set or Step returns `NeedsConfirmation` unless `confirmed`. The callers decide: the window asks; hotkeys,
  the command line, `thinkvision://` links and this PC's input pass `confirmed: true` *(changed 23 Dec from "hotkeys
  ask": see decision log 1)*.
- `MonitorCapabilities` keeps `supports` and `allows_value`. `allows_value` checks the values listed in **every**
  occurrence of a code (CORE-02); the union is still shown.
- Exit codes stay `0 1 2 4 5 8` as in `cli.rs`. Code 2 also means a bad argument. A verb handed to the open app returns
  that app's exit code and output (w3-cli).
- The data layout stays `displays/<id>/` (any-monitor's). Nothing reads 0.1.0's `monitors/`.

## Target files

- [crates/tvc-core/src/mccs.rs](../../crates/tvc-core/src/mccs.rs), [safety.rs](../../crates/tvc-core/src/safety.rs), [profile.rs](../../crates/tvc-core/src/profile.rs): w1-safety
- [crates/tvc-ddc/src/](../../crates/tvc-ddc/src/), [crates/tvc-core/src/display.rs](../../crates/tvc-core/src/display.rs) (no-DDC flag): w1-ddc
- [crates/tvc-app/src/platform/](../../crates/tvc-app/src/platform/) (except `brightness_keys.rs`), [crates/tvc-core/src/hotkey.rs](../../crates/tvc-core/src/hotkey.rs), `.iss` mutex line: w1-platform
- [engine.rs](../../crates/tvc-core/src/engine.rs), [store.rs](../../crates/tvc-core/src/store.rs), [crash.rs](../../crates/tvc-core/src/crash.rs), [clock.rs](../../crates/tvc-core/src/clock.rs): w2-engine
- `crates/tvc-launch/` (new), [packaging/](../../packaging/), [scripts/](../../scripts/), `.github/workflows/release.yml`, `about.toml`, `about.hbs`, README packaging sections: w2-packaging
- [cli.rs](../../crates/tvc-core/src/cli.rs), [main.rs](../../crates/tvc-app/src/main.rs), `platform/instance.rs`, [controller.rs](../../crates/tvc-app/src/controller.rs) CLI paths: w3-cli
- [controller.rs](../../crates/tvc-app/src/controller.rs), [view.rs](../../crates/tvc-app/src/view.rs), [state.rs](../../crates/tvc-app/src/state.rs), [osd.rs](../../crates/tvc-app/src/osd.rs), [ui/](../../crates/tvc-app/ui/): w3-app

## Steps

**Wave 0 (inline, blocking).** Add `ci.yml` from 0.1.0, adapted to any-monitor's crates. Add `rust-toolchain.toml` (1.100.0,
clippy). Use `--locked` and an explicit toolchain in `release.yml` and the build scripts. Cargo.toml's size comment
becomes "a target, not a limit", and `make-windows-setup.ps1` warns above 10 MB. Push, then fix every Linux and macOS
clippy finding (`#[cfg]` gates, mostly in `url_scheme.rs`, `monitor_events.rs`, `brightness_keys.rs`, `panel/*`).

**Wave 1 (3 agents, disjoint).**
- *w1-safety:* take 0.1.0's `mccs.rs` tokenizer and parser and keep any-monitor's B16 rule (one bad list costs only its
  code). Then add the `writable` intersection, the hard floor (0xCA, 0xD6, unnamed E0–FF when not verified), 0x60
  confirmation and the Enum-without-values rule from decision 2. Leave out 0.1.0's `SupportLevel` and `ReadOnly` levels.
- *w1-ddc:* `packet::is_null_message` and the 3-null limit; macOS writes once; Linux writes actions and input once; caps
  limit 8192 with an error; `join::pick_physical` for DDC-06; the Linux connector-bus binding where discovery knows it;
  a no-DDC flag on `Found` for INDIRECT_* and Miracast; EDID checksum, CTA name and natural connector sort; EACCES retry;
  `panel/linux.rs` skips `ddcci*`.
- *w1-platform:* 0.1.0's `paths()`/private tmp, FIRST_PIPE_INSTANCE plus an owner check, read deadline and size cap, a
  per-user-SID mutex (the same name in `.iss`), `exe_path()`, Linux default hotkeys, REQUIRED_MODS, setup facts on a
  worker with a 30 s cache, Login Items only when turned on, the raw-pointer device-type read. Don't take 0.1.0's
  reply-channel parts of `instance.rs` yet (w3-cli).

**Wave 2 (2 agents, disjoint).**
- *w2-engine:* port the fixes listed in the todo from 0.1.0's `engine.rs`, `store.rs`, `crash.rs` and `clock.rs` into
  any-monitor's engine (per display, profile layers, `Suggested`). The per-process marker is
  `risky-operation-pid-<pid>.txt` in the display folder, with `left_over(dir, is_alive)`. The app-side pid check is a
  small `platform::process_alive` (allowed in this task). Keep `settings-0.0.8.json` once, before the first rewrite of
  a 0.0.8 file.
- *w2-packaging:* copy `crates/tvc-launch`, add it to the workspace, build and ship `tvc.exe`. cargo-about with
  `about.toml`/`about.hbs`: the notices list hipp next to the crates. Copy 0.1.0's `.iss` HKU uninstall, install.sh and
  uninstall.sh, udev, `.desktop`, and the subset-font reorder. README: build packages, runtime libraries, glibc, Uninstall,
  `tvc`, notices, keeping any-monitor's wording.

**Wave 3 (1 agent).** *w3-cli:* `cli::parse -> Result<Parsed, CliError>`, `--version`, a usage line on stderr and exit 2,
keeping `--list` and `--display`. `--display` also matches the EDID maker's brand ("lenovo", "dell"). A timeout prints a
TimedOut line or JSON; a cold read gets 20 s. The reply channel: 0.1.0's `wire.rs` reply format and the `instance.rs`
request/reply, so a verb handed to the open app returns its exit code, output and `--json`, and `--get` goes to the open
app instead of opening the monitor itself. A busy app answers "busy" and the caller retries. When `displays()` can't list
(DDC-08), say so.

**Wave 4 (1 agent).** *w3-app:* the APP rows in the todo, in any-monitor's widgets. The OSD shows on the changed display's
screen, and with several displays on the screen under the pointer. A progress line during the capability read. A disabled
card says why. Live regions on toast, banner and status. The dialog keeps focus inside and queues a second question.
Readable log lines plus `Start`, `CLI <args>: exit N` and `Exit N`. Every Range write logs "verified".

**Wave 5 (1 agent).** *w5-linux:* 0.1.0's `privileged.rs`, the card set and package-manager table from `setup.rs`, fitted
to any-monitor's Settings → System setup; `dbus.rs` (zbus) replacing `gdbus`/`busctl`; arboard; `set_xdg_app_id`;
activation tokens; the OSD as a notification where a compositor won't place windows.

**Wave 6 (inline).** *w6-i18n:* copy `i18n.rs` and its tests, the `Language` setting, `sys-locale` and bundled Slint
translations. Wrap every string in `.slint` (`@tr`) and Rust (`tr`/`trf`). Run the extraction scripts, msgmerge 0.1.0's
catalogs and machine-draft the new entries. CLI output stays English. Brand labels aren't wrapped.

**Wave 7 (inline).** Version 0.1.0 in Cargo.toml, `docs/releases/0.1.0.md` written for any-monitor, README pass, re-shot
screenshots, a KISS review of the whole diff (the 88986b1 rules), one final review, and a live test.

## Execution

Waves 1 and 2 run as parallel agents. Their write sets are disjoint (above), and each agent gets its rows from the audit,
the pinned contracts and the 0.1.0 sources. Waves 0, 6 and 7 are inline. Waves 3, 4 and 5 are single agents in
sequence: they share `controller.rs`. After each wave: reconcile, a spec check by one fresh reviewer (missing, extra or
wrong, against the wave's audit rows), one fixer, then a commit.

## Tests

Bug fixes start with a repro test that fails on the current code. Where one exists, it's taken from 0.1.0's
`docs/plans/verification/verify_tests.rs` or 0.1.0's test modules. Kept tests extend the existing files in
`crates/tvc-core/src/tests/`, `tvc-ddc` and `tvc-app`.

- **keep** P40w-20 capability string parses with F7 nested; a second `60(...)` doesn't widen writable values (CORE-01, 02).
- **keep** 0x60 Set and Step need confirmation; Step moves only through listed inputs (CORE-08, 27).
- **keep** 0xCA/0xD6 are blocked even if a profile allows them; E0–FF unnamed and value-less Enums are blocked unless
  verified; the P32p-20 is unchanged (CORE-09, 23, decision 2).
- **keep** corrupt cache → live read and no writes until read; restore order and continue-past-kept; drag expiry;
  coalesce stops at a Set; all-Unsupported → NotResponding; settings BOM, missing Day, unreadable → no save; overlay
  skips one bad entry; backup pruning and fallback; the per-process marker survives another process (CORE-05..27).
- **keep** null reply → Unsupported after 3; caps over 1024 bytes; natural connector sort; EDID checksum (DDC-01, 04, 11).
- **keep** Linux default hotkeys; Shift-only rejected (CLI-01, 02).
- **keep** bad argument → exit 2; `--version`; `--display lenovo` matches; forwarded verb returns its exit code (w3-cli).
- **keep** the i18n catalog coverage test; CLI output stays English (w6).
- Presentation (banner text, live regions, focus) is checked by running the app, not with unit tests.

## Commit points

One commit per wave on `feature/any-monitor` (Saad's working branch), each pushed so CI runs on all three systems. No
Claude attribution trailers. Nothing is tagged or released until wave 7, and only when Saad asks.

## Verification

- During a wave: the targeted tests only, through the local mirror (`scratchpad/check.sh +1.100.0 test -p <crate>`).
- End of each wave: `check.sh +1.100.0 test --workspace`, `check.sh +1.100.0 clippy --workspace --all-targets -- -D
  warnings`, then CI green on Windows, Linux and macOS.
- Live, on Home-PC after waves 3, 4 and 7: install the CI build. `--list`, `--get`, `--step` and back on the P32p-20;
  `--get bogus` exits 2; `--display lenovo`; a verb to the open app returns its result; the window on both monitors
  (the Dell's banner, All displays, the Monitor tab).

## Open questions

- macOS behaviour can't be tried on hardware here. It ships compile-checked, tested by CI and reviewed only. *(24 Dec:
  Linux came off this line; Saad tested the app on Fedora with niri and KDE.)*
- *(Closed 24 Dec: 0.0.9 drops "(preview)" and the pre-release flag.)*
- Translations are machine-drafted. Native-speaker review is up to Saad.

## Decision log (AFK, 23 Dec 2026)

Saad approved the plan and went AFK. Calls made on their behalf, highest review value first:

1. **Hotkeys and links switch input without a dialog; only the window asks.** Decision 4 and the pinned contract said
   "the window and hotkeys confirm". A dialog from a background shortcut is awkward, and 0.1.0 also let hotkeys and
   `thinkvision://input` links switch directly. So every deliberate path passes `confirmed: true`: the window after its
   dialog, this PC's own input, shortcuts, links and the command line. The engine's new check (CORE-08) still stops an
   unconfirmed input write from any other path, such as Step. _Confidence: medium._ Changes if Saad wants hotkeys to ask.
   Blast radius: one line in `switch_input`.
2. **Brightness and contrast stay writable after a basic read** (write gate, CORE-07). 0.1.0 allowed no writes until a
   full capability list was read. any-monitor falls back to "basic capabilities" when the list can't be read but
   brightness and contrast answer live, and that keeps working, also in safe mode without a cache. A list synthesised
   from a profile never unlocks writes, so factory reset can't come from it. _Confidence: medium._ Changes if
   Saad wants safe mode to be read-only. Blast radius: `write_gate` in `engine.rs`.
3. **A one-shot run answers "busy" to every forwarded launch, a plain open included** (N1). The launch keeps
   retrying and starts the app itself once the one-shot run has quit. Turning the one-shot run into the open app instead
   left it running for ever; the live run reproduced that hang and confirmed the fix. _Confidence: high._ Costs a plain
   open up to about 1.5 s of waiting while a command runs.
4. **A forwarded command waits 25 s for its answer (`REPLY_WAIT`); an unanswered or refused request counts as busy**
   and is retried every 250 ms for up to 30 s, then exits 8. Plain-text CLI errors now go to stderr; `--json` errors
   stay on stdout. A copy older than this change never answers, so a new launch reports "busy" against it.
   _Confidence: medium._ Changes if scripts read errors from stdout. Blast radius: `failure()` in `controller.rs`.
5. **Late answers from an earlier command are dropped**: results are counted only while a display still owes one, once
   per display, and the forwarded `--get` re-read carries its job number. _Confidence: high._
6. **A timed-out write with `--json` answers `{"ok":false,"kind":"TimedOut",…}`** like its own result; a read answers
   `{"error":…}`. _Confidence: high._
7. **`--display` also matches the brand** (`lenovo`, `dell`) when no name or id fits; several matches exit 2 with the
   list. `profile.rs` (`brand()`) and `demo.rs` were touched outside wave 3's own files for this. _Confidence: high._
8. **Linux: a DRM folder with no connectors means "can't list displays"** (DDC-08, NVIDIA without KMS), exit 1 for
   `--list` and one-shot runs; the open app writes it to the log once. _Confidence: high._
9. **XDG activation hand-off for a forwarded open on Wayland moved to w5-linux.** _Confidence: high._
10. **The OSD follows the changed display's screen on Windows only** (APP-16). Linux and macOS keep showing it on the
   primary monitor: there is no screen-for-display mapping there yet, and Wayland won't let an app place windows anyway
   (w5-linux shows it as a notification where needed). The shortcut editor's keyboard-layout fix (APP-15) is
   Windows-only for the same reason; elsewhere it keeps the US shifted-digit fallback. A small `tvc_ddc::work_area` was
   added because the Windows monitor code already lives in tvc-ddc. _Confidence: medium._ The first OSD on a screen
   with a different scale can be sized off once. Needs the live test on both monitors.
11. **Automatic Day/Night remembers its last phase per display in settings.json (`LastAppliedPhase`)**, so a start in
   the same phase changes nothing (APP-09). Changing the mode or times drops the saved phase, so the next start applies
   again. A display that refused the preset is tried again at the next start. _Confidence: high._
12. **A second question while a dialog is open waits its turn** and opens on the next event-loop turn, so its Cancel
   takes focus again (APP-24; the spec check caught the same-turn version keeping the old focus). _Confidence: high._
13. **Restore-backup and automatic Day/Night failures stay toasts** (APP-18 left them out): neither has a card to hold
   a note, and Day/Night often runs with the window closed. _Confidence: medium._
14. **Known small gap:** if the Monitor tab's button has keyboard focus when that tab disappears, Ctrl+1/2/3 need a click
   first. Left as is; it needs a display to vanish while its tab button is focused. _Confidence: high._
15. **Linux app code was compile-checked by CI only.** This PC can't build the app for Linux (fontconfig needs a
   C toolchain). The new Linux files were type-checked in a scratch crate against the locked zbus, arboard and winit;
   the Linux lines inside `controller.rs`, `main.rs` and `osd.rs` only by Linux CI and two reviews. Nothing Linux-side
   has run on real hardware. _Confidence: medium._
16. **The OSD's window hook now really applies** (no focus, no taskbar button). It matched on the window title, which
   Slint sets only after the hook runs, so it never fired on any system; it now uses 0.1.0's "creating the OSD" flag.
   On Windows the OSD showed without taking focus in a live run. _Confidence: high._ macOS gets `with_active(false)`
   too, untested.
17. **The Linux built-in screen probes write access**, and writes its own brightness back through logind once to see
   whether that path works, so the backlight card can say it's blocked (0.1.0's behaviour). The screen then says
   "Brightness changes are blocked. See Settings → System setup". _Confidence: medium._
18. **The NVIDIA card needs no DRM connectors, or a connected external display without its own I²C bus**, plus the
   driver loaded. "NVIDIA loaded and a monitor not found" alone would have fired on hybrid laptops. _Confidence: medium._
19. **The udev rule gains 0.1.0's two backlight lines (video group)**; the backlight Fix adds the user to `video`. A
   tarball install applies them from the next boot. _Confidence: high._
20. **A Wayland activation token is passed only by a plain open**, in a file next to the lock (0.1.0's way), so the
   request line keeps the wave 3 format. _Confidence: high._
21. **`libudev-dev` dropped from CI, the release build and the README.** `cargo tree -i udev` shows nothing builds it on
   Linux; 0.1.0 dropped it too. _Confidence: high._ A Linux build failure asking for libudev would mean it's back.
22. **"0.0.8 settings" means a `settings.json` without a `Displays` key**, and it's copied once to
   `settings-0.0.8.json` before the first rewrite. On Home-PC that also catches 0.1.0's own file, which is harmless.
   _Confidence: high._
23. **Older saved shortcuts stay on Linux.** The new Linux defaults (CLI-01) apply only to fresh settings; saved
   Ctrl+Alt+F1–F3 shortcuts aren't rewritten. _Confidence: medium._ Migrating them could clobber a user's own choice.
24. **Linux setup cards can appear one refresh late** (setup facts now come from a background thread, APP-12). 0.1.0
   re-refreshed after 1.5 s; that is controller work, moved to w5-linux. _Confidence: high._
25. **APP-25 (Linux clippy) moved from wave 0 into w1-platform.** CI found it in `monitor_events.rs` and `url_scheme.rs`,
   which w1-platform owns. _Confidence: high._ Only the order changes.
26. **macOS CI has never run.** On waves 0, 1 and 2 GitHub never assigned a macOS arm64 runner ("capacity
   constraints"); Windows and Linux passed every time. Kept `macos-latest` rather than switching to another runner
   label; the macOS job is re-run at the end. _Confidence: medium._ macOS-only compile or clippy errors are possible
   until it runs. The wave 2 Release dry run (cargo-about, Inno Setup, tvc.exe, Linux tarball) passed.
27. **Local checks use a per-agent mirror (`CHECK_NAME`)** so parallel agents don't overwrite each other's builds. Costs
   about 11 GB of disk per agent under `target/lld-*` (68 GB free). _Confidence: high._ Delete `target/lld-*` to reclaim.

## Decision log (24 Dec 2026: wave 6 and the port check)

28. **A name or label from a brand layer or the user is marked as "own" and shown as written**; everything else goes
   through `tr`. One label at a time, so a brand list can mix with the standard names. _Confidence: high._
29. **A suggestion's description isn't stored.** It's built from the brand when shown, so it follows the language.
   Overlays that already hold a stored one show it as it is. _Confidence: high._
30. **Each write result carries its English text for the log** (`WriteResult::log`) next to the one shown.
   _Confidence: high._
31. **"Built-in display" is translated only where it's shown.** The log, `--list` and `--display` keep the English name.
   _Confidence: high._
32. **A command-line run leaves a crash marker for the app**, which shows the safe mode banner. Until the app has
   opened once, every command-line run on that display is in safe mode too (it skips the risky capability read;
   ordinary changes still work). _Confidence: medium._
33. **`--get` through the open app exits 5 while the monitor is asleep or the PC is locked**, instead of giving old
   values. _Confidence: high._
34. **Linux: the tray waits for a tray host** (every 2 s; the window opens after 60 s without one), and closing the
   window quits when there is none. The NVIDIA card needs a monitor that wasn't reached, and changes entry 18. Both
   compile only on Linux, so CI checks them first. _Confidence: medium._
35. **Linux: of a connector's two I²C buses, the one that answers with the monitor's EDID is used**, else the DisplayPort
   AUX one. That AMD cards have both is from memory of the kernel, not seen on a machine. _Confidence: medium._ A
   connector with one bus works as before.
36. **A brightness or contrast whose maximum is 0 counts as unsupported.** Otherwise every change to it would be written
   as 0. _Confidence: high._
37. **The Linux installer closes a running copy and starts it again**, and the PowerDevil fix has its own file
   (`thinkvision-no-ddcutil.conf`) instead of the user's `override.conf`. _Confidence: medium._ Neither has run on Fedora.
