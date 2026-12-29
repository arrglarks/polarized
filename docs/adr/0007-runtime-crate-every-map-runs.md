# A `runtime` crate runs every map, one actor per map

A new `runtime` crate owns everything that runs a map. It depends on `core`, `store` and `net`; `app` and the later headless member (ADR 0001) depend only on `runtime`. Its API follows the glossary. An `Installation` is opened with `open(data_dir, transport)`, holds the one Arti client (ADR 0003), and offers `create_map`, `join(invite)`, `leave` and `shutdown`. Each map an installation belongs to is a `Member`. A `Member` offers edits that return once persisted, intent calls (`record_jump`, `apply_scan`) that apply pure rules from `core`, a plain snapshot read, the per-character switches, and a status stream. That stream carries `Changed { heads }` with no diffs, each peer's state, `Synced { at }`, and refusals such as `EpochMismatch`. The installation has its own stream for Tor bootstrap progress.

**Every map runs while the app is open**, each with its onion service up and syncing in the background. The active map is only a UI and paste-routing idea inside `app`. Each map is a single **actor** task that exclusively owns its Automerge document and its files. Peer sync sessions (one task per peer) and all edits reach it over channels, never through a shared lock.

## Considered options

- **Put this in `net`:** fewer crates, but `net` would then also have to know about storage and the map's rules, and couldn't be tested as a plain protocol layer. Rejected.
- **Run only the active map:** saves an onion service per idle map, but switching maps would mean waiting for Tor, and auto-mapping into a map that isn't shown would go stale. Rejected.
- **A shared `Mutex<Document>`:** simpler at first, but sync sessions, ESI and the UI would contend for it, and persistence order would be harder to reason about. Rejected in favour of one actor per map.

## Consequences

- The app works offline first. `open` returns at once with every map editable, and onion services come up when Arti finishes bootstrapping. If bootstrap fails, the installation is a single-player mapper and keeps retrying.
- A local edit is appended to the change file before the call returns. Incoming sync changes are appended once per batch. The actor compacts (ADR 0005) when the change file passes a size threshold, and again on clean shutdown. `shutdown` is bounded (about 5 s).
- ESI, SSO and the clipboard stay in `app`. `app` reads each member's switches to decide which members receive a `record_jump`. A headless member has zero characters and never calls it.
- **Known peers** in M2 are the invite's addresses plus every address that completed a handshake, stored in `map.json`. They are dialed when the onion service comes up and redialed every 60 s while disconnected. The M3 peer manager replaces this: see ADR 0022.
- `join` writes the map directory, secret, onion keys and actor ID at once, and starts a member with no document until the first sync adopts a peer's epoch (ADR 0002, ADR 0006). `leave` stops the actor, takes the onion service down and deletes the whole map directory, so the old onion address is gone for good.
- A peer on another epoch is only reported as refused. M2 doesn't merge with it or adopt its epoch.
- The transport is a trait, so the main integration test runs several installations in one process over in-memory streams, through the handshake, sync and persistence.
