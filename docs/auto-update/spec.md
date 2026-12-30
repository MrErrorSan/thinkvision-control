# Auto-update: spec

Status: design approved by the owner on 30 Dec 2026. Checked against the code the same day, and corrected. Built the same day; what needs administrator rights still has to be tried. Mode: normal change. The technical contract is in
`crates/updater/README.md`. Windows only; on Linux nothing changes.

## In short

Once a week the app checks GitHub, downloads an update in the background and verifies it. A small button beside **Check now**
says it is ready. **The next time the app starts, it is updated.** **Restart now** is there for people who don't want to wait. If
the new version won't start, the old one comes back.

## Decisions

| # | Decision | Why |
|---|---|---|
| D1 | Download quietly, install at the next start | It never interrupts |
| D2 | A check once a week, on by default. A switch turns it off for good | |
| D3 | GitHub signs releases after the owner's approval. The app trusts two keys: a daily one and a backup | Signing works from any PC. The cost: whoever takes over the GitHub account can push an update. Changed 2026-12-30, see [Releasing](#releasing-an-update) |
| D4 | GitHub builds the setup. The owner can try that file before approving it | |
| D5 | **New installs are for one user** | The app needs no administrator rights to run, and then it updates without a prompt |
| D6 | **A copy installed for the whole PC stays that way,** and asks when the user presses **Update now** | Moving it would leave two copies, or lose shortcuts and settings of other users |

## What the user sees

A small button beside **Check now** in Settings → About, only while there is news. A click opens a panel.

| When | Button | Panel | Tray menu |
|---|---|---|---|
| An update is downloaded | Download arrow | "ThinkVision Control 0.1.0 is ready. It will be installed the next time ThinkVision Control starts." **Restart now**, **What's new** | "Restart to update to 0.1.0" |
| The same, installed for the whole PC | Download arrow | "ThinkVision Control 0.1.0 is ready. Windows will ask for an administrator." **Update now**, **What's new** | "Update to 0.1.0" |
| After an update | Check mark | "ThinkVision Control was updated to 0.1.0" **What's new** | |
| It didn't work | Exclamation mark | "ThinkVision Control 0.1.0 didn't install. You still have ThinkVision Control 0.0.9." **Try again**, **Download** | |

The first click never restarts the app. The cross hides the button for that version. No Windows notification or question.

Settings → About gets **Update automatically** (On / Off), and the version with the result of the last check and **Check now**. Off means
the app never checks by itself. A failed automatic check says nothing.

## Rules

- A whole-PC copy never shows an administrator prompt at start, only after the user's own click. Refusing the prompt changes
  nothing: the update stays ready. Afterwards the app runs as the normal user again.
- **Neither an update nor a setup run by hand makes a second copy.** Without `/ALLUSERS` or `/CURRENTUSER`, the
  setup updates the copy it finds, for one user or for the whole PC. If it finds none, it asks, and recommends one user.
  `install.ps1` always passes one of the two. (Changed on 30 Dec 2026: it was to start itself again with `/ALLUSERS`, but Inno
  Setup refuses to start itself. Its own way to find the installed copy comes with that question on a new PC.)
- `tvc.exe` always has the same version as the app. Both are kept and put back together, also when the setup fails halfway.
- **Command-line verbs never install or wait for an update.** Only a normal start of the app does;
  `thinkvision://open` is one. The flags that the setup passes are handled before the command line is read and are never forwarded.
- **An update leaves the shortcuts alone:** a deleted one stays deleted, and a failed update removes none.
- **An update for the whole PC closes the app for every signed-in user,** because Windows can't replace a program that runs.
  Another user opens it again. (Added on 30 Dec 2026: such an update would have failed.)
- New text can be translated like the rest.
- A version that failed isn't tried again by itself. Try again, or a newer version, is.
- Each version can read the settings of every earlier version that had the updater.
- The setup installs the program files last, and keeps the old ones until the new version reports that it runs. After 30 seconds
  without that, it puts them back.
- **The app itself keeps a copy of `settings.json` before an update, and the old version puts it back** after a failed one. An
  elevated setup may run as another administrator, whose settings folder is a different one.
- Going back to a version from before the updater passes it only `--startup`, because it refuses flags it doesn't know.
- Pre-releases are never offered.
- A copy the setup didn't install doesn't update itself. Neither does one built without keys in `update-keys.txt`.

## Releasing an update

*Changed 2026-12-30, at the owner's request:* GitHub signs, because the owner works on several PCs. Before, only the owner's PC could.

1. Push the tag. GitHub builds the setup and makes a draft, and the run then waits for the owner.
2. Try the draft's setup on any PC. `scripts/release.ps1 <version>` installs it the way the updater does.
3. Approve the run on GitHub, also from a phone. It checks that the draft still has the setup it built, signs it, uploads
   `update.json`, publishes, and checks that apps can read it.

A bad release is marked as a pre-release and replaced by a higher version.

**The keys.** The daily key and its password are secrets of the GitHub environment `release`, which only runs for version tags and
after the owner's approval. The owner keeps a copy of both keys. If the daily key is lost or stolen, the backup key takes its
place in the secrets; installed copies already trust it.

## Done when

- **A1** With a newer release, the app downloads it in the background and shows the button and tray line.
- **A2** Installed for one user, the next start installs it with no click and no prompt. Started with Windows, it stays in the tray.
- **A3** Restart now does it at once, and the window comes back with "was updated".
- **A4** Installed for the whole PC, only Update now asks for an administrator, and the app runs as the normal user afterwards,
  also when another administrator's password was used.
- **A5** Settings, shortcuts and `thinkvision://` links are kept.
- **A6** A changed `update.json`, a wrong key, another app's file, the same or an older version, or a changed setup is never
  installed.
- **A7** A lost connection, a damaged file or a setup that fails leaves the old version working, and it never says "updated".
- **A8** For both kinds of install: if the new version crashes or hangs at start, the old one, `tvc.exe` and the settings are back within a minute, and the
  panel says so.
- **A9** With the switch off, the app goes online only for Check now.
- **A10** With no internet, the app starts and works as before and shows no error.
- **A11** Opening the app while its setup runs doesn't break the update.
- **A12** An update that skips versions works.
- **A13** The release run refuses a draft whose setup changed and a key that apps don't trust. `release.ps1` refuses a test
  build and a version that didn't start.
- **A14** The Linux build works as before.
- **A15** Running the new setup by hand over a whole-PC copy updates that copy and makes no second one.
