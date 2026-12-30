# Plain files for local storage, no SQLite, and the map secret on disk

The first architecture diagram had "local SQLite", but the map itself lives in Automerge (ADR 0002), so SQLite would only hold local data. That local data is small and needs no queries: which maps the installation is in, each map's per-character switches, the character list (ID and name), settings, onion nicknames, actor IDs and per-peer sync state. In M0–M2 an installation therefore stores everything as **plain files** under a data directory that its caller passes in. Each map's Automerge document is a snapshot plus incremental change files, and everything else is JSON. ESI caches and presence stay in memory. Arti's own SQLite inside `tor/` is Arti's business and doesn't count.

The **map secret is stored in a file** (`map.json`, `0600` on Unix), not in the OS keychain. Handoff §6 requires the keychain only for refresh tokens. The onion service keys under `tor/` are already plain files and are just as sensitive, since they let someone impersonate the member. A headless always-on member (ADR 0001) may have no keychain at all. There is no encryption at rest in M0–M2; we rely on the OS account and full-disk encryption.

## Considered options

- **Automerge files + SQLite for local data:** an extra dependency and schema migrations for a handful of key-value records. Rejected until something needs queries (for example signature history or zKillboard caches).
- **Everything in SQLite, documents as blobs:** gains atomic transactions, but "leave map" is no longer just deleting a directory, and the data is harder to inspect. Rejected.
- **Map secret in the keychain:** better protection on desktops, but it ties `store` to a keychain that headless members lack, and protects the secret better than the onion keys that sit next to it. Rejected.

## Consequences

- Storage lives in a new `store` crate that takes a data-directory `PathBuf`. `core` stays free of I/O and only produces and accepts bytes. `app` and a future headless binary both use `store`.
- Layout: `installation.json` (`format_version`, characters, settings), `LOCK`, `tor/`, and `maps/<map_id>/` with `map.json` (map ID, current epoch, onion nickname, actor ID, map secret, switches), `web.json` (this installation's last picture of the map in the web layout, [ADR 0023](0023-the-web-remembers-its-picture-so-members-pictures-may-differ.md)) and `epochs/<seq>-<id>/` holding `snapshot.am`, `changes/` and `sync/<peer>.bin`. The map name is shared, so it lives in the document, not in `map.json`.
- A setting that only the UI reads, such as text size, isn't in `installation.json`: like the side panel's width, it is in the webview's `localStorage`, so Rust and the UI contract needn't carry it ([#265](https://github.com/arrglarks/polarized/issues/265)). `web.json` is the exception: only the UI reads it, but it lists the map's systems, so it has to be deleted with the map. `store` keeps it as text and never looks inside. If it can't be read, there is none.
- Writes are append-then-compact. Each change goes into its own file straight away, and once there are more than 10 of them (or on a clean shutdown) they are folded into a new snapshot. Every write goes to a temporary file, is fsynced and is then renamed into place. On load, any leftover change files are applied again, which is safe.
- Sync state is persisted per peer, keyed by the peer's onion address, and kept per epoch, so a re-base drops it naturally.
- One process per data directory, enforced by `LOCK`. An installation refuses to open data whose `format_version` is newer than it understands.
- Leaving a map deletes `maps/<map_id>/` **and** the Arti keys stored under that map's nickname.
