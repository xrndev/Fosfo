---
name: new-debrid-provider
description: Adds a new debrid service. Use it when support for another service is requested.
---
# New debrid service

1. Read the official API documentation. Note how it authenticates, whether the cache can be checked, how a torrent is added and how the link is obtained.
2. In `crates/lumbra-core/src/debrid.rs`, add the variant to `Service` and complete it in `ALL`, `name`, `base` and `can_check_cache`. The compiler points out the rest.
3. If it was not cached, delete the added torrent from the account.
4. For a series, choose the file by season and episode, not the largest one.
5. Add tests with the simulated server: normal flow, not cached and wrong key.
6. Check that it appears in Settings and that the key is stored with `keyring`.

Tell the user if it has not been tested with a real account.
