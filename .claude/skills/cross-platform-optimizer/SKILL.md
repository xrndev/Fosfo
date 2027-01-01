---
name: cross-platform-optimizer
description: Reviews Fosfo's performance, memory, focus and packaging on Fire TV, Android phones and computers, and returns prioritised problems with a suggested patch. Use it on a feature, file or diff that touches screens, images, timers, network, the database or the player, when something is slow on one kind of device, and before closing a PR or a release.
---
# Cross-platform optimizer

One Rust app for every target. `apps/desktop` holds screens (Slint) and state, `crates/lumbra-core` the logic, `crates/lumbra-mpv` the player and `apps/android` the Android startup. There is no separate TV build: the difference is made while running.

| Target | How it is told apart | Screens | Draws with |
|---|---|---|---|
| Fire TV, Android TV | `device::tv()`, `Ui.mobile && !Ui.touch` | the computer's | FemtoVG on 32-bit, Skia on 64-bit |
| Phone, tablet | `device::touch()`, `Ui.touch` | `touch*.slint` | Skia |
| Windows, Linux, macOS | the rest | `home`, `rails`, `pages`, `player` | FemtoVG |

Fosfo replaces some screens in `brands/fosfo/ui`: check both versions of a file.

## Reviewing a feature or file
1. Read the file, who calls it and its brand version. List which targets run it.
2. Read [anti-patterns.md](references/anti-patterns.md) and the list of each target affected: [fire-tv.md](references/fire-tv.md), [android.md](references/android.md), [pc.md](references/pc.md).
3. Confirm each problem in the code. Without a file and symbol it is not a finding. Say which figures were measured, on what, and which are deduced from reading.
4. Answer with a table: priority, target, `file` and symbol, problem, solution, effort (low, medium, high). Then the patch for P0 and P1 as a diff that fits the present structure.
5. Separate what helps every target from what goes behind `device::tv()`, `device::touch()` or `cfg!`.
6. Only suggest. Change the app when the user says so.

- **P0**: crashes, loses data, or cannot be used on a target.
- **P1**: visible stutter, memory that makes the system close apps, or work that goes on while nobody is looking.
- **P2**: an improvement that needs measuring first, or that few will notice.

## Golden rules
- The interface thread does not wait for the network, the disk, a long database query or a large JSON. Use `App::task`, or `App::anyway` for device-wide work.
- What is not near the screen has no image and creates no elements.
- An image is decoded at the size it is drawn, off the interface thread, behind a semaphore.
- A repeated timer stops, or does nothing, when its screen is not visible or the app is in the background.
- On a TV each full screen layer costs a whole pass. Put fixed gradients inside the image (`images::shaded`).
- Every network read has a time limit and `http::read_limited`; lists of requests use `buffered(n)`, never an open `join_all`.
- No heavy libraries for something Slint, tokio or the system already does.

## Before closing a PR
- [ ] `sh scripts/check.sh`, and `cargo clippy --workspace --all-targets --locked -- -D warnings`, which is what CI requires
- [ ] `cargo test -p lumbra-core`, `-p lumbra-desktop`, and `-p lumbra-server` if it changed
- [ ] Screens tried with `scripts/ui.sh`: computer, `LUMBRA_TV=1` and `LUMBRA_PHONE=1`
- [ ] With arrows only: focus always visible, and Back leaves each panel
- [ ] `cargo check` for Android, or the `Android` job on GitHub (branch `android/…` or a pull request)
- [ ] The Lumbra brand still compiles if `apps/desktop/ui` or a theme changed (`LUMBRA_BRAND=lumbra`)

## Before a release
- [ ] The above, and the list of each target
- [ ] Release builds, not `quick`. Sizes compared with the previous version
- [ ] Frames and memory on a real TV, before and after, with the same steps
- [ ] Never test on someone's account beyond moving with arrows

## Measuring
- Computer: skill `measure-performance` (`reset`, `report name`, `stats`, `CAPTURE=1`). `LUMBRA_TV=1` shows the TV screens, but says nothing about a TV's speed.
- TV: `sh .claude/skills/cross-platform-optimizer/scripts/tv-frames.sh <ip:port> <out.txt>` with the home open and nobody using it. It only presses arrows.
- TV startup: `scripts/tv-start.sh`, same arguments. Ignore the first opening after installing.
- Sizes: `ls -l target/android/*.apk target/installer/*.exe` and `target/android/apk-*/lib/*`.
- Building for Android and measuring in the emulator at once can run a 16 GB computer out of memory.
