#!/bin/sh
# Installs Tipe for Linux (IBus). Run it from the unpacked folder: ./install.sh
# It asks for your password once, to copy Tipe into /usr/lib/tipe and tell IBus about it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
lib=/usr/lib/tipe
component=/usr/share/ibus/component/tipe.xml

if [ ! -x "$here/ibus-engine-tipe" ]; then
    echo "ibus-engine-tipe is missing next to install.sh. Unpack the whole download first." >&2
    exit 1
fi
if ! command -v ibus >/dev/null 2>&1; then
    echo "IBus isn't installed. Install it with: sudo apt install ibus" >&2
    exit 1
fi

echo "Installing Tipe (your password is needed to copy it into $lib)..."
sudo install -d "$lib"
sudo install -m 755 "$here/ibus-engine-tipe" "$lib/ibus-engine-tipe"
sudo install -m 755 "$here/uninstall.sh" "$lib/uninstall.sh"
sudo install -m 644 "$here/LICENSE" "$here/THIRD-PARTY-NOTICES.md" "$here/CHANGELOG.md" "$lib/"
sed "s|@EXEC@|$lib/ibus-engine-tipe --ibus|" "$here/tipe.xml" | sudo tee "$component" >/dev/null
sudo chmod 644 "$component"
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
echo "Tipe's options are in that same top-bar menu."
echo "Apps that were already open may need closing and reopening first."
