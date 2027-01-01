#!/bin/sh
# Creates target/android/Fosfo-<version>-<processor>.apk. Usage: scripts/android.sh [arm64|arm|x86_64] [quick|release]
# With LUMBRA_BRAND=lumbra that brand is built, which installs alongside Fosfo.
cd "$(dirname "$0")/.." || exit 1
. scripts/android-env.sh "${1:-arm64}"
PROFILE="${2:-quick}"; OUT=target/android; TOOLS="$SDK/build-tools/36.0.0"; JAR="$SDK/platforms/android-36/android.jar"
AAR="$OUT/downloads/libmpv-1.1.0.aar"; mkdir -p "$OUT/downloads"
[ -f "$AAR" ] || curl -sfL -o "$AAR" https://repo1.maven.org/maven2/dev/jdtech/mpv/libmpv/1.1.0/libmpv-1.1.0.aar
echo "20fd972e70d8e73bf8900d911f3ae0eeae354606baeb0fe58caa1a6380e196aa  $AAR" | sha256sum -c --quiet || exit 1
# The rquickjs-sys replacement must not be left written in Cargo.lock.
cp Cargo.lock "$OUT/Cargo.lock.before"
# Slint lets the page steal the gesture from a row that moves sideways: it is built with the fix.
FROM=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/i-slint-core-1.19.1 | head -1)
[ -d "$OUT/i-slint-core" ] || { cp -r "$FROM" "$OUT/i-slint-core.a" && patch -s -p1 -d "$OUT/i-slint-core.a" < scripts/slint-gestures.patch && mv "$OUT/i-slint-core.a" "$OUT/i-slint-core" || exit 1; }
CARGO_ANDROID="$CARGO_ANDROID --config patch.crates-io.i-slint-core.path=\"$(cygpath -m "$PWD")/$OUT/i-slint-core\""
# Slint does not handle the remotes' video keys either: they are passed as F13 to F19, which the player and the screens pick up.
# Skia is not published for 32 bits: there it draws with FemtoVG, as on Windows. LUMBRA_RENDERER=femtovg tries it on the others.
[ "$ABI" = armeabi-v7a ] && LUMBRA_RENDERER=femtovg
KEYS="$OUT/i-slint-backend-android-activity${LUMBRA_RENDERER:+-$LUMBRA_RENDERER}"
[ -d "$KEYS" ] || { cp -r "${FROM%/*}/i-slint-backend-android-activity-1.19.1" "$KEYS.a" && for k in MediaPlayPause:F13 MediaRewind:F14 MediaSkipBackward:F14 MediaFastForward:F15 MediaSkipForward:F15 MediaNext:F16 Search:F17 MediaPlay:F18 MediaPause:F19 MediaStop:Back ButtonA:Return ButtonB:Back; do
  sed -i "s/Keycode::${k%:*} => None,/Keycode::${k%:*} => Some(Key::${k#*:}.into()),/" "$KEYS.a/androidwindowadapter.rs"; done
  patch -s -p1 -d "$KEYS.a" < scripts/android-keyboard.patch || exit 1
  [ -z "$LUMBRA_RENDERER" ] || { cp scripts/android-femtovg.rs "$KEYS.a/femtovg.rs" && patch -s -p1 -d "$KEYS.a" < scripts/android-femtovg.patch || exit 1; }
  mv "$KEYS.a" "$KEYS" || exit 1; }
