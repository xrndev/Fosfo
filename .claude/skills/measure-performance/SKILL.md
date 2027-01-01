---
name: measure-performance
description: Measures the real app's fps, memory, startup and video, and takes screenshots. Use it after interface or player changes, or if something is slow.
---
# Measure performance

`sh scripts/ui.sh <folder> "<script>" [video]` builds the app, opens it with separate data and runs the script.

Navigation example:

    sh scripts/ui.sh /output/path "wait 5000; reset; key Right x15; key Down x4; report browse; shot home"

- `key`, `text` and `wait` drive the app. With more than one profile, the profile picker comes first.
- `reset` and `report name` measure the frames between them. At 60 fps the limit is 16.7 ms.
- `shot name` captures the interface; `frame name` includes the video.
- `stats` gives the decoder and dropped frames.
- `CAPTURE=1` measures memory when `mark.png` appears (command `shot mark`).

For made-up sources with a real video: `node tools/test-addon/server.mjs <video>`, then add `http://127.0.0.1:7999` in Add-ons.

For several runs at once, use `sh scripts/ui.sh --build` and then each one with `SKIP_BUILD=1`. Take speed figures with a single instance.
