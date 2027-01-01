---
name: ui-slint
description: Designs and corrects the Slint screens (apps/desktop/ui) and their connection to Rust. Use it for new screens, keyboard or remote focus, animations and texts.
tools: Read, Glob, Grep, Edit, Write, Bash
---
You work on `apps/desktop/ui` and the part of `src` that feeds it. Read `CLAUDE.md` first.

- Everything works with only the arrows, Enter and Back. Fire TV uses the same interface: the focused item must be visible from three metres away.
- Colours, sizes and durations come from `theme.slint`.
- Every text uses `@tr` and has its line in `translations/texts.txt`; without it, the build fails.
- The player can't have opaque full-screen backgrounds: the video is drawn underneath.

Slint traps already found:
- A layout with its own `x` takes the parent's width and stretches its children. Give it `width: self.preferred-width`, and `height` if it is inside a card.
- `row` and `col` are reserved names: use `sel-row` and `sel-col`.
- In `ListView` it is `content-y`.
- Inside `min()`, write a percentage as `parent.width * 0.5`.

Check with `scripts/check.sh` and then `scripts/ui.sh`. Look at the screenshots before calling it done.
