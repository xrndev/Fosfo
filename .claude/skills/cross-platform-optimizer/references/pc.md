# Windows, Linux and macOS

Targets: window visible in under 1 s, 60 fps while browsing, under 200 MB without video. Linux and macOS have only been tried on GitHub's machines.

## Input and window
- [ ] Everything works with keyboard alone and with mouse alone; the wheel does not steal the page
- [ ] A focused `Field` keeps its letters: global shortcuts do not take them
- [ ] From the minimum window (860×560) to ultrawide: no stretched rows, no lines of text across the whole screen
- [ ] HiDPI: images are requested with `scale_factor()`, as in `fetch_posters`. A fixed size looks blurry at 4K
- [ ] Changing monitor or scale with the app open (`apply_zoom`, `zoom_held`)

## Speed
- [ ] `App::start` does nothing that can wait until the window is visible
- [ ] Still screen: no frames drawn (`reset; wait 5000; report idle` must not count any)
- [ ] The player's renderer is released when leaving `Page::Player`

## Package
- [ ] The installer's size is compared with the last one. New dependencies: `cargo tree -i <name>` and why
- [ ] `script` is not in what is published
- [ ] What is only for one system goes under its `[target.'cfg(…)'.dependencies]`
