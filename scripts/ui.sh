#!/bin/sh
# Runs a script in the real app. Usage: scripts/ui.sh <output-folder> "<script>" [video]
# Data in <output-folder>/data, never in the user's. Script commands: apps/desktop/src/script.rs
# Several at once: build once with "scripts/ui.sh --build" and launch each with SKIP_BUILD=1.
# Command "frame name": frame with the video included ("shot" only captures the interface). CAPTURE=1: measures memory when mark.png appears.
cd "$(dirname "$0")/.." || exit 1
if [ -z "$SKIP_BUILD" ]; then
  LOG=$(cargo build --profile quick -p lumbra-desktop --features script --message-format short 2>&1) || { echo "$LOG" | grep -E "error|-->" | head -20; echo "DOES NOT BUILD"; exit 1; }
  cp -u third_party/libmpv/libmpv-2.dll target/quick/
fi
[ "$1" = --build ] && exit 0
OUT="$1"; mkdir -p "$OUT/data"; rm -f "$OUT/mark.png" "$OUT/pid.txt" "$OUT/script.txt"
if [ -n "$CAPTURE" ]; then
  ( n=0; while [ ! -f "$OUT/mark.png" ] && [ $n -lt 160 ]; do sleep 0.5; n=$((n+1)); done
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/capture.ps1 -Out "$OUT/window.png" -Id "$(cat "$OUT/pid.txt")" ) &
fi
LUMBRA_DATA="$OUT/data" LUMBRA_OUT="$OUT" LUMBRA_SCRIPT="$2; quit" timeout 90 target/quick/lumbra.exe ${3:+"$3"} 2> "$OUT/errors.txt"
echo "exit: $?"; wait; cat "$OUT/script.txt"; head -20 "$OUT/errors.txt"
