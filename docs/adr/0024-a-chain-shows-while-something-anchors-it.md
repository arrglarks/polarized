# A chain shows while something anchors it, and removing a connection takes only the connection

A map's chains are shown by what **anchors** them: a home, a pinned system or an online character, each for its whole chain. Removing a connection marks only that connection removed. What it cuts off stays on the map, and each app works out on read whether something still anchors it. A chain that nothing anchors is a **hidden chain**. It stays on the map unchanged, and nothing is written when it is hidden or comes back. See [Spec: show every chain that a home, a pin or an online character anchors](https://github.com/arrglarks/polarized/issues/745).

ADR 0011 rejected this option for two reasons. What disappears could drift from what the user confirmed: now nothing is confirmed, as nothing beyond the connection is lost. And a jump into a hidden system would bring back everything beyond it, stale: that is now what is wanted, as members lost chains still in use, and kept dead connections on the map to save them.

## What anchors a chain

- **A home, a pinned system, or a system with an online character in it**, any member's, in J-space or K-space. A chain is everything reached over connections in any state, collapsed and expired ones too. So marking a hole collapsed never makes systems vanish.
- **A system without connections** is a chain of one. A home and a pin show it. A character shows it only in J-space, Thera included, so characters docked in Jita put no lone Jita on the map.
- **An online character in J-space shows its system even if that isn't on the map or is removed** ([#607](https://github.com/arrglarks/polarized/issues/607)). A member has to be able to scan the system their character is in before it jumps out. The card comes from presence alone, stands by itself without any removed connections, and goes when the last online character leaves. The first edit in such a system (a pasted scan, its label or notes, a signature) adds it to the map or clears its mark in the same commit. We decided against keeping the card of a scanned, unconnected system until someone removes it: abandoned cards would pile up, and unpinning a scanned system would no longer hide it.
- **A removed system anchors nothing with its pin**, but a home always shows. Only versions before this rule marked systems removed, and chains removed then stay removed.
- **A stale character counts** until it is dropped. A member's own character whose EVE login has expired doesn't, as nobody knows where it is. One whose location is hidden from the map counts on its own installation only.
- **A character is where the map shows it.** With a held jump ([#541](https://github.com/arrglarks/polarized/issues/541)) that is the old system, unless the new one is showing anyway. To find that out, all characters with a held jump are first placed in their old systems, and then each new system is checked. So no character puts its own new system on the view, and the order doesn't matter. Another character in the new system does show it. If the new system shows without an anchor, the character is shown there but goes on anchoring its old chain until the jump is settled, and its peers and the imports are told of the old system. Otherwise a jump that never happened would end the chain's five minutes and then start them afresh.

## Consequences

- **Presence decides what shows, not what is written.** Members don't all know the same online characters. If writes depended on them, the same edit could delete other signatures or map a jump differently.
- **The exception is adding EVE-Scout entries**, because every app writes an entry identically, so differing members end up with both sets. Following and retiring must not depend on presence, as one member's app would then retire an import that another's keeps.
- **A chain can show on one member's view without an anchor:** five minutes after its last character left, with a panel open in it, or for a picked route. That decides nothing that is written, not even which imports are added.
- **Routes use what the view hides**, as a hidden chain may be the only sign of a way that is still open.
- **Members' views can differ**, by who is known to be online and by the three reasons above.
- **It needs a new protocol generation**, as an older app would show hidden chains as detached ones and could still mark whole chains removed, by itself when an import expires.
- **One function in `core` decides which chains show.** Everything that depends on what a member sees asks it: the view, the Destinations list, pastes, waiting scans, held jumps, kills and kill warnings.

## Considered options

- **Marking what lies beyond, but clearing the marks on login:** a write for every login, and members would write different things. Rejected.
- **A separate action to remove a whole chain:** removing its first connection hides it. Rejected.
- **Bringing back chains removed before the update:** which marks were only taken along is a guess, and it would bring back chains members had cleared away. Rejected.
