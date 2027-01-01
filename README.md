<p align="center"><a href="https://fosfo.tv"><img src="brands/fosfo/web/share.png" width="820" alt="Fosfo: two people watching a film in a dark living room"></a></p>

<h1 align="center">Fosfo</h1>

<p align="center">A fast, dark and native video player for your TV, phone and computer. Written in Rust.<br>Free, open source and without ads.</p>

<p align="center"><b><a href="https://fosfo.tv">fosfo.tv</a></b> · <a href="../../releases/latest">Download</a> · <a href="CONTRIBUTING.md">Contribute</a> · <a href="https://buymeacoffee.com/xrndev">Buy me a coffee</a></p>

Fosfo plays what you connect to it. **It does not include or host any content**: use it with your own files, free content or anything you have permission to watch.

## Where it works

| Device | Status | Download |
| --- | --- | --- |
| Windows (64-bit) | In use | [Installer](https://github.com/xrndev/Fosfo/releases/latest/download/Fosfo-windows-x64.exe) |
| Android 8 or later | In use | [APK](https://github.com/xrndev/Fosfo/releases/latest/download/Fosfo-android-arm64-v8a.apk) |
| Android TV, Google TV and Fire TV | In use, though not tested on every model | [APK](https://github.com/xrndev/Fosfo/releases/latest/download/Fosfo-tv-armeabi-v7a.apk), or type `fosfo.tv/tv` on the TV |
| Linux (Debian 12, Ubuntu 24.04 or later) | **Testers needed** | [DEB](https://github.com/xrndev/Fosfo/releases/latest/download/Fosfo-linux-amd64.deb) |
| Mac with Apple silicon | **Testers needed** | [ZIP](https://github.com/xrndev/Fosfo/releases/latest/download/Fosfo-macos-arm64.zip) |

**Do you have Linux or a Mac?** Those versions have only run on virtual machines. [Tell us how it goes on yours](https://github.com/xrndev/Fosfo/issues/new?template=tester.yml), also if everything works.

Fosfo looks for new versions on its own. Windows installs them when you close it; Android and TVs tell you, and you confirm in Settings; on Linux and Mac it opens the download page.

## Light and quick

<p align="center"><a href="docs/speed.md"><img src="docs/speed.png" width="820" alt="On the same PC, Fosfo shows its first screen in 0.6 s, Stremio in 1.7 s and Nuvio in 4.3 s. Fosfo uses 85 MB of memory, Stremio 437 and Nuvio 401."></a></p>

Our own test on one Windows PC. [See how it was measured](docs/speed.md), with every figure and its limits.

## What it does

**Watching**
- Plays the best version ready in your language and, if one fails or drops, carries on with another at the same second
- Skips intros and recaps, and has the next episode ready
- Two subtitles at once, matched to the audio on their own, and translated with your DeepL key
- Night mode: louder voices, quieter explosions
- Matches the screen to the video's frame rate, so films don't stutter
- Hardware decoding with libmpv, a floating window and playback speed
- Remembers audio, subtitles and kind of version for each series

**Finding something to watch**
- A home screen you arrange yourself, with recommendations worked out on your device
- Search by title, actor, director or genre, and by voice on Android
- "What shall we watch?": two people vote and Fosfo shows where they agree
- Calendar of upcoming episodes, new episode alerts, film sagas in order and a summary of your year
- Ratings, cast with photos, trailers and similar titles

**Your own things**
- Your M3U lists, with channels, favourites, a guide by the hour, programme search and reminders
- Your files recognised by name, with title, poster and details. If one is wrong, you can correct it
- Add-ons that use the Stremio protocol, Nuvio plugin repositories and the cloud accounts you connect
- Import from Stremio, IMDb and Letterboxd, and sync with Trakt

**Around the house**
- Your phone as a remote, keyboard included
- Move what you're watching to another device at the same second
- Send video to the TV with DLNA or Chromecast
- Downloads for offline viewing, with the next episodes always ready
- "Continue watching" on the Android TV home screen and as an Android widget

**For everyone**
- Profiles with their own library, history and avatar, PIN, children's mode and daily time limit
- 14 interface languages, and more than 50 recognised in audio and subtitles. Variants such as Brazilian and European Portuguese, or Spanish from Spain and Latin America, are never mixed
- Larger text, higher contrast and screen reader support on Windows

Fosfo starts with Cinemeta, OpenSubtitles and Public Domain Movies. It is not affiliated with Stremio, Nuvio or any of the services named here.

## Plans

**The player is free.** You pay for more profiles, more people and more devices in sync, and for watching together from afar.

| | Fosfo | Plus | Family |
| :--- | :---: | :---: | :---: |
| **Per month** | 0 € | 2.99 € | 4.99 € |
| **Per year** | 0 € | 24 €<br><sub>33% less</sub> | 39 €<br><sub>35% less</sub> |
| Full player, with no ads | ✅ | ✅ | ✅ |
| Add-ons, M3U lists and TV guide | No limit | No limit | No limit |
| Downloads and subtitles | ✅ | ✅ | ✅ |
| Profiles | 1 | 2 | 5 |
| Remote, and moving a film to another device at home | ✅ | ✅ | ✅ |
| Devices in sync | 2 | No limit | No limit |
| Watching together from afar | – | ✅ | ✅ |
| People you can share it with, each in one of those profiles | – | 1 | 4 |

Every account starts with 14 days of Plus, with no card. After that it stays on the free plan, and nothing is deleted: extra profiles wait, closed. Inviting people needs a paid plan. Prices include VAT. See the [terms of sale](https://fosfo.tv/terms).

## Build it

**Windows.** You need Rust and the Visual Studio C++ tools. The installer is left in `target/installer`.

    powershell -File scripts/installer.ps1

**Debian or Ubuntu.** You need Rust, `libfontconfig1-dev` and `libxkbcommon-dev`.

    sh scripts/package-linux.sh

**macOS.** After `brew install mpv dylibbundler`:

    sh scripts/package-mac.sh

Linux and macOS packages are left in `target/packages`. They don't have the voice engine, reminders while Fosfo is closed or frame rate matching yet. The Mac version is not signed by Apple: the first time, open it from Settings › Privacy & Security.

To change something and try it, follow [CONTRIBUTING.md](CONTRIBUTING.md).

## What leaves your device

There are no ads, analytics or trackers. Your keys stay in your device's secure storage.

- **Add-ons, lists and services:** the queries needed by the ones you use. A list's guide is requested from the address in the list or the one you enter.
- **Titles, cast and recommendations:** Cinemeta, Wikidata, Wikipedia and TVmaze receive the titles you search for or have watched, without knowing who you are. Your files are looked up by the title in their name.
- **Skipping intros:** the episode's identifier goes to TheIntroDB and IntroDB if the file has no chapters. You can turn it off in Settings.
- **Translating subtitles:** their text goes to DeepL with your key. Matching them to the audio sends nothing.
- **New episodes:** with alerts on, Cinemeta is checked every six hours, even with Fosfo closed.
- **New versions:** GitHub is checked when the app opens and every six hours.
- **At home:** the remote and moving between devices are encrypted and only work between devices you have paired. When you send a video to the TV, Fosfo serves it on your local network at a random address, only while it plays. Windows may ask for permission.
- **Import from Stremio:** your email and password are used for that query and are not saved.
- **Camera and voice on Android:** the camera only reads QR codes and the images are not saved. Your device's own recogniser handles dictation.

Fosfo asks you to sign in with a free account, which also keeps your devices in sync. Our server stores your email, profiles, library, history and settings. Add-ons and keys are encrypted on your device and the server cannot read them. Your password is never sent.

## Contribute

Anyone can suggest a change with a pull request, and fixing a translation takes no code. [CONTRIBUTING.md](CONTRIBUTING.md) explains it step by step. Nothing gets in without a review.

If Fosfo is useful to you, you can [buy me a coffee](https://buymeacoffee.com/xrndev). It's optional and doesn't unlock anything.

## Licence

GPL-3.0 or later. See [THIRD_PARTY.md](THIRD_PARTY.md) for third-party software.

Copyright claims: legal@fosfo.tv
