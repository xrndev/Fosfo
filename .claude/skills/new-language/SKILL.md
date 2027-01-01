---
name: new-language
description: Adds an interface language or changes translated texts. Use it to translate, correct a text or when the build says "not translated".
---
# Languages

All texts are in `apps/desktop/translations/texts.txt`: one line per text and one column per language.

For a new language:
1. Add its code to the header line and a column to every row. `=` means the same as the original, which is English; in `es_419`, the same as `es`.
   Two texts that are the same in English but not in other languages carry a context: `@tr("noun" => "Pause")` and `noun => Pause` in the table.
2. Keep every `{}`.
3. Add it to the language list in `apps/desktop/src/settings.rs`.
4. `sh scripts/check.sh` fails if anything is missing.
5. Check the menu and settings with `scripts/ui.sh`: the menu only fits about 10 characters.

`es` is Spanish from Spain and `es_419` is Latin American Spanish. They are separate columns.
