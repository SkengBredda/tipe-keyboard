#!/bin/sh
# Runs the IBus smoke test against a private IBus with a throwaway home folder.
# Usage: linux/tests/run_smoke.sh path/to/ibus-engine-tipe
set -eu
engine=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
mkdir -p "$work/comp" "$work/home"
sed "s|@EXEC@|$engine --ibus|" "$here/../../installer/linux/tipe.xml" > "$work/comp/tipe.xml"
export HOME="$work/home" IBUS_COMPONENT_PATH="$work/comp"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
dbus-run-session -- sh -c "ibus-daemon --panel disable -r -d -s; sleep 2; ${PYTHON:-python3} -I '$here/ibus_smoke.py'; status=\$?; cat '$work/home/.cache/tipe/engine.log' 2>/dev/null; exit \$status"