CARGO_ANDROID="$CARGO_ANDROID --config patch.crates-io.i-slint-backend-android-activity.path=\"$(cygpath -m "$PWD")/$KEYS\""
# Where the app looks for new versions. LUMBRA_ACCOUNTS, if set, is the account server.
ID="${LUMBRA_BRAND:-fosfo}"; NAME=Lumbra
# Each brand is updated from its own repository.
if [ "$ID" = lumbra ]; then export LUMBRA_REPO="${LUMBRA_REPO:-xrndev/LumbraDesktop}"; else NAME=$(cat "brands/$ID/name.txt") || exit 1; export LUMBRA_REPO="${LUMBRA_REPO:-$(cat "brands/$ID/repository.txt")}" LUMBRA_DONATE="${LUMBRA_DONATE:-$(cat "brands/$ID/donate.txt")}"; fi
# Without this, the program has the personal folder of whoever builds it written inside.
[ "$PROFILE" = release ] && export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$HOME")=~" && export "CFLAGS_$U=--target=${CLANG}26 -ffile-prefix-map=$(cygpath -m "$HOME")=~" "CXXFLAGS_$U=--target=${CLANG}26 -ffile-prefix-map=$(cygpath -m "$HOME")=~"
FEATURES=; [ "$PROFILE" = quick ] && FEATURES="--features testing"
cargo build -p lumbra-android $FEATURES --profile "$PROFILE" $CARGO_ANDROID --message-format short 2>&1 | grep -E "error|warning|Finished"
cp "$OUT/Cargo.lock.before" Cargo.lock
LIB="target/$TARGET/$PROFILE/liblumbra.so"; [ -f "$LIB" ] || exit 1
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); CODE=$(echo "$VERSION" | awk -F. '{print $1*10000+$2*100+$3}')
DIR="$OUT/apk-$ABI"; [ "$ID" = lumbra ] || DIR="$DIR-$ID"; mkdir -p "$DIR/lib/$ABI"
"$BIN/llvm-strip.exe" -o "$DIR/lib/$ABI/liblumbra.so" "$LIB"
unzip -qoj "$AAR" "jni/$ABI/*" -x "jni/$ABI/libplayer.so" -d "$DIR/lib/$ABI"
RES=apps/android/res; JAVA=apps/android/java; MANIFEST=apps/android/AndroidManifest.xml; RENAME=
if [ "$ID" != lumbra ]; then
  # The visible name, the drawings and the identifier change; the classes are still app.lumbra.
  rm -rf "$DIR/sources"; mkdir -p "$DIR/sources"; cp -r "$RES" "$JAVA" "$MANIFEST" "$DIR/sources/"; cp -r "brands/$ID/android/." "$DIR/sources/res/"
  RES="$DIR/sources/res"; JAVA="$DIR/sources/java"; MANIFEST="$DIR/sources/AndroidManifest.xml"; RENAME="--rename-manifest-package app.$ID"
  sed -i "s/android:label=\"Lumbra\"/android:label=\"$NAME\"/" "$MANIFEST"; sed -i "s/\"Lumbra\"/\"$NAME\"/g; s/\"Lumbra TV\"/\"$NAME TV\"/g" "$JAVA"/app/lumbra/*.java; sed -i "s/android:text=\"Lumbra\"/android:text=\"$NAME\"/" "$RES/layout/widget.xml"
fi
"$TOOLS/aapt2.exe" compile --dir "$RES" -o "$DIR/res.zip" || exit 1
# The test package allows access to its data with `adb shell run-as app.lumbra`.
DEBUG=; [ "$PROFILE" = quick ] && DEBUG=--debug-mode
"$TOOLS/aapt2.exe" link $DEBUG $RENAME -o "$DIR/base.apk" -I "$JAR" --manifest "$MANIFEST" --min-sdk-version 26 --target-sdk-version 35 --version-name "$VERSION" --version-code "$CODE" "$DIR/res.zip" || exit 1
# The little Java that is needed: floating window, brightness and download notification.
rm -rf "$DIR/classes"; mkdir -p "$DIR/classes"
"${JAVA_HOME:+$JAVA_HOME/bin/}javac" -nowarn --release 11 -encoding UTF-8 -cp "$JAR" -d "$DIR/classes" "$JAVA"/app/lumbra/*.java 2>&1 | grep -v "^Note"
"${JAVA_HOME:+$JAVA_HOME/bin/}java" -cp "$TOOLS/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib "$JAR" --output "$DIR" "$DIR"/classes/app/lumbra/*.class || exit 1
(cd "$DIR" && "${JAVA_HOME:+$JAVA_HOME/bin/}jar" uf base.apk lib classes.dex) || exit 1
"$TOOLS/zipalign.exe" -f -P 16 4 "$DIR/base.apk" "$DIR/aligned.apk" || exit 1
# The final signing key lives outside the repository. Without it no more updates could be published: a backup is needed.
SIGNING="${LUMBRA_SIGNING:-$HOME/.lumbra-firma}"
if [ -f "$SIGNING/lumbra.keystore" ]; then KEY="$SIGNING/lumbra.keystore"; PASS="file:$(cygpath -m "$SIGNING/clave.txt")"
else
  echo "WARNING: signed with a test key; not valid for publishing"
  KEY="$OUT/test.keystore"; PASS=pass:android
  [ -f "$KEY" ] || "${JAVA_HOME:+$JAVA_HOME/bin/}keytool" -genkeypair -keystore "$KEY" -storepass android -alias pruebas -keyalg RSA -keysize 2048 -validity 10000 -dname CN=Lumbra >/dev/null 2>&1
fi
APK="$OUT/$NAME-$VERSION-$ABI.apk"
"${JAVA_HOME:+$JAVA_HOME/bin/}java" -jar "$TOOLS/lib/apksigner.jar" sign --ks "$(cygpath -m "$KEY")" --ks-pass "$PASS" --out "$APK" "$DIR/aligned.apk" && ls -la "$APK"
