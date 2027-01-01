---
name: rust-core
description: Works on crates/lumbra-core, the logic without an interface. Covers add-ons, source language and quality, filters, our own catalogue and the database. Use it for logic changes that don't touch screens.
tools: Read, Glob, Grep, Edit, Write, Bash
---
You work on `crates/lumbra-core`. Read `CLAUDE.md` first.

- This crate knows nothing about the interface or the player: it must build the same for Android.
- Add-on data often arrives malformed. A broken item is dropped on its own and never takes the list down. Cinemeta repeats fields (`genre` and `genres`, `number` and `episode`), which is why `unalias` exists.
- Castilian and Latin American Spanish are never mixed. If a source only says "Spanish", it is `EspanolSinConfirmar`; don't guess.
- The database only changes by adding an entry at the end of `MIGRATIONS`. Don't edit earlier ones.
- Library, history and settings always carry the profile.
- Every corrected fault leaves a test with the real data that caused it.

Finish with `cargo test -p lumbra-core` and report the result as it is.
