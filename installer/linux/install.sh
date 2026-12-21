#!/bin/sh
# Installs Tipe for Linux (IBus). Run it from the unpacked folder: ./install.sh
# It asks for your password once, to copy Tipe into /usr/lib/tipe and tell IBus about it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
lib=/usr/lib/tipe
component=/usr/share/ibus/component/tipe.xml

if [ ! -x "$here/ibus-engine-tipe" ] || [ ! -x "$here/tipe-settings" ]; then
    echo "ibus-engine-tipe is missing next to install.sh. Unpack the whole download first." >&2
    exit 1
fi
if ! command -v ibus >/dev/null 2>&1; then
    echo "IBus isn't installed. Install it with: sudo apt install ibus" >&2
    exit 1
fi

# The part that needs the password: copying Tipe into the system folders.
if [ "${1:-}" = "--system" ]; then
    install -d "$lib"
    install -m 755 "$here/ibus-engine-tipe" "$lib/ibus-engine-tipe"
    install -m 755 "$here/tipe-settings" "$lib/tipe-settings"
    install -d /usr/share/applications
    install -m 644 "$here/tipe-settings.desktop" /usr/share/applications/tipe-settings.desktop
    install -m 755 "$here/uninstall.sh" "$lib/uninstall.sh"
    install -m 644 "$here/LICENSE" "$here/THIRD-PARTY-NOTICES.md" "$here/CHANGELOG.md" "$lib/"
    sed "s|@EXEC@|$lib/ibus-engine-tipe --ibus|" "$here/tipe.xml" > "$component"
    chmod 644 "$component"
    exit 0
fi

echo "Installing Tipe (your password is needed to copy it into $lib)..."
# In a terminal, sudo asks for the password; otherwise a password window opens.
if [ -t 0 ]; then
    sudo sh "$here/install.sh" --system
else
    pkexec sh "$here/install.sh" --system
fi
echo "Copied Tipe to $lib"

# IBus reads its list of engines when it starts.
ibus write-cache >/dev/null 2>&1 || true
ibus restart >/dev/null 2>&1 || true
sleep 2

# Add Tipe to your input sources (GNOME, including Zorin), after your keyboard layout.
if command -v gsettings >/dev/null 2>&1 && gsettings list-keys org.gnome.desktop.input-sources >/dev/null 2>&1; then
    sources=$(gsettings get org.gnome.desktop.input-sources sources)
    case "$sources" in
        *"'ibus', 'tipe'"*) ;;
        "@a(ss) []"|"[]") gsettings set org.gnome.desktop.input-sources sources "[('xkb', 'us'), ('ibus', 'tipe')]" ;;
        *) gsettings set org.gnome.desktop.input-sources sources "${sources%]}, ('ibus', 'tipe')]" ;;
    esac
    echo "Added Tipe to your input sources"
fi

echo
echo "Tipe is installed."
echo "Switch to it with Super + Space, or from the keyboard menu in the top bar (it shows あ)."
echo "Then type English: Japanese appears in a small list near the cursor. Click a line to put it in."
echo "Tipe's settings: Settings... in that same top-bar menu, or \"Tipe settings\" in your apps."
echo "Apps that were already open may need closing and reopening first."
