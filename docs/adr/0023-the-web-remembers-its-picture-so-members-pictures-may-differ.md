# The web remembers its picture, so members' pictures may differ

Until now the same map gave the same picture for every member, as nothing but the map went into it ([#17](https://github.com/arrglarks/polarized/issues/17)). That still holds for the **tree** with one tree direction, among members who know of the same online characters: those decide which chains show ([ADR 0024](0024-a-chain-shows-while-something-anchors-it.md)). In the **web** the next picture is worked out from the map *and* the picture before it, so where a system sits depends on what this installation has shown so far. Two members can see the same map arranged differently, and the setting says so ([spec #688](https://github.com/arrglarks/polarized/issues/688)).

A picture without crossings has no order that the map dictates, as the tree has. One more connection can make quite another arrangement the best one. Worked out from the map alone, the web would then move cards all over, homes included, and nobody would recognise it. Going on from the last picture, homes stay, and other cards move only to undo a crossing or a line behind a card, a few at a time.

## What is remembered, and where

- **Each installation saves its own picture of each map**, as the file `web.json` in the map's directory ([ADR 0005](0005-plain-files-no-sqlite-secret-on-disk.md)): each card's place, which systems were connected, for each unfolded hub which cards made way, and the places of what has gone from view. It is saved whenever the UI takes over a new picture, whatever that came from.
- **The places of what has gone from view are saved too**, for the 1,000 cards that went last ([#745](https://github.com/arrglarks/polarized/issues/745)). A chain hides when its last anchor goes and shows again days later ([ADR 0024](0024-a-chain-shows-while-something-anchors-it.md)), and by then the app has often been restarted. Without its places it would be new to the web each time. With each place go the connections the card left with, by ID and first seen: a card goes back only if one of those holes is back. The file has all cards that have gone, those of removed connections included, as the UI can't tell them from a hidden chain's and needn't: a removed hole doesn't come back by itself. The limit keeps the file small, and is a guess.
- **Places never go into the map or to a peer.** Every write there is permanent ([ADR 0002](0002-rebase-into-epochs-never-delete.md)), and one change can move many cards.
- **It is in the map's directory, not in the webview's storage**, because it lists the map's systems: leaving the map deletes it.
- **Rust stores it without reading it** ([ADR 0008](0008-ui-contract-state-topics-typed-events.md)). The UI alone knows what is in it and gives it a format version. A missing, unreadable or newer file counts as none, and the map is drawn from scratch.
- **What an installation missed** while the app was closed, or showed another map or the tree, is one update of the last picture. If fewer than half of the systems shown were in that, the map is drawn from scratch. A system whose place is saved counts as one that was, also if it had gone from view: otherwise the map would be drawn from scratch when most chains were hidden the last time and show at the next start. Drawing from scratch, as a **tidy up** does, forgets the places of everything that isn't showing.

## Work is counted in tries, never in time

The search for a picture stops after a number of tries, not of milliseconds. The same earlier picture and the same updates then give the same picture on every machine: a slow computer only takes longer. If time counted, two members who saw the same changes would still drift apart, a fault that somebody reports couldn't be repeated, and the saved positions that the tests compare would differ from machine to machine.

## Considered options

- **The picture from the map alone**, as in the tree: the same for everyone who sees the same chains, and nothing to save, but it moves most cards with many changes. Rejected for the web. It is what the tree is for.
- **Places in the map, the same for everyone:** members could say "top left" to each other. But every update would add places to a history that can't be shortened, and members who add systems at the same time would each write places that don't go together. Rejected.
- **One member's picture sent to the others:** no history, but whose counts, and what a member who was offline does with their own, would need rules, and a peer could rearrange everyone's map. Rejected.
- **The picture only in memory:** nothing on disk, but each start of the app would draw the map from scratch, and it would look different after every restart. Rejected.

## Consequences

- Members can't describe a system to each other by where it is. Names and labels are for that.
- A picture can collect crossings that one drawn from scratch wouldn't have. A **tidy up** draws it from scratch, for the one who asks for it only.
- A new version that places cards better changes no map that has a picture until the next update or tidy up. A new version of the file's format has to go on reading the old one, or every member's maps are drawn from scratch once.
- A chain that was hidden during a tidy up is placed as new when it shows again.
- An older app takes a newer file for none, and saves its own over it.
- Switching to the tree and back, or between maps, isn't a way to tidy up: the web goes on from the picture it had.
