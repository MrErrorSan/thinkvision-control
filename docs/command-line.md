# Command line and links

[Back to the README](../README.md)

For scripts, launchers and Stream Deck. If the app is open, it runs the command, and the command line still gets the output and exit code.

```bash
thinkvision-control --preset night          # or day
thinkvision-control --input this            # hdmi, dp, usbc, this
thinkvision-control --step brightness=+10   # or contrast=-5
thinkvision-control --get all --json        # brightness, contrast, input, colour-mode, all
thinkvision-control --list                  # the displays attached to this PC
thinkvision-control --version
thinkvision-control --help
```

| Option | What it does |
|---|---|
| `--preset day\|night` | Applies the Day or Night preset |
| `--input hdmi\|dp\|usbc\|this` | Switches the input; `this` is this PC's input |
| `--step brightness\|contrast=+N\|-N` | Changes brightness or contrast by N, up to 100 |
| `--get brightness\|contrast\|input\|colour-mode\|all` | Prints the current values |
| `--list` | Prints the attached displays |
| `--display <name>\|all` | Which display to act on: its name or id, part of its name (`e243`), or its brand (`hp`), as long as only one matches. Without it, the display chosen in the app |
| `--json` | Prints the result as JSON |
| `--startup` | Starts in the tray, without a window |

A laptop's own screen has only brightness.

## Windows: use `tvc` in scripts

`thinkvision-control.exe` is a windowed program, so cmd and PowerShell don't wait for it and drop its exit code. `tvc` is installed next to it, takes the same arguments, waits for the result, and passes on the output and exit code:

```powershell
& "$env:LOCALAPPDATA\Programs\ThinkVision Control\tvc.exe" --get all
```

That is its folder when the app is installed for your account only. Installed for everyone on the PC, it's `$env:ProgramFiles\ThinkVision Control\tvc.exe`; so it is after 0.0.9 or older, also once updated.

A command never installs an update and never waits for one. Only opening the app does.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | OK |
| 1 | Monitor not found |
| 2 | Bad argument, or value out of range |
| 4 | Not supported |
| 5 | The monitor isn't answering or is asleep, or the app is in safe mode |
| 8 | Timed out |

With several displays, it's 0 only when every one succeeded.

## Links

The same commands as links, for anything that can open one:

```text
thinkvision://open
thinkvision://preset/night
thinkvision://input/this
thinkvision://step/brightness/+10
thinkvision://get/all
```
