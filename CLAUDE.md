# Fosfo

The code, folders and variables keep the project's earlier name, Lumbra, which is still the second brand.

Film and series player in Rust, with a Slint interface and libmpv video. Works with Stremio add-ons, Nuvio plugins and the cloud accounts the user connects. GPL-3.0. Documentation, code comments and internal messages are in English. So are the interface source texts (`@tr` and the first column of `translations/texts.txt`) and every internal name. What is still in Spanish is what other versions or a running server already use: fields and error codes between the app and the server, stored keys, `LUMBRA_PLANES`, `LUMBRA_REMITE`, `LUMBRA_ESCUCHA`, `LUMBRA_COPIAS`, `LUMBRA_NOMBRE` and `LUMBRA_STRIPE_AVISOS`, and the ids of the Android notification channels.

Current stage: published for Windows, Android, Android TV and Fire TV. Linux and macOS build and are packaged on GitHub, but testers on real devices are needed.

## Parts
- `crates/lumbra-core`: logic without an interface.
- `crates/lumbra-mpv`: libmpv wrapper.
- `apps/desktop`: the whole app, Android included. `ui/` holds the screens (`touch.slint` and `touchplayer.slint` for phones; the rest for computers and TVs) and `src/` the state.
- `apps/desktop/src/discover.rs`: home order, recommendations, calendar, search by person, "What shall we watch?", yearly summary and automatic downloads. Add a new home row in `App::all_feeds`.
- `apps/desktop/src/people.rs`: people sharing a plan on one device. Each has a "seat" with its own database (`people/<seat>/lumbra.db`) and keys (`<seat>-<name>`); the owner's seat has no name. `App.store` is the current person's; `store.main()`, the device's. `App::task` drops callbacks when the person changes; use `App::anyway` for device-wide work.
- `apps/desktop/assets/avatars`: profile pictures, in order. Profiles store the position, so new ones go at the end.
- `apps/desktop/src/remote.rs` and `lumbra-core/src/link.rs`: phone remote and moving between devices at home. Phones never listen.
- `captions.rs` (second subtitle, matching to the audio and translation), `rate.rs` (screen frame rate), `limit.rs` (children's time), `sagas.rs`, `market.rs` (recommended add-ons: a short, reviewed list, never a public one) and `import.rs`. Their logic is in `lumbra-core` when it doesn't touch screens.
- `lumbra-core/src/catalog.rs`: our own catalogue (home, Explore, similar titles and children's profiles) from Cinemeta, with titles and synopses in each language from Wikidata and Wikipedia. JustWatch and TMDB are not used because of their terms: platform rows come from an add-on the user installs. A child only sees titles with a verified suitable age rating.
- `lumbra-core/src/files.rs`: which title a file is, from its name. `Catalog::dress` uses it for catalogues of type `other`; the card keeps its id and stores the title in `Meta::twin`. A series' episodes share one card (`files::Group`), and its files are gathered when it opens. User corrections (`apps/desktop/src/fix.rs`) are stored in `files::FIXES` and take priority over what was recognised.
- `apps/desktop/src/channels.rs` and `ui/live.slint`: the "TV" screen, with the guide from `lumbra-core/src/guide.rs` (XMLTV). Children's profiles don't see it. It also changes channel without leaving the player (`zap`) and provides the home channel rows. When searching, the programmes found (`List::programs`) go in the last rows, and their data in `Now::hits`. The hourly view is the same screen with `Live.grid`; times are minutes from `Grid::base`.
- `apps/desktop/src/bells.rs`: programme reminders. `notices::plan` schedules them on Windows and Android (`Reminders.java`), which notify with the app closed; if it is being watched, the app notifies. On TVs, Linux and macOS they only work with it open.
- `App::choose_leads`: the rotating home covers. On a TV (`device::tv`) `images::shaded` puts the gradients of Fosfo's home and menu inside the image, so that they are not drawn on every frame: change both together.
- `lumbra-core/src/m3u.rs`: M3U lists. Each one is stored as an add-on whose address starts with `m3u:`, and `addon::Client` answers for it. Its films and series are separate (`FILMS`, type `other`): `Catalog::dress` recognises them as if they were files. The app never includes or recommends a list.
- `apps/desktop/src/room.rs`, `lumbra-core/src/together.rs` and `apps/server/src/rooms.rs`: watching in time with someone else. Only shown if there is a server (`LUMBRA_ACCOUNTS`).
- `apps/desktop/src/going.rs`: what the Android widget and the Android TV home screen show (`WatchNext.java`).
- `apps/desktop/flags`: one flag per language, named after `Lang::label`.
- `apps/server`: accounts and sync (axum and SQLite), deployed with its `Dockerfile` and `compose.yml`.
- `apps/server/src/plans.rs`: plans (free, 14-day Plus trial, Plus, Family), Stripe, family and devices. They are on with `LUMBRA_PLANES=1` in `compose.yml`; without it there are no limits and nothing is charged. The website opens payments with `payments` in `common.js`. Prices are repeated in `stripe-setup.sh`, `common.js`, `mail.rs` and `README.md`. The device limit only affects syncing, never the player. Free is one profile, Plus 2 and Family 5, and each person who joined with their own account takes one of those places (`seats` in the server, `Plan::profiles` in the app). Only paid plans can invite. Profiles that do not fit are closed, never deleted.
- `apps/bot`: Telegram bot for the community group, with its texts in `texts.rs`. `tools/test-telegram.mjs` tries it against a pretend Telegram.
- `apps/android`: Android startup and, in `java/`, the little that needs Java (floating window, brightness, volume, external controls, QR reader, dictation, and the download and reminder services, each in its own process). Called from `device.rs`.
- `brands/fosfo`: the chosen brand, with the same logic as Lumbra. Its repository is `xrndev/Fosfo`, public. It only holds what changes: `name.txt`, `repository.txt` (where updates come from), `donate.txt`, `ui/` (screens that replace those with the same name in `apps/desktop/ui`), `assets/`, `android/` and `web/`. It is built by default; `LUMBRA_BRAND=lumbra` builds Lumbra, also with `ui.sh`, `android.sh`, `installer.ps1` and the packages. A brand's own colours and sizes go in `theme.slint`, and the name in `crate::BRAND`.
- `brands/fosfo/web`: the fosfo.tv website (home, account, legal notice and privacy; it always starts in English; English in the page and Spanish in `data-es`). Prices and links are in `common.js`; the owner's details, in `owner.js`, which is never committed (empty hides them); `prototypes/` is not published. If the app connects to a new service, add it to `privacy.html` too.
- `.github/ruleset.json`: protection for `main` and `develop` (PR approved by xrndev and passing tests). Work goes to `develop`; `main` is what is published. Applied with `gh api repos/xrndev/Fosfo/rulesets --input .github/ruleset.json`.
- `scripts/release.sh`: publishes a version from `main`. The files always have the same names, because the website, `_redirects` and the README link to them, and the app looks at how they end (`PACKAGE`). Then it starts `packages.yml`, which adds Linux and macOS.
- `web/`: Lumbra's page, a single HTML file. Prices and links are in `CONFIG`; titles and posters are made up.
- `scripts/slint-gestures.patch`: a Slint fix that only `android.sh` applies, so that swiping a row doesn't move the page. Redo it when the Slint version changes. That script also passes remote control video keys as F13 to F19.
- `scripts/android-keyboard.patch`: lets full screen keyboards (Fire TV) show what is typed. It also keeps the keyboard open when only the window focus is lost, because typing from a phone shows a PIN on top, and closes it on `Pause`. On a TV (`Ui.tv`) `Field.take()` only marks the field and OK opens the keyboard; `Field.write()` opens it at once.
- `drawable-television-xxxhdpi/icon.png`: square, edge to edge icon for TVs. Fire TV draws the app's icon, not the banner, and keeps the one from the first install until it is uninstalled.
- `scripts/android-femtovg.rs` and `.patch`: draw with FemtoVG on 32-bit, where Skia doesn't exist. `LUMBRA_RENDERER=femtovg` tries it on the emulator.
- `.claude/skills/cross-platform-optimizer`: what to check on each kind of device, the problems already found and how to measure on a real TV.
- `tools/test-addon`: local add-on with made-up sources and a simulated DLNA TV (`tv.mjs`). `FAIL=2` and `CUT=2` break those sources, and `SRT=file` sets the English subtitles.

## Commands
- `sh scripts/check.sh`: compile errors.
- `cargo test -p lumbra-core`, `-p lumbra-desktop`, `-p lumbra-server` and `-p fosfo-bot`
- `sh scripts/ui.sh <folder> "<script>"`: drives the real app and takes screenshots. `LUMBRA_PHONE=1` opens the phone screens and `LUMBRA_TV=1` the TV ones.
- `powershell -File scripts/installer.ps1`: Windows installer. `scripts/package-linux.sh` and `package-mac.sh`: the others, built by `.github/workflows/packages.yml` with each version or when a `packages/…` branch is pushed.
- `sh scripts/android.sh arm64|arm|x86_64 quick|release`: APK. `scripts/adb.sh`: adb against the emulator. Don't run another cargo at the same time: it changes `Cargo.lock` while building.

## Rules
- Commits and PR titles are in English and follow Conventional Commits, with the types and scopes in `CONTRIBUTING.md`.
- No network or slow disk access on the interface thread.
- The interface starts in English; audio and subtitles start in the system language. A new profile takes the first one's languages.
- The app is for any language and country: nothing is assumed to be Spanish. Castilian and Latin American Spanish are never mixed or guessed; unspecified Spanish only shows the flag of Spain, once.
- Never read or change `st` inside an `if let` that borrows it: it crashes the app.
- Library, history and settings belong to each profile; add-ons and debrid keys are shared.
- The app, website and public texts don't name third-party source add-ons or debrid services, or promise free films: it is a player. Code and tests don't name sites that share films without permission.
- An add-on or plugin never opens local files: only `begin`, from downloads or the command line.
- Log failures with `note!`, not `eprintln!`, so they reach the error report, which goes through `report::redact`.
- Keys go in the system's secure storage, never in the repository or to plugins.
- A copy built with a server (`LUMBRA_ACCOUNTS`) cannot be used without signing in: `App::gate`. Accounts are created on the website. Once signed in it also works offline. Without a server it asks for nothing.
- The server never sees the password, add-ons or keys: they are encrypted on the device.
- The download queue lives in the database (`download::work`); the interface only writes and reads it.
- The Android signing key is in `~/.lumbra-firma`, never in the repository.
- Database changes are added at the end of `MIGRATIONS`.
- Tests use `LUMBRA_DATA` and the `script` feature, which stores keys separately (`LUMBRA_DEVICE` separates several test devices): never the user's real data or keys.
