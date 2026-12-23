# Laptop screen control and layered monitor profiles: spec and plan

Status: built 23 Dec 2026: the laptop part (B1 to B9, B19, B20; tested on Windows only) and the layered profiles (B10 to
B16). Open: B18. Mode: normal change. Builds on
[Any monitor, several monitors](../multi-monitor/spec.md); no new mock, because it uses the approved layout.

## Your calls

1. **Profiles come in layers; names come from hipp.** Decided by Saad, 23 Dec, replacing the plan for a separate
   community download. [hipp](https://github.com/herostrat/hipp) is under the MIT licence, so its names ship in the app
   with credit. [ddccontrol-db](https://github.com/ddccontrol/ddccontrol-db) is under GPL version 2, which can't be
   merged with this app's GPL 3 downloads (my reading, not legal advice). It is only used to check our layers; nothing
   from it is copied or shipped.

   `Global → Brand → Family or model → What the user named`

   A model we tested by hand (the P32p-20) stands alone and ignores its brand.
2. **"All displays" includes the laptop screen** for brightness, and keeps its difference from the others. Decided by
   Saad, 23 Dec.

## Goals and limits

- **Laptop:** the built-in screen's brightness works in the same places as any other display's.
- **Profiles:** the global profile does most of the work, and a brand file holds only what differs.
- **Not included:** contrast, colour or input for the laptop screen (there is no standard way to set them); uploading or
  downloading profiles over the internet; the 379 MB [linuxhw EDID collection](https://github.com/linuxhw/EDID), which
  describes screens but not their settings.
- **Never:** guess what a code means, or send a monitor a setting it doesn't say it has.

## What I checked

**Laptop.** Windows reports this laptop's panel (`AUODF87`) at 93 %, with 101 levels. Setting it worked and was
confirmed by Windows' own reading. It is a documented Windows call ([WmiSetBrightness](https://learn.microsoft.com/en-us/windows/win32/wmicoreprov/wmisetbrightness-method-in-class-wmimonitorbrightnessmethods)).

**Monitor data.** Downloaded and counted on 23 Dec:

| Source | Licence | What it has | Use |
|---|---|---|---|
| ddccontrol-db (`a278ef3`) | GPL-2.0 | 484 files, 464 for an exact model | Checking only |
| [hipp](https://github.com/herostrat/hipp) (`4bb4a7d`) | MIT | Code tables for 13 makers, mostly per brand | The brand layers |

464 is not the number to advertise:

- 139 of those models add nothing to the standard controls the app already has.
- Others rely only on old brand-wide lists, such as one Samsung list shared by many models.
- After removing those, and settings such as power and reset, **about 220 models gain something**. 119 of the 230
  before the final filter are Dell; HP has 5 and Lenovo 3.
- **Neither of your monitors is in it** (P32p-20, HP E243).

**How far a brand goes.** Among 240 models with settings of their own, a brand's private codes mean the same on its other
models in 94 % of cases for Dell and 91 % for LG; most others have too few models to tell. Of 24 private codes used by
two or more brands, 1 means the same everywhere, so brands are not merged.

**A brand can be wrong for a model.** hipp's Lenovo table calls colour mode `0x0F` "DCI-P3" and `0x01` "sRGB". On the
P32p-20 they are BT.709 and DCI-P3. So the Lenovo layer has no colour mode names.

**Before and after,** with the app's own code on 307 capability strings
([check-profiles.py](../../scripts/check-profiles.py)):

| | Global only, before | With layers |
|---|---|---|
| Capability strings the app can't read | 8 | 0 |
| Monitors with every listed input named right | 63 of 77 | 73 of 80 |
| Suggested settings that match / contradict / can't be compared | – | 26 / 0 / 17 |

hipp may share some sources with ddccontrol-db, so the match is not fully independent.

## Acceptance

**Laptop screen**

- **B1** The built-in screen can be chosen in the list and has a working brightness slider. This replaces A6 of the
  earlier spec.
- **B2** With only the laptop screen, the app is usable and no longer says that no display was found.
- **B3** Contrast, colour, input and the Monitor tab don't appear for it. One line says why: "Laptop screens only offer
  brightness."
- **B4** It works in All displays (if call 2 is yes), Day/Night, automatic Day/Night, shortcuts, tray, on-screen
  indicator and command line.
- **B5** Changing brightness with the laptop's keys or in Windows moves the app's slider within 5 seconds while the
  window is open.
- **B6** After a change the app reads the value back. If it didn't change, the app says so.
- **B7** If the system offers no brightness control for the panel, it stays in the list, disabled, with the reason.
- **B8** The app never sets a laptop screen to a level that can turn it off. On Linux, where 0 can mean off, the lowest
  is 1 %.
- **B9** On an upgrade, an external display is still the one chosen first. A laptop screen is chosen first only when it
  is alone.
- **B19** *(asked by Saad 23 Dec)* Settings has "Brightness keys", off by default. When on, a change of the
  laptop screen's brightness made outside the app moves every monitor by the same amount, and each keeps its difference.
  Changes the app makes itself don't. Windows only for now.
- **B20** *(asked by Saad 23 Dec)* The same setting listens to keyboards that send the standard USB brightness codes.
  While no laptop screen is on (a desktop PC, or the lid closed), each press moves every monitor by 10, and holding the
  key repeats. While one is on, Windows changes it for the same key and B19 moves the monitors, once.

**Profiles in layers**

- **B10** A Dell, HP, Lenovo, LG or Samsung monitor shows its brand's names for inputs, colour modes and picture modes.
  Every other monitor gets the global profile.
- **B11** The most specific layer wins: what the user named, then the model or family, the brand, the global profile.
  The P32p-20 stays exactly as it is.
- **B12** Only codes and values the monitor itself lists are shown. If it lists a value that a brand's table doesn't
  have, that table isn't used for the code, because the monitor uses the code in another way.
- **B13** Brand files never contain power, resets, menu lock, service or firmware codes.
- **B14** A brand's private settings appear under "Suggested settings" and can't be changed, from the window or the
  command line, until the user chooses "Try…". "Stop using suggested settings" undoes that and keeps what the user named.
- **B15** The finder fills in a suggested name for a code that has one.
- **B16** One list the app can't read in a capability string costs only that code. Before, the monitor was left with
  brightness and contrast.
- **B18** *(open)* Someone confirms the HP E243's picture modes on the monitor. Its list fits HP's table; it also reports
  mode 0, which it doesn't list and the table calls "Text".

## Decisions

1. **The laptop panel is another kind of link.** It answers the same requests as a monitor and offers one control,
   brightness, so presets, shortcuts and groups work without a second path. Alternative: a separate laptop slider, which
   would duplicate all of that.
2. **System interfaces:** WMI on Windows. On Linux, `/sys/class/backlight` for reading and the login service (logind)
   for setting, so no admin rights are needed. On macOS, Apple's private DisplayServices, because there is no public one.
3. **Brand files are written by hand from hipp,** not converted by a script: five files, and only settings with plain
   on/off or list values. Alternative: convert everything, which brings in service and lock codes that need review anyway.
4. **The brightness keys are followed, not taken over** (B19). Laptop firmware and Windows usually handle those keys
   before an app can. So the app waits for Windows' brightness event, which also comes from the Windows slider, battery
   saver and adaptive brightness. At the laptop's 0 or 100 % the keys cause no event, so the monitors stop there too.
   A keyboard's keys (B20) are heard through raw input: HID consumer page, codes 0x6F and 0x70. Not covered: keyboards
   that only talk to their maker's software, and ones that send F14/F15 instead.
5. **Brand names apply at once, brand settings only after "Try…".** A wrong name for a standard setting is a nuisance; a
   write to a private code that means something else can be worse.

## How it gets built

1. **Panel link** (`tvc-ddc`: new `panel` module per system; `lib.rs` `open`): find the panel by its device path, then
   read, set and read back.
2. **App support for the panel** (`state.rs`, `view.rs`, `controller.rs`, `cli.rs`, `demo.rs`, `ui/pages.slint`): make it
   selectable, hide what it lacks, add a laptop-only demo scene, and update the texts.
3. **Layers** (`tvc-core/profile.rs`, `profile/brands/*.json`): merge order, the fit rule (B12), `Suggested` and accepting.
4. **Capability strings** (`mccs.rs`): B16.
5. **App** (`view.rs`, `controller.rs`): the Suggested settings group, the question and the way back.
6. **Checker** (`scripts/check-profiles.py`, `tvc-core/examples/profiles.rs`), credits and licence files in each package.

## Tests and checks

- Keep: the panel offers only brightness (B3); a failed read-back is reported (B6); the lowest level on Linux (B8);
  which display is chosen first (B9); layer order, with the P32p-20 unchanged (B11); a table that doesn't fit isn't used
  (B12); no risky code in a brand file (B13); a suggestion works only while accepted (B14); an unreadable list (B16).
- On this laptop: change the panel's brightness and restore it, use the brightness keys with the window open, then move
  the panel and the HP together.
- `cargo test --workspace`, clippy, and a release build.
- **Can't be checked here:** Linux and macOS panels, and every Dell, Samsung and LG monitor. We own none of them.

## Assumptions

- Windows' adaptive brightness may move the panel after the app sets it. The app shows the new value and doesn't fight
  it. To be confirmed on this laptop.
- The panel can be matched between Windows' display list and its brightness service. The ids look the same here; laptops
  with two built-in screens are untested.
