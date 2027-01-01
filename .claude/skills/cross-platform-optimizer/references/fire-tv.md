# Fire TV and Android TV

Reference: Xiaomi TV with Fire OS (Android 11, 32-bit, 4×Cortex-A55, Mali-G52, 1.8 GB, 1920×1080 at 50 Hz).
Measured there with `tv-frames.sh`, on the home. Later versions must not be worse than 0.13.6. Memory varies by about 10 MB between runs.

| | 0.13.4 | 0.13.6 |
|---|---|---|
| Moving along a row | 23–24 fps | 56–58 fps |
| Going up and down quickly | 19 fps | 40 fps |
| Memory (PSS) moving | 189 MB | 151 MB |
| Memory at rest | 161 MB | 140 MB |
| Longest pause when entering the home | not comparable | 67–100 ms |

## Drawing
- [ ] No new full screen layer, gradient or group with `opacity` on `HomePage`, `NavBar` or `Rails`
- [ ] The gradients of `brands/fosfo/ui/home.slint` and `nav.slint` match `images::shaded`: they are changed together
- [ ] `clip: true` with `border-radius` makes a layer per element: not in new repeated elements
- [ ] Durations from `Theme.quick` and `Theme.smooth`, which are shorter with `Theme.brisk`; no fixed `ms`
- [ ] Nothing uses `animation-tick()` while still

## Memory and disk
- [ ] Decoding goes through `Images` (3 at once on a TV); full screen covers, through `Images::cover`
- [ ] No large buffer lives longer than its screen: `Shelf::release` when leaving
- [ ] New caches on disk have a limit in bytes, not only an age
- [ ] A whole response is not copied to be read. The peak is what makes the system close other apps, such as the one that types from a phone

## Remote
- [ ] Every action can be reached with arrows, OK and Back. Hover is never the only way
- [ ] The focused item is visible from a distance, not only by colour
- [ ] When a panel closes, focus goes back to where it was
- [ ] Text fields: `Field.take()` marks, `Field.write()` opens the keyboard
- [ ] Text and buttons inside `Theme.gutter`; nothing important touches the edge

## Trying it
- `LUMBRA_RENDERER=femtovg sh scripts/android.sh x86_64 quick` draws like a 32-bit TV in the emulator. It checks behaviour, not speed.
- Do not install `quick` builds on someone's TV: they carry the `testing` feature.
