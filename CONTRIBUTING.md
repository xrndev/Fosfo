# Contributing to Fosfo

Anyone can suggest a change. Nothing reaches the app until the maintainer, [@xrndev](https://github.com/xrndev), has reviewed and approved it in a pull request (PR).

**In short:** fork → branch from `develop` → change one thing → open a PR to `develop` → @xrndev reviews it → it gets merged.

You can write in English or Spanish.

## Choose what you want to do

| I want to… | Do this | Do I need to code? |
| --- | --- | --- |
| Report a bug | [Open an issue](../../issues/new/choose) and choose Bug | No |
| Suggest an idea | [Open an issue](../../issues/new/choose) and choose Idea | No |
| Test it on Linux or Mac | [Open an issue](../../issues/new/choose) and choose Linux or Mac test | No |
| Fix a translation | Edit [`texts.txt`](apps/desktop/translations/texts.txt) on GitHub | No |
| Improve the website | Edit [`brands/fosfo/web`](brands/fosfo/web) | A little |
| Fix something small | Open a PR directly | Yes |
| Add a feature or change a lot | Open an issue first and wait for a yes, so you don't work for nothing | Yes |

Found a security problem? Don't open a public issue: follow [SECURITY.md](SECURITY.md).

## Branches

| Branch | What it is | Who changes it |
| --- | --- | --- |
| `main` | The published version. Each release is a tag here, such as `v0.14.0` | Only @xrndev, from `develop` |
| `develop` | What goes in the next version. **Every PR goes here** | PRs approved by @xrndev |
| Yours, in your fork | One change. Start it from `develop` and name it `type/what-it-does`, like `fix/subtitle-size` or `feat/sleep-timer` | You |

Nobody pushes straight to `main` or `develop`: a PR, a review and passing checks are needed.

## Open an issue

1. Search the [open and closed ones](../../issues?q=is%3Aissue) first. If yours is there, add your device and what happens to you instead of opening another.
2. Choose Bug, Idea or Linux or Mac test, and fill in the form in English or Spanish. One thing per issue.
3. For a bug: the exact steps, your device, the version in Settings and the error report. Without steps it usually can't be fixed.
4. Hide add-on and list addresses, keys and emails in texts and screenshots.

If you want to fix an issue yourself, say so in a comment and wait for a yes, so that two people don't do the same work. Questions go in the [Telegram group](https://t.me/+e7Mlw0tESHMzNTU0).

## Fix a translation from your browser

1. Open [`texts.txt`](apps/desktop/translations/texts.txt) and press the pencil. GitHub makes your copy.
2. Each line is one text, and each column between `|` is one language. The line `en | es | es_419 | …`, near the top, gives the order.
3. Change only your language. `=` means "same as the first column". Keep every `{}`.
4. Write a title like `fix(i18n): correct the French subtitles text`, press **Propose changes** and then **Create pull request**.

## Change the code

You need [Rust](https://rustup.rs) and Git. On Windows, also the Visual Studio C++ tools and Git Bash. On Debian or Ubuntu, `libfontconfig1-dev`, `libxkbcommon-dev` and `libmpv2`.

1. Press **Fork** on GitHub, then:

       git clone https://github.com/YOUR-USER/Fosfo
       cd Fosfo
       git checkout -b fix/subtitle-size origin/develop

2. On Windows, get the video library once: `powershell -File scripts/fetch-libmpv.ps1`
3. Make your change and run the app with separate data, so yours stays safe:

       LUMBRA_DATA=./target/data cargo run -p lumbra-desktop

4. Check it:

       sh scripts/check.sh
       cargo clippy --workspace --all-targets -- -D warnings
       cargo test --workspace

5. Push your branch and open the PR to `develop`. Write `Closes #123` if it fixes an issue, and fill in the template.
6. If `develop` moved on and there are conflicts, bring it into your branch: `git fetch https://github.com/xrndev/Fosfo develop` and `git merge FETCH_HEAD`.

### Where things are

| Folder | What is in it |
| --- | --- |
| `apps/desktop/ui` | Screens, written in Slint. `touch*.slint` are for phones |
| `apps/desktop/src` | What the screens do |
| `crates/lumbra-core` | Logic without screens: add-ons, languages, lists, database |
| `crates/lumbra-mpv` | Video playback |
| `apps/android` | The small part Android needs in Java |
| `brands/fosfo` | Name, colours, icons and website of Fosfo |

The code still uses the project's old name, Lumbra. [`CLAUDE.md`](CLAUDE.md) explains each part in more detail.

## Rules for a PR

- One change per PR. Small ones are reviewed sooner.
- Explain what changes and why. Add a screenshot if a screen changes.
- The automatic checks must pass.
- Never access the network or slow disk on the interface thread.
- New texts go in `texts.txt` in every column. If you don't know a language, put the English text and say so in the PR.
- Code, comments and commits are in English.
- A new library needs a reason and a licence compatible with GPL-3.0.
- If you used AI, read and test the result yourself before sending it.

### Commit messages

Every commit, and the title of the PR, is in English and follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/):

    type(scope): what the change does

| Type | Use it for |
| --- | --- |
| `feat` | Something new for the user |
| `fix` | A bug that no longer happens |
| `perf` | Faster, or with less memory |
| `refactor` | Code reorganised, with the same behaviour |
| `docs` | Only documentation |
| `test` | Only tests |
| `build`, `ci` | Packages, dependencies or automatic checks |
| `chore` | Anything else |

- The scope is optional: `core`, `player`, `ui`, `android`, `server`, `bot`, `web` or `i18n`.
- Write the description as an order, in lower case and without a full stop: `fix(player): keep the subtitle size between episodes`.
- If it breaks something that worked, add `!`, as in `feat(server)!: …`, and explain it in the body after `BREAKING CHANGE:`.

### What is not accepted

- Links to films, series or channels, or add-ons and lists that offer them without permission.
- Keys or passwords, or code that sends user data without telling them.
- Code copied from projects with an incompatible licence.

## What happens next

1. The automatic checks run. The first time you contribute, @xrndev has to start them.
2. @xrndev approves the PR, asks for changes or explains why it doesn't fit.
3. If you're asked for changes, push them to the same branch. The PR updates itself.
4. Only @xrndev merges, in a single commit with the title of the PR. Your change goes out in the next version.

## Publish a version

Only for @xrndev, because the Android signing key is on their computer.

1. In `develop`, raise `version` in `Cargo.toml`: the last number for fixes, the middle one for something new.
2. Open a PR from `develop` to `main` and merge it with a merge commit, not squashed.
3. From `main`, build Windows, `arm64` and `arm` with `LUMBRA_ACCOUNTS` set, and run `sh scripts/release.sh notes.md`.

The script uploads the files, creates the tag and publishes. GitHub then adds the Linux and Mac packages, and every copy of Fosfo finds the new version on its own.

By sending a change, you agree to publish it under the project's licence, GPL-3.0 or later.
