# Per-character jump filtering in gated maps

In a gated map, peers ignore a failing gate character's **presence**, but not its **jumps**. Jumps are not tagged with the character that made them, and peers don't reject them per character.

## Why this is out of scope

A jump doesn't stay a jump in the shared document. `MapDocument::map_jump` writes ordinary edits (`add_system`, `add_connection`, `name_unknown_system`), and those edits sync like any other member's. To filter jumps per character, each edit would have to carry a character ID that the receiving peer checks against the session's passing set. That fails on three counts:

- **It protects nothing against a dishonest peer.** Edits aren't signed (ADR 0004), so the character ID is whatever the sender claims. A tampered client would put a passing character's ID on its scout's jumps. Only an honest client would tag honestly, and an honest client already switches the failing character off in its own hourly re-check.
- **The member's other edits are open anyway.** A member with one passing character can still type the same connections in by hand. Filtering one route for the data does not keep it off the map.
- **Jumps that were already merged can't be undone cleanly.** Automerge changes form a hash-linked graph. Rejecting a change after it merged means rejecting every honest change built on it, and peers that judged differently end up with maps that no longer match (the argument in ADR 0004).

What we have instead: a peer whose characters **all** fail is dropped (`GateDrop`), and an honest member's app stops sending a failing character's jumps within about an hour. ADR 0014 lists the gap under Accepted risks.

Revisit this only if the map gets signed per-member operations, which ADR 0004 currently rules out.

## Prior requests

- #199: "Gated maps: ignore a failing character's jumps, not just its presence"
