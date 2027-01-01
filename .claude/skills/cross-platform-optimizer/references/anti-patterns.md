# Antipatterns seen in this code

What the review of 0.13.5 found is fixed in 0.13.6. These are the ones to look for again, and what is still open.

## Already happened: do not repeat
- A repeated timer that goes on in the background (`App::next_lead`)
- Elements for a whole row when only a few columns show (`Rails`)
- One database query for each title, or parsing stored JSON, on the interface thread (`App::load_home`)
- Working out `App::feeds` only to look at a title: use `State::home_feeds`
- An open `join_all` with one request for each result (`Catalog::search_kids`)
- One limit for downloading and decoding, or a cache with an age but no size
- Cloning something of several megabytes to parse it (`Lists::download`)
- A fixed size for a full screen image: use `App::wide`

## Still open
- Going down to a new row on a TV took up to 130 ms. Since 0.13.7 `Rails` reuses the cards of each row and makes the next row once the movement ends (`settled`), but it has not been measured on a TV yet.
- 4K and HDR video on a TV has not been measured. `App::lighten` changes to mpv's light drawing if frames are dropped.

## Decided
- Native libraries stay compressed in the APK. Uncompressed, the 32-bit one goes from 26 to 50 MB to download and saves about 25 MB once installed.

## Good examples to copy
- `Shelf::gather`: releases what moves away and asks only for what is near
- `Shelf::publish`: changes only the rows that differ
- `Images::prepare`: prepares what is next and gives up when the selection moves
- `App::next_lead`: its clock does nothing while the app is out of sight
- `Images`: one limit for downloading and a smaller one for opening
- `App::suspend`: remembers where the video was before losing the window
- `App::task` with `home_epoch`: an old answer never replaces a new one
- `kept` and `rate` (`app.rs`): everything slow is done before going back to the interface thread
