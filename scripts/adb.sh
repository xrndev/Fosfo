#!/bin/sh
# adb against the test emulator, without Git Bash changing the device's paths.
export MSYS_NO_PATHCONV=1
exec "${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}/platform-tools/adb.exe" -s "${DEVICE:-emulator-5580}" "$@"
