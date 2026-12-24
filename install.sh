#!/bin/sh
# Installs or updates ThinkVision Control for the current user:
#
#   curl -fsSL https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.sh | sh
#
# Linux (x64): downloads the release, checks it, and runs the installer inside it.
# macOS (Apple Silicon): there's no download yet, so it builds the app from source.
# It asks before it installs anything else, and before anything that needs your password.
#
# Another version than the newest: put TVC_VERSION=0.0.8 before "sh".
set -eu

repo="MrErrorSan/thinkvision-control"

die() {
    echo "error: $*" >&2
    exit 1
}

# Asks on the terminal, because stdin is this script when it comes through a pipe. No terminal means no.
ask() {
    [ "$terminal" = yes ] || return 1
    printf '%s [y/N] ' "$1" >/dev/tty
    read -r answer </dev/tty || return 1
    case "$answer" in y|Y|yes|Yes|YES) return 0 ;; *) return 1 ;; esac
}

# Sets $version: TVC_VERSION, or the newest release (previews too, which GitHub's "latest" link leaves out).
find_version() {
    version="${TVC_VERSION:-}"
    if [ -z "$version" ]; then
        version=$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=1" |
            sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p')
    fi
    version="${version#v}"
    [ -n "$version" ] || die "couldn't find the newest release. Try again later, or see https://github.com/$repo/releases"
}

# --- Linux ---

# The libraries the app needs: when, name, and the package on dnf, apt, pacman and zypper systems.
libraries="\
always  libfontconfig.so.1       fontconfig         libfontconfig1       fontconfig       libfontconfig1
always  libxkbcommon.so.0        libxkbcommon       libxkbcommon0        libxkbcommon     libxkbcommon0
wayland libwayland-client.so.0   libwayland-client  libwayland-client0   wayland          libwayland-client0
x11     libxcb.so.1              libxcb             libxcb1              libxcb           libxcb1
x11     libX11.so.6              libX11             libx11-6             libx11           libX11-6
x11     libX11-xcb.so.1          libX11-xcb         libx11-xcb1          libx11           libX11-xcb1
x11     libXcursor.so.1          libXcursor         libxcursor1          libxcursor       libXcursor1
x11     libXi.so.6               libXi              libxi6               libxi            libXi6
x11     libxkbcommon-x11.so.0    libxkbcommon-x11   libxkbcommon-x11-0   libxkbcommon-x11 libxkbcommon-x11-0"

check_libraries() {
    # Not on every user's PATH (Debian).
    installed=$(PATH="$PATH:/usr/sbin:/sbin" ldconfig -p 2>/dev/null) || return 0
    if [ -n "${WAYLAND_DISPLAY:-}" ]; then session=wayland
    elif [ -n "${DISPLAY:-}" ]; then session=x11
    else session=unknown
    fi

    manager=unknown
    for m in dnf apt-get pacman zypper; do
        if command -v "$m" >/dev/null 2>&1; then manager=$m; break; fi
    done

    missing="" packages=""
    while read -r when lib dnf apt pacman zypper; do
        [ "$when" = always ] || [ "$when" = "$session" ] || continue
        if echo "$installed" | grep -q "^[[:space:]]*$lib (.*x86-64"; then continue; fi
        missing="$missing $lib"
        case "$manager" in
            dnf) package=$dnf ;;
            apt-get) package=$apt ;;
            pacman) package=$pacman ;;
            *) package=$zypper ;;
        esac
        case "$packages " in *" $package "*) ;; *) packages="$packages $package" ;; esac
    done <<END
$libraries
END
    [ -n "$missing" ] || return 0

    echo "The app needs these libraries, which are missing:$missing"
    case "$manager" in
        dnf|apt-get|zypper) command="$manager install -y$packages" ;;
        pacman) command="pacman -S --needed --noconfirm$packages" ;;
        *) command="" ;;
    esac
    if [ -z "$command" ]; then
        echo "Install them with your package manager."
    else
        echo "This installs them (as root):"
        echo "  sudo $command"
        if command -v sudo >/dev/null 2>&1 && ask "Run it now? It may ask for your password."; then
            # Unquoted on purpose: a command and its arguments.
            sudo $command || die "that didn't work. Install the libraries yourself, then run this again."
            return 0
        fi
    fi
    echo "Going on without them; the app may not start until they're installed."
}

# The lines of a udev rules file that count.
rules_in() { grep -v -e '^#' -e '^[[:space:]]*$' "$1" 2>/dev/null || true; }

