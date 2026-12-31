#!/bin/bash
# Build and verify a drag-to-Applications disk image from a clean staging directory.
set -euo pipefail

cd "$(dirname "$0")/../../.."
if [[ $(uname -s) != Darwin ]]; then
    echo "Run this script on a Mac with Xcode command line tools." >&2
    exit 1
fi

export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
output="${1:-$PWD/../Installers/macOS}"
mkdir -p "$output"
output=$(cd "$output" && pwd)
name=VALKYRIA-macOS-universal.dmg
stage=$(mktemp -d)

cleanup() {
    rm -rf "$stage"
}
trap cleanup EXIT
app="$stage/image/VALKYRIA.app"
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
icons="$stage/VALKYRIA.iconset"
mkdir -p "$bin" "$resources/Licenses/Launcher" "$resources/Licenses/Client" "$icons"

for arch in aarch64 x86_64; do
    cargo build --locked --profile fast --target "$arch-apple-darwin" \
      -p valkyria-launcher -p valkyria-muninn --bin valkyria-launcher --bin valkyria-muninn
done
for file in valkyria-launcher valkyria-muninn; do
    lipo -create "$CARGO_TARGET_DIR"/{aarch64,x86_64}-apple-darwin/fast/"$file" -output "$bin/$file"
    lipo "$bin/$file" -verify_arch arm64 x86_64
    chmod 755 "$bin/$file"
done
cp LICENSE LICENSE.ru.txt "$resources/"
cp crates/valkyria-launcher/ui/fonts/*OFL.txt "$resources/Licenses/Launcher/"
cp crates/valkyria-ui/assets/{*OFL.txt,*LICENSE.txt} "$resources/Licenses/Client/"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [[ $scale == 2 ]]; then suffix="@2x"; fi
        pixels=$((size*scale))
        sips -z "$pixels" "$pixels" crates/valkyria-launcher/ui/app.png \
          --out "$icons/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$resources/VALKYRIA.icns"
version=$(sed -n 's/^version = "\([0-9.]*\)"/\1/p' crates/valkyria-launcher/Cargo.toml)
test -n "$version"
sed "s/@VERSION@/$version/g" tools/installer/macos/Info.plist.in > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

codesign --force --sign - "$bin/valkyria-muninn"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose "$app"
ln -s /Applications "$stage/image/Applications"
hdiutil create -quiet -format UDZO -fs HFS+ -volname VALKYRIA -srcfolder "$stage/image" "$stage/$name"
bash tools/installer/macos/verify.sh "$stage/$name"
cp "$stage/$name" "$output/$name"
cp tools/installer/macos/README.md "$output/README.md"
(cd "$output" && shasum -a 256 "$name" > "$name.sha256")
echo "$output/$name"
