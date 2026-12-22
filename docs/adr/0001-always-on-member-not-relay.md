# Close the "nobody online" gap with an always-on member, not a relay

A member who opens the app while no other member is online gets no updates. We chose to close that gap, later, with a volunteer **always-on member**: a headless installation of the same `core` + `net` code, reached through its own onion service like any other peer. We ruled out an encrypted store-and-forward relay. Automerge's sync protocol needs the decrypted document on both ends, so a relay that can't read the map couldn't take part in it. It could only store encrypted snapshots or change batches, which would mean a second sync protocol and key scheme, and the server component this project moved away from. M2 accepts the gap and only shows it in the UI. The headless binary is M3 or later.

## Consequences

- `net` never needs store-and-forward. The transport abstraction moves only live sync messages.
- Everything a headless member needs (the map document, local storage, Tor, the handshake, sync) lives outside the Tauri `app` crate. `app` adds only UI, ESI, clipboard and windows.
- The always-on member is an ordinary member with zero characters and no special status in the protocol. Invites don't flag it. Whoever makes an invite just lists its onion address first.
- Its host can read the map, as every member can, so it adds no new trust.

## Amendment: gated maps need a gate character (ADR 0014, ADR 0018)

"Zero characters" holds only for ungated maps. A member of a gated map needs at least one switched-on gate character, or it neither dials nor accepts peers (ADR 0014). So on a gated map the always-on member runs a gate character, which the host logs in on the box with a gate login (no scopes) and which must pass the access policy, and the ACL if the map has one, like any other. It is shown on the roster and to every peer, as gate characters are. We kept ADR 0014 as it is: letting members with no character sync a gated map would let anyone holding a leaked invite run one. See [#394](https://github.com/arrglarks/polarized/issues/394).

- **It never tracks a character.** It has no tracking login, so it shows no presence and records no jumps. On ungated maps it still switches on no character.
- **It never holds a role.** It doesn't create maps, so it is never the owner, and it doesn't sign ACLs or managers lists: it has no user to confirm one. It still makes its signing key and binding, and fetches snapshots, as every member does (ADR 0018).
- **Its gate refresh tokens are kept in a file** in its data directory, readable only by its user, because a headless box has no unlocked OS keychain. A gate token has no scopes, and it is no use without the map's secret, which is already a file on the same disk (ADR 0005). Tracking refresh tokens stay in the OS keychain only.
