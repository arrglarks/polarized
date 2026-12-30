# Members pass zKillboard kills on in short-lived peer messages, unfiltered and unchecked

Members of a map share the kills one of them reads from zKillboard, so they don't each read the feed. Kills travel in their own peer message, next to presence. They are held in memory only and are never part of the map document. A member shares every recent kill in New Eden, not only those in the map's systems, and each member picks out the ones on its map. A member passes on each kill it hasn't seen before to its other connected peers in that map, and when two members connect, each sends the other all the recent kills it holds. The killmail ID identifies repeats. See [Decide: how kills travel between members](https://github.com/arrglarks/polarized/issues/385) and the [research on zKillboard's feeds](https://github.com/arrglarks/polarized/issues/384).

- **Kills from members aren't checked**, as presence isn't. A hostile member can already wreck the map (ADR 0004), so a made-up kill adds little. Impossible ones are dropped, such as a kill dated in the future or too old to show, or with numbers too high for the UI. One too old only by the member's own clock isn't shown but is still passed on, until a newer kill shows that it is too old whatever the time. What an installation read from zKillboard itself beats any member's copy; between two members' copies, the first received stays.
- **A kill received in one map stays in that map.** An installation in several maps never shows it in another or passes it on there. Otherwise someone in two maps could send a made-up kill into one, see it turn up in the other, and learn that two members are the same installation (ADR 0003). Kills the installation read from zKillboard itself go to all its maps, except a gated map with no character switched on: that one is disconnected from its peers (ADR 0014) and takes no kills until one is switched on ([#391](https://github.com/arrglarks/polarized/issues/391)).
- **In a gated map, the gate deciding who syncs is enough.** Kills and feed numbers travel only in a session where both sides passed the gate, and the message carries nothing for the gate to check. A kill isn't tied to any of the sender's characters, so one that passes is enough, and kills from a peer dropped later stay until they are too old to show.
- **A kill names no pilot, corporation or alliance.** It carries the killmail ID, system, kill time, the victim's ship type, whether only NPCs did it, and its ISK value. CCP's developer licence restricts tracking players, and a link to zKillboard shows the rest.

## Considered options

- **In the map document**, like the EVE-Scout fetch time (ADR 0015): simple, and older versions would still sync. But some 600 kills an hour, or even only the map's own, would stay in the document's history until the next re-base, for data that matters for about an hour.
- **Only kills in the map's systems:** almost no traffic. But a system scanned a minute ago would show none of its last hour's kills, which is when they matter most, and members whose copies of the map are briefly out of step would drop kills the other needs. Sharing all of them costs about 15 KB an hour per copy sent.
- **Checking each kill:** the hash proves nothing, since anyone can compute a valid one for an invented kill, and it doesn't cover the system. Only ESI, or reading the feed again, settles it. Checking only the kills on a map would hint to CCP or zKillboard which systems are on it.
- **Not passing kills on**, like presence: members connect only to peers they know from an invite or an earlier connection, so one not connected to the member that reads the feed would get nothing.

## Consequences

- An unknown message type closes the session, so this takes a new protocol version for all three kinds of map. Members on older versions can't sync with those on newer ones until they update. So does adding a field to a kill later.
- Someone in the map can cause false warnings, or crowd real kills out with made-up ones. Limits keep that from filling memory: at most 200 kills and 8 KiB per message, one message a second to each peer after a burst of 25 (faster ones are dropped), and the 5,000 newest kills kept per map.
- An installation in several maps can hold the same kill once per map.
- When nobody who holds recent kills is online, they have to be read from zKillboard again, which keeps them for at least 24 hours.

## Amendment: presence is passed on too (ADR 0022)

Members now pass presence on as well, and find each other through the online list ([#680](https://github.com/arrglarks/polarized/issues/680)). So "like presence" under *Not passing kills on* no longer holds, and members connect to others than those they know from an invite or an earlier connection. Kills still travel as described here.