install_linux() {
    machine=$(uname -m)
    case "$machine" in
        x86_64|amd64) ;;
        *) die "the Linux download is for x64 PCs, and this one is $machine. You can build it from source: https://github.com/$repo" ;;
    esac
    glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null) || glibc="none"
    minor="${glibc#glibc 2.}"
    minor="${minor%%.*}"
    case "$minor" in
        ''|*[!0-9]*) die "the app needs a Linux with glibc 2.35 or newer; none was found here." ;;
    esac
    [ "$minor" -ge 35 ] || die "the app needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 41 or later); this system has $glibc."

    check_libraries
    find_version

    name="thinkvision-control-$version-linux-x64"
    echo "Downloading ThinkVision Control $version"
    for file in "$name.tar.gz" SHA256SUMS.txt; do
        curl -fL --progress-bar -o "$tmp/$file" "https://github.com/$repo/releases/download/v$version/$file" ||
            die "couldn't download $file for version $version."
    done
    grep "^[0-9a-f]\{64\} [ *]$name\.tar\.gz\$" "$tmp/SHA256SUMS.txt" >"$tmp/sum" ||
        die "the release has no checksum for $name.tar.gz. Nothing was installed."
    (cd "$tmp" && sha256sum -c sum) ||
        die "the download doesn't match its checksum. Nothing was installed; try again."

    tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
    # It asks about access to the monitor on its stdin.
    if [ "$terminal" = yes ]; then
        sh "$tmp/$name/install.sh" </dev/tty
    else
        sh "$tmp/$name/install.sh" </dev/null
    fi

    # Declined or failed: the commands it printed name a file that is about to be removed.
    rules=60-thinkvision-i2c.rules
    if [ "$(rules_in "$tmp/$name/$rules")" != "$(rules_in "/etc/udev/rules.d/$rules")" ]; then
        echo
        echo "Those commands won't work later: the downloaded files are removed now. To set up access to the monitor,"
        echo "open the app and choose Settings > System setup > Allow access, or run this installer again."
    fi
}

# --- macOS ---

install_macos() {
    [ "$(uname -m)" = arm64 ] || die "on a Mac, the app needs Apple Silicon (M1 or later)."
    macos=$(sw_vers -productVersion)
    [ "${macos%%.*}" -ge 13 ] || die "the app needs macOS 13 or later; this is $macos."

    PATH="$HOME/.cargo/bin:$PATH"
    tools=missing rust=missing
    if xcode-select -p >/dev/null 2>&1; then tools=installed; fi
    if command -v cargo >/dev/null 2>&1; then rust=installed; fi
    echo "There's no Mac download yet, so this builds the app here and puts it in Applications."
    echo "That takes several minutes. The Mac version has never been tried on a real Mac: it may not work."
    echo
    echo "It needs:"
    echo "  Xcode command line tools: $tools"
    echo "  Rust: $rust"
    echo
    [ "$terminal" = yes ] || die "run this in a terminal: it asks before each step."

    if [ "$tools" = missing ]; then
        ask "Install the Xcode command line tools (xcode-select --install)?" || die "the build needs them."
        xcode-select --install
        echo "Follow the window that opened. When it has finished, run this installer again."
        exit 0
    fi
    if [ "$rust" = missing ]; then
        ask "Install Rust for your user, from https://rustup.rs?" || die "the build needs it."
        curl --proto '=https' --tlsv1.2 -fsSL -o "$tmp/rustup.sh" https://sh.rustup.rs
        sh "$tmp/rustup.sh" -y --profile minimal
    fi
    find_version
    ask "Build and install ThinkVision Control $version now? If it's already running, quit it first." || exit 0

    curl -fL --progress-bar -o "$tmp/source.tar.gz" "https://github.com/$repo/archive/refs/tags/v$version.tar.gz" ||
        die "couldn't download the source of version $version."
    tar -xzf "$tmp/source.tar.gz" -C "$tmp"
    bash "$tmp/thinkvision-control-$version/scripts/make-macos-app.sh"
}

main() {
    [ "$(id -u)" != 0 ] || die "run this as your normal user, without sudo. It asks when it needs your password."
    command -v curl >/dev/null 2>&1 || die "this needs curl."
    terminal=no
    if (: </dev/tty) 2>/dev/null; then terminal=yes; fi
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 130' HUP INT TERM

    case "$(uname -s)" in
        Linux) install_linux ;;
        Darwin) install_macos ;;
        *) die "this installs on Linux and macOS. For Windows, see https://github.com/$repo#install" ;;
    esac
}

# Last, so a download that was cut off runs nothing.
main "$@"
