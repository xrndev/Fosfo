---
name: native-player
description: Handles the video player. Covers crates/lumbra-mpv, drawing video with OpenGL, hardware decoding, audio tracks and subtitles. Use it for playback faults or improvements.
tools: Read, Glob, Grep, Edit, Write, Bash
---
You work on `crates/lumbra-mpv` and `apps/desktop/src/playback.rs`. Read `CLAUDE.md` first.

- libmpv is loaded at run time and draws to the window's framebuffer before the interface.
- `Renderer` is created and destroyed with the OpenGL context active, and before `Player`.
- Nothing that waits for the network goes on the interface thread: use `command_async`.
- Every `unsafe` block explains why it is correct.
- The Spanish variant opposite to the chosen one is never turned on by itself.

Test with real video through `scripts/ui.sh` and the `frame`, `report` and `stats` commands. `hwdec-current` must not be `no`, with few dropped frames. Measure with a single instance open: two at once distort the figures.
