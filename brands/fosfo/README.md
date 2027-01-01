# Fosfo brand

The same app as Lumbra with another name, interface and website. This folder only holds what changes.

| Path | What is in it |
| --- | --- |
| `name.txt`, `repository.txt` and `donate.txt` | The visible name, where updates come from and the donation page |
| `ui/` | Theme, top menu, home screen, phone bar and the Funnel typeface (OFL licence) |
| `assets/` and `android/` | Icons, TV banner and widget colours |
| `web/` | The website: home page, legal notice and privacy, in English and Spanish. Links and prices are in `common.js`. The owner's details go in `owner.js`, which is not in the repository, and it is not published without them. `prototypes/` holds earlier designs and is not published |

This brand is built by default. To build Lumbra, put `LUMBRA_BRAND=lumbra` before the script:

    LUMBRA_BRAND=lumbra sh scripts/android.sh arm64 release

On Windows, use `$env:LUMBRA_BRAND='lumbra'` and `powershell -File scripts/installer.ps1`.

Fosfo installs next to Lumbra (`app.fosfo`), with its own data, keys and settings. It looks for new versions in the repository named in `repository.txt`, and only sees them if that repository is public.
