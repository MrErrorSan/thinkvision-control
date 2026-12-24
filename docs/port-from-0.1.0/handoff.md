# Handoff: porting 0.1.0 onto any-monitor (updated 24 Dec 2026)

Where the work stands, so the next session can carry on. The plan, its task list and the decision log are in
[plan.md](plan.md); the audit is in [audit.md](audit.md).

## State

Branch `feature/any-monitor`. Nothing is tagged or released.

| Wave | Commit | State |
|---|---|---|
| 0 CI, toolchain | `9ebad96` | Done |
| 1 safety, DDC, platform | `374f2b3` | Done |
| 2 engine, store, packaging | `7e3234e` | Done |
| 3 command line, reply channel | `facd808` | Done |
| 4 app behaviour | `1dab70b` | Done |
| 5 Linux setup pass | `b2253f9` | Done |
| 6 localisation | `1f407db` | Done, plus the fixes below, **not committed yet** |
| 7 release | — | Not started, apart from the draft [release notes](../releases/0.1.0.md) |

CI on `1f407db` is green on Windows, Linux and macOS (the first macOS run). Saad tested the app on Fedora with niri and
KDE. The uncommitted fixes have only been checked on Windows: the Linux-only lines (tray wait, indicator placement)
haven't been compiled yet, so CI has to pass before the release.

## The check of the port (24 Dec)

Every audit row marked Bring was checked against the code. Fixed after it, uncommitted (decisions 28-34 in the plan):

- the four wave 6 review findings (stored suggestion text, brand labels, log language, screen reader names), and
  wrong words in the es, zh_CN, de and fr catalogs;
- leaving safe mode reads the capability list it skipped;
- a command-line run no longer uses up a crash marker; `--get` doesn't give old values while asleep; a shortcut can't
  answer a command-line verb;
- Linux: the tray waits for a tray host, the indicator is placed again once its window exists, and the NVIDIA card
  no longer shows for a monitor that works or that only lacks permission.

Left open, smaller:

- the tray icon's colour on a light panel on Linux (LNX-07);
- KDE Plasma 6 has another path to custom shortcuts than the text says;
- two identical monitors without serial numbers on NVIDIA under Linux;
- a refused manual Day/Night is only a toast;
- keyboard focus is lost when a row is expanded;
- a `settings.json` locked by another program at start gives the defaults;
- an elevated and a normal copy can run at once;
- a write's late result can answer the next command;
- a few untranslated words: "Input 0x..", "Wireless" and some setup phrases.

Known and accepted: text already on screen (card notes, finder status, setup results) switches language only at its
next refresh; `--get` sent to the open app shows English values on the OSD.

## Then: wave 7 (release)

- Decide whether `release.yml` keeps "(preview)" and the pre-release flag.
- Version 0.1.0 in the workspace `Cargo.toml` (and the lock).
- README pass: `--version`, `--display` brand matching, Language, Linux setup cards. Re-shoot screenshots.
- A KISS review of the whole diff since `0e99fa8`, then one final review.
- Live test with the CI build, on Windows: `--list`, `--get`, `--step` and back on the P32p-20; `--get bogus` exits 2;
  `--display lenovo`; a verb to the open app; the window on both monitors (Dell banner, All displays, Monitor tab);
  focus and Tab in dialogs; the OSD on the changed monitor; switch the language. On Linux: the tray after login, the
  indicator, the setup cards.
- Tagging and releasing only when Saad asks.

## Things to know

- **Local builds:** the PC used on 24 Dec has a native MSVC Rust 1.100, so `cargo test` and `cargo clippy` run directly.
  `cargo test` doesn't rebuild the program in `target/debug`; run `cargo build -p tvc-app` before trying it.
- **Catalogs:** `python -I scripts/extract-rust-strings.py` rewrites `translations/tvc.pot`; a test fails when a catalog
  misses an entry. The `#:` line numbers in the `.po` files are out of date, which is harmless.
- **Home-PC's monitors:** P32p-20 over DisplayPort works; the Dell 1909W behind an HDMI-to-VGA adapter never answers
  DDC/CI (0xC0262582), which is expected. 0.1.0 is installed there per machine, the any-monitor build per user.
- **Line endings:** source files are CRLF in this checkout; `.po`/`.pot` are LF (`.gitattributes`).
