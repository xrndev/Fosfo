#!/bin/sh
# Creates target/packages/Fosfo-<version>-macos-<processor>.zip with Fosfo.app and libmpv inside. First: brew install mpv dylibbundler
# The signature is local: without an Apple developer account, the first time it has to be opened from Settings › Privacy & Security.
set -e
cd "$(dirname "$0")/.."
# LUMBRA_BRAND=lumbra builds the other brand. Each one looks for new versions in its repository.
ID="${LUMBRA_BRAND:-fosfo}"; NAME=Lumbra; ASSETS=apps/desktop/assets
if [ "$ID" = lumbra ]; then export LUMBRA_REPO="${LUMBRA_REPO:-xrndev/LumbraDesktop}"; else NAME=$(cat "brands/$ID/name.txt"); ASSETS="brands/$ID/assets"; export LUMBRA_REPO="${LUMBRA_REPO:-$(cat "brands/$ID/repository.txt")}" LUMBRA_DONATE="${LUMBRA_DONATE:-$(cat "brands/$ID/donate.txt")}"; fi
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-$(sw_vers -productVersion | cut -d. -f1).0}"
# Without this, the program has the personal folder of whoever builds it written inside.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" CFLAGS="-ffile-prefix-map=$HOME=~"
cargo build --release --locked -p lumbra-desktop
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); ARCH=$(uname -m)
APP="target/packages/$NAME.app"; rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/libs"
cp target/release/lumbra "$APP/Contents/MacOS/$ID"
cp "$(brew --prefix mpv)/lib/libmpv.2.dylib" "$APP/Contents/MacOS/libmpv.2.dylib"
chmod u+w "$APP/Contents/MacOS/libmpv.2.dylib"
# Copies everything libmpv needs and changes the paths so that it is looked for inside.
dylibbundler -of -b -x "$APP/Contents/MacOS/libmpv.2.dylib" -d "$APP/Contents/libs" -p @executable_path/../libs/ > target/packages/libraries.txt
# dylibbundler may repeat the search path, and macOS does not load a library that has it twice.
for f in "$APP"/Contents/MacOS/*.dylib "$APP"/Contents/libs/*; do
  otool -l "$f" | awk '/LC_RPATH/ { r = 1 } r && $1 == "path" { print $2; r = 0 }' | sort | uniq -d | while read -r ruta; do
    while [ "$(otool -l "$f" | grep -cF "path $ruta (")" -gt 1 ]; do install_name_tool -delete_rpath "$ruta" "$f"; done
  done
done
ICON="target/packages/$ID.iconset"; rm -rf "$ICON"; mkdir -p "$ICON"
sips -s format png "$ASSETS/icon.ico" --out target/packages/icon.png > /dev/null
for n in 16 32 128 256; do sips -z $n $n target/packages/icon.png --out "$ICON/icon_${n}x${n}.png" > /dev/null; done
iconutil -c icns "$ICON" -o "$APP/Contents/Resources/$ID.icns"
cp LICENSE THIRD_PARTY.md "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<FIN
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$NAME</string>
<key>CFBundleIdentifier</key><string>app.$ID</string>
<key>CFBundleExecutable</key><string>$ID</string>
<key>CFBundleIconFile</key><string>$ID</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict>
<key>NSLocalNetworkUsageDescription</key><string>To send video to the TV and use your phone as a remote.</string>
</dict></plist>
FIN
codesign --force --deep --sign - "$APP"
codesign --verify --deep "$APP"
ditto -c -k --keepParent "$APP" "target/packages/$NAME-$VERSION-macos-$ARCH.zip"
ls -l target/packages/*.zip
