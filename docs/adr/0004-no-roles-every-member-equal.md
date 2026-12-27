# No roles: every member is equal, with no signed operations

Every member of a map can read and edit all of it. There are no read-only members and no admins in M0–M2, and **signed operations with per-member roles are ruled out**, not just deferred. Read-only would protect nothing that matters. Every member holds the full document, so a read-only member still sees the whole map, and roles could only restrict writing. Restricting writing doesn't fit Automerge either. Changes form a hash-linked graph, so a peer that rejects one change must also reject every change built on top of it, honest ones included. Peers that check permissions differently, or haven't checked yet, would end up with maps that no longer match. And in EVE the scouts are the ones doing most of the mapping, so a read-only scout role works against how the app is used.

## Considered options

- **Full roles with signed operations:** a keypair per member, and every peer checks every change against its author's role. Rejected, for the reasons above.
- **Admin-signed control actions** (invites and revocation signed by an admin key, with edits open to everyone): deferred to M3+, when revocation is built. Revocation already creates a new map ID, secret and invite, so an admin public key can be added to the new map's invite then. Nothing in M0–M2 has to change for that.
- **No roles:** chosen.

## Consequences

- M0–M2 hold no member or admin keys. Anyone holding the map secret can start a revocation, so kicking someone is a social decision, not one the software enforces.
- The invite format must leave room for an admin public key later, via its version field. Until such a key exists, the first move to a new map has to be confirmed by members out of band, because a spy still in the map could otherwise send a fake one.
- Each member writes under its own Automerge **actor ID**. It is random, created once per member (one installation's place in one map), stored locally and never reused across maps, so actor IDs can't link maps (see ADR 0003). `core` takes the actor ID from its caller and never derives it from anything machine-wide. Authorship is unsigned: it lets a group spot a vandal but proves nothing.
- Vandalism has no undo, moderation or blocklist in M0–M2. Recovery uses the revocation mechanism: move to a new map ID and secret, seeded from the map's state as it was before the vandal's changes, using `heads()` and reading state at given heads (ADR 0002).

## Amendment: gated maps have an owner and managers who sign the ACL (ADR 0018)

A gated map now has an **owner** and **managers**, each holding a signing key for the map, and only they can change its ACL ([#393](https://github.com/arrglarks/polarized/issues/393)). These are the "admin-signed control actions" deferred above, brought forward for the ACL alone. Everything else here still holds: every member can read and edit the whole map, edits are unsigned, and there is no read-only role. See ADR 0018.

## Amendment: a gated map's homes are signed too (ADR 0018)

In a gated map with an owner key, only the owner and the managers can add or remove homes ([#465](https://github.com/arrglarks/polarized/issues/465)). The homes are the one exception to unsigned edits and, with the name and the map-wide destinations (below), to "every member can edit the whole map". No change to the document is rejected, for the reason given at the top: the homes are a signed list kept outside it, and updated peers ignore the document's own homes once such a list counts. Every other edit but those two stays open to every member, and all of them stay unsigned. In maps without an owner key, any member still edits the homes.

## Amendment: only the owner and the managers rename a gated map (ADR 0018)

In a gated map with an owner key, only the owner and the managers can rename the map ([#511](https://github.com/arrglarks/polarized/issues/511)). This is a second exception to "every member can edit the whole map", but not to unsigned edits: the name stays in the shared document, and only the member's own app refuses the rename. Peers take any name that reaches them, so an old or modified client can still change it. In maps without an owner key, any member still renames the map.

## Amendment: only the owner and the managers edit a gated map's map-wide destinations (ADR 0018)

In a gated map with an owner key, only the owner and the managers can add or remove map-wide destinations ([#614](https://github.com/arrglarks/polarized/issues/614)). This is the third exception to "every member can edit the whole map" and, like the name, not one to unsigned edits: they stay in the shared document, only the member's own app refuses the edit, and peers take any entry that reaches them. In maps without an owner key, any member still edits them.
