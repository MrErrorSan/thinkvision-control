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

## Reporting a monitor

If something is missing or wrong on your model, open an [issue](https://github.com/MrErrorSan/thinkvision-control/issues) with its capabilities string. This prints it, without changing anything on the monitor:

```bash
cargo run -p tvc-ddc --example probe
```
