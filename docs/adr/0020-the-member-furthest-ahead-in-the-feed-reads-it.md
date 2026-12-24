# The member furthest ahead in zKillboard's feed reads it for the others

Members of a map share the kills one of them reads from zKillboard (ADR 0019), so they need to agree on who reads. zKillboard's feed is one static file per kill, numbered in order, the same for every client and kept for at least 24 hours. So each kill message also carries the highest feed number its sender knows has been read, and that number alone decides who reads. See [Decide: which member fetches kills and how others take over](https://github.com/arrglarks/polarized/issues/386) and the [research on zKillboard's feeds](https://github.com/arrglarks/polarized/issues/384).

- **Waiting.** While the number a member hears from others keeps rising, it doesn't read. If it hasn't risen for 2 minutes plus a random 0 to 60 s, the member starts reading from the next number. The random part usually means only one member steps in.
- **Stopping.** A member that is reading stops when it hears a number higher than its own. The member furthest ahead never hears one, so honest members can't all stop at once. If two read at the same time, one soon falls behind and stops.
- **Passing on.** A member passes a number on only if it is higher than the one it holds, and after the kills that came with it. A message may carry a number and no kills.
- **A number vouches for its kills.** A member that drops kills from a peer which may be real takes no numbers from that peer either, so it neither relies on them nor passes them on. If the kills came too fast, that lasts until the member has read the feed to its end itself. If they were dropped as from the future, its own clock may be behind, and it lasts for the rest of the session. It counts only against that peer.
- **Any running installation may read**, with or without online characters, unless its user has switched kills off. Then it never contacts zKillboard, but still passes on the kills and numbers it hears, so members who get them through it aren't cut off ([#387](https://github.com/arrglarks/polarized/issues/387)). An always-on member (ADR 0001) gets no preference, but tends to end up reading because it never quits.
- **One read serves all of an installation's maps**, and it goes on while any of them has no other reader. A gated map with no character switched on doesn't count: it is disconnected from its peers (ADR 0014), so it would never hear a number, and the installation would read all day for a map that gets no updates. Switching a character on again works like starting up ([#391](https://github.com/arrglarks/polarized/issues/391)). The number heard in each map is kept apart and never repeated in another (ADR 0003). When several maps need a reader, it resumes from the lowest of their numbers.
- **A number is checked before resuming from it**, by fetching that file once. If it is missing, the number is made up or more than a day old. The member drops it, ignores that same number if it hears it again, and goes on from its own last number.
- **Starting up.** A member that has just started waits as above, unless one of its maps has no other known peer; then it reads at once. With no usable number, it asks zKillboard for the current one and goes back only as far as recent kills are kept, which is three hours (#387). It skips older ones the same way when its number is further back than that.
- **No local clock decides what is shared.** The reader judges whether a kill is recent by the upload time in the same zKillboard file, and every member keeps passing on a kill that is too old only by its own clock (ADR 0019).
- **When reading fails**, the number stops rising and others take over from their own addresses. A blocked member waits as long as zKillboard says. After each failure in a row a member waits longer, from 6 s up to 1 minute. It never reads more than 5 files a second, a third of zKillboard's limit, because members behind one address share that limit.

## Considered options

- **A fetch time noted in the map**, as for EVE-Scout (ADR 0015): that suits one fetch every 5 minutes. A feed with about 10 kills a minute would write to the document's history all day.
- **Elect a reader** (for example, the lowest actor ID among online peers): members would have to agree on who is online, and it still needs a fallback for when the elected member's feed fails. The number covers both.
- **Send only kills, with no number:** the next member would have to find its place again from zKillboard's pointer, which can be 10 minutes old, and nothing would tell members who read at the same time which of them should stop.
- **Every member reads for itself:** simplest, and the files are static. But each member would download 14,000 to 20,000 files a day, and members behind one address could be blocked together.
- **Prefer an always-on member:** it would need a flag in the protocol, which ADR 0001 rules out, and it gets there without one.

## Consequences

- A takeover delays kills by 2 to 3 minutes and loses none, as long as someone reads again before the recent ones expire. Kills reach zKillboard minutes late anyway.
- Members who can't reach each other each get a reader, and go back to one when they reconnect.
- One made-up number costs a map one such delay. A hostile member who keeps sending rising ones can hold every reader off. We accept that, as ADR 0004 and ADR 0019 accept similar harm.
- A wrong clock can make a member show the wrong kills to itself, but not to others. One that is behind makes the member read the feed itself, so there can be two readers until it is the one furthest ahead.
- A made-up kill can be in the future by some members' clocks and not by others', so that some drop it and distrust those that pass it on. Only a member whose clock is behind another's can come to distrust it. Where all are connected, one of those that dropped it reads and the rest follow. Where they aren't, each member whose clock is behind all of its peers' may read until it reconnects. Nobody loses a kill.
- A hostile member can make a relay whose clock is about 3 hours fast, or more, cost those behind it their kills. A kill made up that far in the future makes the relay take every real one for too old, while it still passes numbers on. We accept that too.
- Someone alone with the app open all day downloads the whole feed, 40 to 50 MB a day before compression. An installation with a personal map always reads, and usually ends up reading for its shared maps too.
- In a long quiet spell, such as EVE's daily downtime, or when zKillboard is down, every member ends up trying. They settle on one again when kills return.
- The number is part of the kill message, so changing it once built takes another protocol version, as with ADR 0019.
