#!/bin/sh
# Publishes the version in Cargo.toml on GitHub, from main and already built: installer.ps1, and android.sh arm64 and arm with release.
# It is built on the maintainer's computer because the Android signing key never leaves it. Devices that have Fosfo find it on their own.
# sh scripts/release.sh notes.md
set -e
cd "$(dirname "$0")/.."
NOTES="${1:?file with what is new}"; REPO=$(cat brands/fosfo/repository.txt)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); HEAD=$(git rev-parse HEAD)
[ -z "$(git status --porcelain)" ] || { echo "There are changes without a commit"; exit 1; }
[ "$(gh api "repos/$REPO/commits/main" --jq .sha)" = "$HEAD" ] || { echo "This is not what main has on GitHub"; exit 1; }
OUT=target/release-files; rm -rf "$OUT"; mkdir -p "$OUT"
# Same names in every version, so that the links on the website always work. The app looks at how they end: see PACKAGE in account.rs.
cp "target/installer/Fosfo-$VERSION-x64.exe" "$OUT/Fosfo-windows-x64.exe"
cp "target/android/Fosfo-$VERSION-arm64-v8a.apk" "$OUT/Fosfo-android-arm64-v8a.apk"
cp "target/android/Fosfo-$VERSION-armeabi-v7a.apk" "$OUT/Fosfo-tv-armeabi-v7a.apk"
# As a draft until everything is uploaded: nobody finds it half done. Publishing creates the tag.
gh release create "v$VERSION" -R "$REPO" --target "$HEAD" --title "Fosfo $VERSION" --notes-file "$NOTES" --draft "$OUT"/*
gh release edit "v$VERSION" -R "$REPO" --draft=false --latest
# Adds Linux and macOS in about 20 minutes.
gh workflow run packages.yml -R "$REPO" --ref "v$VERSION"
