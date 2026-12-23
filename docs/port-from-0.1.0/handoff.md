# Handoff: porting 0.1.0 onto any-monitor (stopped 24 Dec 2026)

Where the work stands, so the next session can carry on. The plan, its task list and the decision log are in
[plan.md](plan.md); the audit is in [audit.md](audit.md).

## State

Branch `feature/any-monitor`, pushed to `origin`. Nothing is tagged or released.

| Wave | Commit | State |
|---|---|---|
| 0 CI, toolchain | `9ebad96` | Done |
| 1 safety, DDC, platform | `374f2b3` | Done |
| 2 engine, store, packaging | `7e3234e` | Done |
| 3 command line, reply channel | `facd808` | Done, CI green (Windows, Linux) |
| 4 app behaviour | `1dab70b` | Done, CI green (Windows, Linux) |
| 5 Linux setup pass | `b2253f9` | Done, CI green (Windows, Linux) |
| 6 localisation | last commit | **Committed with four review findings still open** (below) |
| 7 release | — | Not started, apart from the draft [release notes](../releases/0.1.0.md) |

macOS CI has never been given a runner (queued on every run). Re-run it before the release.

Checks on the last commit, run locally with the scratchpad wrapper (Windows only): workspace tests pass (app 71,
core 214 plus `tests/cli_english.rs`, ddc 35); clippy `--workspace --all-targets -D warnings` is clean; `cargo metadata
--locked` is fine. CI on Linux has not seen wave 6 yet.

## Next: finish wave 6 (review findings, not fixed yet)

1. **An accepted suggestion stores translated text.** `profile.rs:400` builds the description with
   `trf("Other {0} monitors have this. Not confirmed on yours", …)`; `accept()` → `save_overlay` → `to_entry` writes it
   to the overlay JSON. Store English (or no generated description) and translate when shown.
2. **Brand-profile labels get translated when they match a catalog entry** (hp "Movie", "Night", dell "Custom", …; 78
   collide). The decision is that brand labels stay English. `tr()` runs on every `def.name` and value/input label in
   view.rs (541, 543, 547, 580, 587, 676, 950), engine.rs (1065, 1434-1436), safety.rs and controller.rs dialogs. Mark
   defs and labels that came from a brand layer and skip `tr` for them; test that a brand label stays English with
   German selected while a generic.json label is translated.
3. **Some log lines are translated.** controller.rs:1277 logs `result.message` (translated on the engine thread for
   window, hotkey, tray and schedule writes); controller.rs:1151 logs a translated `"{0} can't be changed."`. Logs
   must stay English.
4. **Screen readers hear the English setting name** on per-display rows: controls.slint 617, 647, 660 use
   `root.data.key`; use the translated name.

Small ones: es "Component" is drafted as "Componentes" (tvc.po 1653-1661), should be "Componente". And `act` calls
`report_missing` for every origin (controller.rs:893): only `Origin::Cli` should add a line to a command-line job.

Known and accepted: text already on screen (card notes, finder status, setup results) switches language only at its
next refresh; `--get` sent to the open app shows English values on the OSD.

After the fixes: spec check, full local check, add the wave 6 decisions to the plan's decision log, commit, push,
watch CI.

## Then: wave 7 (release)

- Version 0.1.0 in the workspace `Cargo.toml` (and the lock).
- Review [docs/releases/0.1.0.md](../releases/0.1.0.md) (drafted for any-monitor; check it against the final code).
- README pass: `--version`, `--display` brand matching, Language, Linux setup cards. Re-shoot screenshots.
- A KISS review of the whole diff since `0e99fa8`, then one final review.
- Live test on Home-PC with the CI build: `--list`, `--get`, `--step` and back on the P32p-20; `--get bogus` exits 2;
  `--display lenovo`; a verb to the open app; the window on both monitors (Dell banner, All displays, Monitor tab);
  focus and Tab in dialogs; the OSD on the changed monitor; switch the language.
- Re-run the macOS CI job.
- Tagging and releasing only when Saad asks.

## Things to know

- **Local builds:** this PC has no MSVC or gcc. The wrapper lives in the session scratchpad (`check.sh`, rustcw,
  lld flags). The scratchpad may be gone after a reboot; if so, rely on CI, or `cargo test -p tvc-core`, which builds
  natively.
- **Disk:** each `target/lld-*` folder is about 11 GB; delete them to reclaim space.
- **Installed app:** 0.1.0 is installed per machine in `C:\Program Files\ThinkVision Control`; the any-monitor CI build
  was installed per user beside it. Uninstalling 0.1.0 needs admin. 0.1.0's user data was backed up to the old
  session's scratchpad.
- **Monitors here:** P32p-20 over DisplayPort works; the Dell 1909W behind an HDMI-to-VGA adapter never answers
  DDC/CI (0xC0262582), which is expected.
- **Line endings:** source files are CRLF in this checkout; `.po`/`.pot` are LF (`.gitattributes`).
