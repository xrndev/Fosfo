#!/bin/sh
# Creates target/packages/Fosfo-<version>-amd64.deb. Creating it needs Debian or Ubuntu, and using it Debian 12 or Ubuntu 23.04 onwards; the system provides libmpv on installation.
set -e
cd "$(dirname "$0")/.."
# LUMBRA_BRAND=lumbra builds the other brand. Each one looks for new versions in its repository.
ID="${LUMBRA_BRAND:-fosfo}"; NAME=Lumbra; ASSETS=apps/desktop/assets
if [ "$ID" = lumbra ]; then export LUMBRA_REPO="${LUMBRA_REPO:-xrndev/LumbraDesktop}"; else NAME=$(cat "brands/$ID/name.txt"); ASSETS="brands/$ID/assets"; export LUMBRA_REPO="${LUMBRA_REPO:-$(cat "brands/$ID/repository.txt")}" LUMBRA_DONATE="${LUMBRA_DONATE:-$(cat "brands/$ID/donate.txt")}"; fi
# Without this, the program has the personal folder of whoever builds it written inside.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" CFLAGS="-ffile-prefix-map=$HOME=~"
cargo build --release --locked -p lumbra-desktop
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); ARCH=$(dpkg --print-architecture)
DIR=target/packages/deb; rm -rf "$DIR"
install -Dm755 target/release/lumbra "$DIR/usr/bin/$ID"
mkdir -p "$DIR/usr/share/applications"
sed "s/=Lumbra$/=$NAME/; s/=lumbra/=$ID/" installer/lumbra.desktop > "$DIR/usr/share/applications/$ID.desktop"
install -Dm644 "$ASSETS/icon.svg" "$DIR/usr/share/icons/hicolor/scalable/apps/$ID.svg"
install -Dm644 LICENSE "$DIR/usr/share/doc/$ID/copyright"
install -Dm644 THIRD_PARTY.md "$DIR/usr/share/doc/$ID/THIRD_PARTY.md"
mkdir -p "$DIR/DEBIAN"
cat > "$DIR/DEBIAN/control" <<FIN
Package: $ID
Version: $VERSION
Architecture: $ARCH
Maintainer: $NAME <noreply@users.noreply.github.com>
Section: video
Priority: optional
Depends: libc6, libmpv2, libegl1, libgl1, libfontconfig1, libxkbcommon0, libxkbcommon-x11-0, libx11-xcb1, libxcursor1, libxi6, libxrandr2
Recommends: fonts-noto-core, fonts-noto-cjk, xdg-desktop-portal, gnome-keyring | kwalletmanager | keepassxc
Description: Film and series player
 Works with your own files, M3U lists and add-ons that use the Stremio protocol.
FIN
dpkg-deb --build --root-owner-group "$DIR" "target/packages/$NAME-$VERSION-$ARCH.deb"
ls -l target/packages/*.deb
