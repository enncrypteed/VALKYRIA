#!/bin/bash
# Smoke test an existing installer on a Mac without touching its normal profile.
set -euo pipefail

if [[ $(uname -s) != Darwin || $# != 1 ]]; then
    echo "Usage on macOS: bash verify.sh /path/to/VALKYRIA-macOS-universal.dmg" >&2
    exit 1
fi

stage=$(mktemp -d)
mount="$stage/mounted"
mounted=0
cleanup() {
    if [[ $mounted == 1 ]]; then
        hdiutil detach "$mount" -quiet || return
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
hdiutil verify "$1"
hdiutil attach "$1" -nobrowse -readonly -mountpoint "$mount"
mounted=1
app="$mount/VALKYRIA.app"
test "$(readlink "$mount/Applications")" = /Applications
plutil -lint "$app/Contents/Info.plist"
for file in valkyria-launcher valkyria-muninn; do
    binary="$app/Contents/MacOS/$file"
    test -x "$binary"
    lipo "$binary" -verify_arch arm64 x86_64
done
codesign --verify --deep --strict --verbose "$app"
mkdir -p "$stage/test home"
HOME="$stage/test home" "$app/Contents/MacOS/valkyria-launcher" --check-bundle
test -d "$stage/test home/Library/Application Support/VALKYRIA/.local"
