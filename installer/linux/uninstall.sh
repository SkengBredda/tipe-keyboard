#!/bin/sh
# Removes Tipe for Linux. Your settings and learned words in ~/.config/tipe and
# ~/.local/share/tipe are kept; delete those folders too to remove everything.
set -eu
if command -v gsettings >/dev/null 2>&1 && gsettings list-keys org.gnome.desktop.input-sources >/dev/null 2>&1; then
    sources=$(gsettings get org.gnome.desktop.input-sources sources)
    cleaned=$(printf '%s' "$sources" | sed "s/, ('ibus', 'tipe')//; s/('ibus', 'tipe'), //; s/('ibus', 'tipe')//")
    [ "$cleaned" = "$sources" ] || gsettings set org.gnome.desktop.input-sources sources "$cleaned"
fi
echo "Removing Tipe (your password is needed)..."
if [ -t 0 ]; then as_root=sudo; else as_root=pkexec; fi
$as_root sh -c 'rm -f /usr/share/ibus/component/tipe.xml /usr/share/applications/tipe-settings.desktop; rm -rf /usr/lib/tipe'
ibus write-cache >/dev/null 2>&1 || true
ibus restart >/dev/null 2>&1 || true
echo "Tipe is removed."
