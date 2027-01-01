# Android phones and tablets

## Lifecycle
- [ ] Repeated timers check that the app is visible. Slint's loop keeps running them in the background
- [ ] The window disappears when leaving the app (`RenderingTeardown` in `lib.rs`): what depends on OpenGL is made again, and `App::suspend` keeps the playing position
- [ ] After coming back: same screen, same scroll and same second of the video
- [ ] Work that must go on (downloads, notices) goes in its service, in its own process, not in a thread of the app
- [ ] Nothing assumes the process ends when the app closes, or that it starts again when it opens

## Touch and sizes
- [ ] Targets of at least 44 px, away from `safe-area-insets`
- [ ] Portrait, landscape, tablet and floating window
- [ ] A row that moves sideways does not move the page (`scripts/slint-gestures.patch`)
- [ ] Lists report what they show with `Catalog.view` and `Catalog.pan`; only that loads images

## Network and battery
- [ ] Large downloads respect the Wi-Fi setting
- [ ] A cut does not lose what is on screen: the last stored copy is shown
- [ ] A failure is not repeated in a tight loop. Follow `translate.rs`: double the wait, up to a limit
- [ ] Nothing polls when it can wait for a notice

## Package
- [ ] Only the ABI being built, stripped, and no `testing` feature in `release`
- [ ] New permissions are explained in `AndroidManifest.xml`, and new services in `brands/fosfo/web/privacy.html`
