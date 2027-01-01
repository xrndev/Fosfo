# Third-party software

- **libmpv / FFmpeg** (GPL-2.0 or later): built by https://github.com/zhongfly/mpv-winbuild; source at https://github.com/mpv-player/mpv and https://github.com/FFmpeg/FFmpeg
- On macOS, **mpv** and the libraries it needs are inside the app, as built by Homebrew: https://github.com/Homebrew/homebrew-core. On Linux, the system provides them.
- **Slint** (GPL-3.0): https://github.com/slint-ui/slint
- **cheerio** and **crypto-js** (MIT): licences in `crates/lumbra-core/src/plugin_libs/`
- **whisper.cpp** and the **Whisper** model (MIT): optional download from https://github.com/ggml-org/whisper.cpp and https://huggingface.co/ggerganov/whisper.cpp
- **QuickJS** (MIT), **SQLite** (public domain) and the other crates in `Cargo.lock`, under their own licences
- **circle-flags** (MIT): language flags, with their licence in `apps/desktop/flags/`
- **Funnel Display** and **Funnel Sans** (OFL): Fosfo's typefaces, with their licence in `brands/fosfo/ui/`
