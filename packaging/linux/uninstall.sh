#!/bin/sh
# Remove ThinkVision Control for the current user: everything install.sh installed, plus the start-at-login entry
# and the app's PowerDevil override.
# Settings and logs in ~/.config/ThinkVisionControl are kept; delete that folder as well for a clean slate.
# Quit the app first (tray menu → Exit): a running copy keeps going until then.
set -eu
config="${XDG_CONFIG_HOME:-$HOME/.config}"

rm -rf "$HOME/.local/share/thinkvision-control"
rm -f "$HOME/.local/bin/thinkvision-control" \
      "$HOME/.local/share/applications/thinkvision-control.desktop" \
      "$HOME/.local/share/icons/hicolor/scalable/apps/thinkvision-control.svg" \
      "$config/autostart/thinkvision-control.desktop"
[ ! -f "$config/mimeapps.list" ] || sed -i '/^x-scheme-handler\/thinkvision=/d' "$config/mimeapps.list"
# The app's "Turn off PowerDevil's DDC" button: KDE controls the monitor's brightness again from the next login.
dropin="$HOME/.config/systemd/user/plasma-powerdevil.service.d/thinkvision-no-ddcutil.conf"
if [ -e "$dropin" ]; then
    rm -f "$dropin" "$HOME/.config/plasma-workspace/env/thinkvision-no-ddcutil.sh"
    systemctl --user daemon-reload || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
fi
echo "Removed ThinkVision Control. Your settings are still in $config/ThinkVisionControl."

rules=/etc/udev/rules.d/60-thinkvision-i2c.rules
[ -e "$rules" ] || exit 0
echo
echo "The monitor access rule ($rules) is still installed. Removing it needs administrator rights."
echo "(/etc/modules-load.d/i2c-dev.conf stays: ddcutil and other tools use the i2c-dev module too.)"
answer=n   # without a terminal, print the commands instead of asking for a password
if [ -t 0 ]; then
    printf "Remove it now? [y/N] "
    read -r answer || answer=n
fi
case "$answer" in
    y|Y|yes|Yes)
        # sudo, else pkexec (the desktop's password dialog, or a prompt in this terminal).
        remove="rm -f $rules && udevadm control --reload"
        if command -v sudo >/dev/null 2>&1 && sudo sh -c "$remove"; then
            echo "Done."
        elif command -v pkexec >/dev/null 2>&1 && pkexec /bin/sh -c "$remove"; then
            echo "Done."
        else
            echo "Couldn't get administrator rights. As root, run:"
            echo "  su -c '$remove'"
        fi
        ;;
    *)
        echo "Later, run:"
        echo "  sudo rm $rules && sudo udevadm control --reload"
        ;;
esac
