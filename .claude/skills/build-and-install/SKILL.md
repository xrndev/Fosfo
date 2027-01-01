---
name: build-and-install
description: Builds the app and its Windows installer. Use it to prepare a version, open the built app or fix build errors.
---
# Build and install

1. First time only: `powershell -File scripts/fetch-libmpv.ps1` downloads libmpv with a pinned hash.
2. Quick errors: `sh scripts/check.sh`.
3. Tests: `cargo test -p lumbra-core` and `cargo test -p lumbra-desktop`.
4. Installer: `powershell -File scripts/installer.ps1`. It is left in `target/installer`.

- The executable needs `libmpv-2.dll` next to it.
- Use the `quick` profile to try things and `release` to publish and measure.
- To leave the user's data alone, open the app with `LUMBRA_DATA` pointing to another folder.
- The `script` feature never goes in a published version.
- Updates: each brand checks its own repository (for Fosfo, the one in `brands/fosfo/repository.txt`). Publish a GitHub release tagged `vX.Y.Z` with the `-x64.exe` installer. The app only sees it if the repository is public.
- Donations: the button in Settings opens the address in `brands/fosfo/donate.txt`, or `LUMBRA_DONATE`. Without either, there is no button.
