# Known issues

[Back to the README](../README.md)

Small things known in 0.0.10. When one is fixed, take it off this list.

## To fix

- **Two identical monitors without serial numbers** on NVIDIA under Linux aren't handled properly yet.
- **Day or Night refused by the monitor:** when you switch by hand, only a short message says so.
- **Keyboard focus is lost** when a row is expanded. It is also lost when the Monitor tab disappears while its button has
  focus; Ctrl+1/2/3 then need a click in the window first.
- **Two copies at once:** one run as administrator and one run normally can both be open.
- **Laptop screen after waking:** a Day or Night change made right then may be taken for the brightness keys, when the
  monitors follow the laptop. Suspected, not seen.
- **Not translated yet:** "Input 0x..", "Wireless" and some setup phrases.
- **Unused code:** a command-line run that turns into the open app (`controller.rs`), and `format` and `parse_url` in
  `cli.rs`.

## Accepted for now

- **Installed for everyone on a Windows PC, with several people signed in:** a running setup is only noticed by the person
  who started it. If someone else starts a second one, or opens the app, at that moment, the update can fail. The old version
  then stays or comes back; run the setup again.
- After changing the language, text already on screen (card notes, finder status, setup results) changes at its next
  refresh.
- `--get` sent to the open app shows English values on the on-screen indicator.
- On Linux, the on-screen indicator stays on the main monitor, whichever display changed.
