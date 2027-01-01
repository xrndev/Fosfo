#!/bin/sh
# Frames and memory on a real TV: tv-frames.sh <ip:port> <out.txt>. Open the app on the home first, with nobody using it.
# It only presses arrows. The first steps leave the cover and the rows with a single title.
export MSYS_NO_PATHCONV=1
ADB="${ADB:-$LOCALAPPDATA/Android/Sdk/platform-tools/adb.exe}"; APP="${APP:-app.fosfo}"; DEVICE="${1:?ip:port}"; OUT="${2:?out.txt}"
"$ADB" -s "$DEVICE" shell 'dumpsys window | grep mCurrentFocus' | grep -q "$APP" || { echo "The app is not on screen"; exit 1; }
timeout 75 "$ADB" -s "$DEVICE" shell "APP=$APP;"'
L=$(dumpsys SurfaceFlinger --list | grep "$APP/android.app.NativeActivity" | grep -vE "ActivityRecord|Background|Bounds" | tail -1)
step(){ dumpsys SurfaceFlinger --latency-clear "$L"; for k in $2; do input keyevent $k; done; sleep 2; echo "## $1"; dumpsys SurfaceFlinger --latency "$L"; }
for i in 1 2 3 4; do input keyevent 20; sleep 1; done
step right 22; step right-again 22; step down 20; step up 19; step fast-right "22 22 22 22 22 22"; step up-down "20 20 19 19 20 20 19 19"
echo "## end"; echo "memory moving:"; dumpsys meminfo $APP | grep -E "Native Heap  |GL mtrack|EGL|TOTAL PSS"
sleep 8; echo "memory at rest:"; dumpsys meminfo $APP | grep -E "Native Heap  |GL mtrack|EGL|TOTAL PSS"' > "$OUT"
node "$(dirname "$0")/frames.mjs" "$OUT"; sed -n '/^memory/,$p' "$OUT"
