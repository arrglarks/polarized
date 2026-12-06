# Close the "nobody online" gap with an always-on member, not a relay

A member who opens the app while no other member is online gets no updates. We chose to close that gap, later, with a volunteer **always-on member**: a headless installation of the same `core` + `net` code, reached through its own onion service like any other peer. We ruled out an encrypted store-and-forward relay. Automerge's sync protocol needs the decrypted document on both ends, so a relay that can't read the map couldn't take part in it. It could only store encrypted snapshots or change batches, which would mean a second sync protocol and key scheme, and the server component this project moved away from. M2 accepts the gap and only shows it in the UI. The headless binary is M3 or later.

## Consequences

- `net` never needs store-and-forward. The transport abstraction moves only live sync messages.
- Everything a headless member needs (the map document, local storage, Tor, the handshake, sync) lives outside the Tauri `app` crate. `app` adds only UI, ESI, clipboard and windows.
- The always-on member is an ordinary member with zero characters and no special status in the protocol. Invites don't flag it. Whoever makes an invite just lists its onion address first.
- Its host can read the map, as every member can, so it adds no new trust.
