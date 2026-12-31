# Members share the EVE-Scout fetch through a fetch time noted in the map

Spec #131 had every running installation fetch EVE-Scout's feed every 5 minutes. But an import is worked out from the feed alone, so one member's import is exactly what every other member would have written. Now each member that imports a good copy also notes when it fetched it, in the map document's root `eve_scout_fetched_at` (Int, ms), in the same edit. It writes only a later time than the map already holds, and nothing while the import is off. The note syncs with the import. Before polling, an installation looks at every map it would import into. While each of them notes a fetch newer than this installation's own last fetch, it waits until 5 minutes plus a 60 s grace after the oldest of those fetches. Then it fetches as before, for all its maps.

The grace makes one member the fetcher for a map. That member's own next fetch is due 5 minutes after its last one, and everyone else's is due 60 s later, by which time the new note has synced. If that member quits, its fetch fails, or its import fails, nothing new is noted, and the others take over about 6 minutes after its last fetch. Members who can't reach each other each fetch for themselves, as before.

There is no leader election and nothing new on the wire. The note is an ordinary last-write-wins field, and an installation counts it from the time it gives or the time it was first seen, whichever is earlier. So a member whose clock runs ahead can hold others off for one interval at most. A member whose clock runs behind only makes others fetch sooner, which is what happened before.

## Considered options

- **Leave it as it was:** N members on a map make N requests every 5 minutes, each for the same unfiltered list.
- **Elect a fetcher** (for example, the lowest actor ID among online peers): this needs presence to be agreed on and changes the protocol, and it still needs a fallback for when the fetcher's fetch fails. The note already covers that.
- **Send the feed copy to peers over the sync channel:** this saves the fetch for maps where no entry touches, but adds a message type, and peers would have to trust another member's copy for retirement by absence. Only the imports themselves need to travel, and they already do.
- **Trust the note's time as written:** simpler, but one member with a clock an hour fast would stop everyone else from fetching for an hour after it quit.

## Consequences

- Spec #131 §1.2 ("one fetch per installation every 5 minutes") now holds per map, among members who sync. §12.5 changes: the header chip's "N min ago" and an import's Checked row count the latest good fetch by this installation or by another member, and misses count only polls after it. The chip state is still worked out locally. The one new thing in the map is the fetch time.
- Each fetch adds one small change to each map it imports into, about one every 5 minutes, whoever made it. Before, an import with nothing new wrote nothing.
- A member that doesn't fetch has no feed copy of its own, so it doesn't retire imports by absence. The fetching member does, and those retirements sync. Retirement by each map's own clock still runs on every member.
- An installation with several maps fetches for all of them if any one of them lacks a recent note from another member, for example a personal map.
- A re-base (#244) may leave the note out. A new epoch without it just fetches at once.
- With the anchor rule (ADR 0024), which entries a member adds also depends on the online characters it knows of, though not what each entry writes. So one member's import can lack entries that another would have added, for example around a character only the other knows of. They come once a member that knows of the character fetches. Imports appear only after a fetch anyway, so up to about five minutes after someone arrives.
