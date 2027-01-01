#!/bin/sh
# Startup on a real TV: tv-start.sh <ip:port> <out.txt>. Opens the app four times and picks the first profile, which must have no PIN.
# "worst" is the longest time without a new frame while the home fills: that is what the interface thread was busy.
export MSYS_NO_PATHCONV=1
ADB="${ADB:-$LOCALAPPDATA/Android/Sdk/platform-tools/adb.exe}"; APP="${APP:-app.fosfo}"; DEVICE="${1:?ip:port}"; OUT="${2:?out.txt}"
"$ADB" -s "$DEVICE" shell 'dumpsys window | grep mCurrentFocus' | grep -qE "$APP|launcher|screensaver" || { echo "The TV is in use"; exit 1; }
timeout 90 "$ADB" -s "$DEVICE" shell "APP=$APP;"'
for i in 1 2 3 4; do
am force-stop $APP; sleep 1; am start -W -n $APP/android.app.NativeActivity | grep TotalTime; sleep 5
L=$(dumpsys SurfaceFlinger --list | grep "$APP/android.app.NativeActivity" | grep -vE "ActivityRecord|Background|Bounds" | tail -1)
dumpsys SurfaceFlinger --latency-clear "$L"; input keyevent 23; sleep 3; echo "## home $i"; dumpsys SurfaceFlinger --latency "$L"; echo "## end"
done; input keyevent 3' > "$OUT"
grep TotalTime "$OUT"; node "$(dirname "$0")/frames.mjs" "$OUT"
