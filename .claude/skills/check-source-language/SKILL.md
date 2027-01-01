---
name: check-source-language
description: Checks and corrects how the app tells Castilian, Latin American and unspecified Spanish apart in source names. Use it when a source shows the wrong language.
---
# Source language

Detection is in `crates/lumbra-core/src/lang.rs`.

1. Copy the source's exact name into a test and write the correct result. It must fail.
2. Correct the rule and run `cargo test -p lumbra-core lang`.
3. Check that no other case changes.

- `ES` is Castilian, `LAT` Latin American and `ES?` unspecified Spanish.
- "Spanish", "SPA" or a Spanish flag alone are not enough to say Castilian without other evidence.
- Subtitle languages don't count as audio.
- `clue` gathers evidence by site, group and naming style. Only add one if several real names confirm it.
- `deduce_spanish` looks at the open file's tracks. The app remembers the result and what the user marks.
- `ES?` is still shown when filtering by a variant, after the confirmed ones.
