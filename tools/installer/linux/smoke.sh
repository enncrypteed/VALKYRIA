#!/bin/sh
set -eu
installer=$(realpath "$1")
test "$(id -u)" != 0
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/Player 100%"
export XDG_DATA_HOME="$HOME/Local Data"
mkdir -p "$HOME"
unset DISPLAY WAYLAND_DISPLAY
active="$HOME/.local/opt/valkyria/current"
entry="$XDG_DATA_HOME/applications/valkyria.desktop"
conf="$XDG_DATA_HOME/valkyria/.local"
sh "$installer" --check
test ! -e "$entry"
test ! -e "$conf"
sh "$installer" --yes
test -x "$active/valkyria"
test -f "$entry"
grep -Fq 'Player 100%%/.local/opt/valkyria/current/valkyria"' "$entry"
"$active/valkyria" --check-bundle
test -d "$conf"
printf 'preserve\n' > "$conf/marker"
test ! -e "$active/.local"
old=$(readlink "$active")
sh "$installer" --yes
test "$(readlink "$active")" != "$old"
test ! -e "$HOME/.local/opt/valkyria/$old"
grep -Fxq preserve "$conf/marker"
unset XDG_DATA_HOME
"$active/valkyria" --check-bundle
test -d "$HOME/.local/share/valkyria/.local"
export XDG_DATA_HOME="$HOME/Local Data"
sh "$installer" --uninstall
test ! -e "$active"
test ! -e "$entry"
grep -Fxq preserve "$conf/marker"
echo 'Install, upgrade, both profile paths and uninstall passed.'
