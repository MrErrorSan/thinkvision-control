# Building from source

[Back to the README](../README.md)

Install [Rust](https://rustup.rs). The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use.

On Linux, also install these packages:

```bash
sudo apt-get install pkg-config libfontconfig1-dev libxkbcommon-dev       # Debian, Ubuntu
sudo dnf install pkgconf-pkg-config fontconfig-devel libxkbcommon-devel  # Fedora
```

On macOS, install the Xcode command line tools: `xcode-select --install`.

Then:

```bash
git clone https://github.com/MrErrorSan/thinkvision-control.git && cd thinkvision-control
cargo run --release -p tvc-app    # run the app
cargo test --workspace            # run the tests
```

## Installers

| System | Script | Result |
|---|---|---|
| Windows | `scripts/make-windows-setup.ps1` | The setup, in `build`. Needs [Inno Setup](https://jrsoftware.org/isinfo.php) 6.5 or newer |
| Linux (x64) | `scripts/make-linux-tarball.sh` | The tarball, in `build` |
| macOS (Apple Silicon) | `scripts/make-macos-app.sh` | The app, in `build`; also installs it in Applications and starts it in the menu bar |

They add `THIRD-PARTY-NOTICES.txt` when [cargo-about](https://github.com/EmbarkStudios/cargo-about) is installed: `cargo install cargo-about --locked --features cli`.

The Windows setup updates the copy it finds, for one user or for the whole PC. If there is none, it asks which, and recommends one user. `/CURRENTUSER` and `/ALLUSERS` decide it beforehand.

## Releasing

Installed copies on Windows accept only an update signed with a key from `crates/tvc-app/update-keys.txt`. GitHub signs with the secrets `UPDATE_KEY` and `UPDATE_KEY_PASSWORD` of the environment `release`. How updating works: [spec](auto-update/spec.md) and [technical contract](../crates/updater/README.md).

For each release:

1. Set the version in `Cargo.toml`, write `docs/releases/<version>.md`, and push the tag `v<version>`. GitHub builds everything and makes a draft release.
2. Try the draft's setup. `scripts/release.ps1 <version>` installs it the way the updater does.
3. Approve the waiting run under Actions. It signs the setup, adds `update.json` and publishes. Don't publish the draft by hand: without `update.json`, no installed copy finds the update.

If a release turns out bad, mark it as a pre-release on GitHub, so it's no longer offered, and release a higher version.

To try updating without GitHub, build with `TVC_TEST_KEY` (a public key) and `TVC_TEST_FEED` (`http://127.0.0.1:<port>`, a web server with `update.json` and the setup) set. Never publish such a build.

## Reporting a monitor

If something is missing or wrong on your model, open an [issue](https://github.com/MrErrorSan/thinkvision-control/issues) with its capabilities string. This prints it, without changing anything on the monitor:

```bash
cargo run -p tvc-ddc --example probe
```
