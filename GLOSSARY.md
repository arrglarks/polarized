# Polarized

A desktop wormhole mapper for EVE Online where every member keeps a full copy of a shared map and syncs with other members peer-to-peer over Tor.

## Maps and space

**Map**:
The shared document a group of members edits together, identified by its map ID and protected by its map secret. A map nobody else has joined (a personal map) is still a map.
_Avoid_: Chain (when meaning the whole map), board, document

**Epoch**:
One continuous history of a map. A new epoch starts from a snapshot of the map's current state, and members on different epochs of a map don't sync with each other.
_Avoid_: Generation, version

**Re-base**:
Starting a new epoch of a map from its current state, possibly leaving pruned systems and connections out.
_Avoid_: Reset, compaction (compaction means merging a member's locally saved changes, not changing the history)

**Compaction**:
Merging a member's locally saved changes to a map into a single saved copy. It happens on one installation and never changes the map's history or epoch.
_Avoid_: Re-base, pruning, tidy up

**Chain**:
A connected set of systems within a map, over connections in any state. It shows while it has an **anchor**. A map can hold several chains that aren't connected to each other.
_Avoid_: Map (when meaning one connected set)

**Anchor**:
What keeps a **chain** on the view: a home, a pinned system, or an online character of any member in one of its systems. Each anchors its whole chain, over collapsed and expired connections too. In a system without connections a character counts only in J-space, Thera included.
_Avoid_: Holder (a **held jump** is something else), root, owner

**Hidden chain**:
A chain with no **anchor**. It stays on the map unchanged and isn't shown until it has one again. On a member's own view a chain without an anchor can still show for a while: for five minutes after its last online character left, while a panel is open in it, or while the picked **route** goes through it.
_Avoid_: Removed chain (**removed** is something else), archived chain, dead chain

**Home**:
A system the map's members live in. A map has a list of homes, and each **anchors** its chain. In a gated map with an owner key only the owner and the managers add and remove homes; in any other map every member does.
_Avoid_: Pin, staging

**Pin**:
A mark on a system that **anchors** its chain, or the system alone if it isn't connected.
_Avoid_: Home

**Connection**:
The link between two systems through a wormhole pair. It joins the two systems regardless of direction, and two systems can be joined by more than one connection, each with its own wormholes. It is marked collapsed rather than deleted when the hole dies.
_Avoid_: Edge, link, jump

**Jumps away**:
How far a system is from a character on a map: the fewest open connections between the character's current system and that system, 0 for the system it is in. Stargates don't count. A system that open connections don't reach, or any system while the character is in known space that isn't on the map, has no distance.
_Avoid_: Range (that is the **warning range**), hops, distance in light years

**Route**:
A way from one system to another over stargates and open connections, mixed freely. It can go through a **hidden chain**, which shows while the picked route goes through it. It never uses a connection that is expired, or that has outlived every hole type while its own isn't known. Which one is best depends on a setting: shorter takes the fewest jumps, while safer and less secure avoid systems of unwanted security, J-space counting as null-sec, but never refuse them. Its length is counted in jumps, so it can be shorter than the system's **jumps away**, which leaves stargates out.
_Avoid_: Path, autopilot route (that is the EVE client's own, which knows no connections)

**Doubtful connection**:
A connection a **route** could use but that you would rather not count on: its end-of-life stage or mass state is one your settings leave out, or its size isn't known while you have set a smallest hole. Which connections are doubtful can differ between installations. A route through one is shown, marked, only when it is better by your shorter, safer or less secure setting than the route without, or is the only one.
_Avoid_: Risky connection, unsafe connection (safety is about a system's security), likely expired (an expired connection is on no route)

**Destination**:
A system on the Destinations list, which shows whether each one shows on the map, whether a **route** leads there and how long it is. A map's homes are destinations for every member. So are its **map-wide destinations**, which can be added and removed by whoever may do that with its homes. A **private destination** belongs to one installation, which has it on every map.
_Avoid_: Watchlist (EVE's own is for fleet members), waypoint, target

**Imported connection**:
A connection a map took from an outside source, today EVE-Scout, and that still carries that source. It is removed once it expires or its source stops listing it. What lies beyond it stays on the map. In every other way it is an ordinary connection.
_Avoid_: EVE-Scout connection, overlay, external connection

**Hub**:
A system whose wormholes EVE-Scout lists, today Thera and Turnur, while the map shows a connection imported from there.
_Avoid_: Home, any system with many connections

**Dead end**:
A system that is on the map only through one imported connection to a hub, with nothing beyond it. A hub's dead ends are folded into one card until a member unfolds them, on their own screen only.
_Avoid_: Leaf, the last system of a chain

**Removed**:
The state of a connection that a member or the app took off the map. Only the connection itself is removed; what lies beyond it stays on the map and shows while it has an **anchor**. A map can have its expired connections removed automatically, an option that its members share and that is off at first. A removed connection comes back if it is added again, and is left out at the next re-base. Earlier versions also removed systems, and those stay removed until they are added again.
_Avoid_: Deleted, hidden (a **hidden chain** is still on the map), pruned (pruning is what the re-base does to it)

**Wormhole**:
One end of a connection: the in-game object in one system, with its own signature and hole type (e.g. `H296` on one side, `K162` on the other).
_Avoid_: Hole when it is ambiguous with Connection (otherwise "hole" is an accepted short form)

**Unknown system**:
A stand-in on the map for the far side of a wormhole until someone learns which system it leads to. It is not an EVE system, and it is replaced by the real system once that is known.
_Avoid_: Empty system, placeholder node

**Class**:
The kind of space a wormhole leads into: high-sec, low-sec, null-sec, Pochven, Thera, or a J-space class (C1 to C18). Static data gives it from the hole type, except for a K162; for an unknown system a member can also set it by hand, which counts only while the hole type gives none. A known far system's class beats a hand-set one.
_Avoid_: Leads to (that names the system a wormhole leads to)

**Size**:
The biggest ships a wormhole lets through, bucketed from its hole type's max jump mass: S (under 62,000,000 kg), M (up to but not including 375,000,000 kg), L (up to but not including 1,000,000,000 kg) or XL (1,000,000,000 kg and over). A connection's size is its non-K162 end's; a K162 has none of its own, and a collapsed connection has none. A member can also set a size by hand, such as from the in-game info; it counts only while the hole type gives none.
_Avoid_: Class (that is where a wormhole leads), jump class, mass

**Possible hole types**:
The hole types a wormhole can still be, given what's known about it and its connection.
_Avoid_: Suggestions, candidates

**Inferred hole type**:
The only possible hole type left, when exactly one is.
_Avoid_: Guessed type, auto type

**Signature**:
A scannable site in a system, identified there by its sig ID (e.g. `ABC-123`); it may turn out to be a wormhole, data, relic, gas, combat or ore site.
_Avoid_: Sig ID when meaning the whole site, anomaly (that is a different scan group)

**Signature kind**:
What a signature is at a glance: its scan group and group taken together, e.g. wormhole, relic or combat anomaly.
_Avoid_: Type (that is a wormhole's hole type), group when the scan group counts too

**Claimed signature**:
A wormhole signature that a connection's wormhole has been matched to, by a jump that resolves its unknown system, by naming where it leads, or by hand for a connection already on the map. A signature is claimed by at most one connection; when members' edits claim it for more, that is a conflicting claim. A removed connection claims nothing while it is off the map, except a signature its EVE-Scout import wrote and nobody has edited. An unclaimed wormhole signature stands for an unknown system instead.
_Avoid_: Root signature, linked signature

**Leading signature**:
The signature that leads into a system from one it is connected to: the one to warp to there. The map shows it, by its first letters if they tell it apart, on the connection's line at the card of the system it leads into. The **web** shows both of a connection's signatures, each at the other system's card. The **tree** shows only the one on the way out, from the system before it, and which of the two that is depends on the home. A setting can hide them on the lines, in both; an unknown system's card always has its own.
_Avoid_: Entry signature, way in

**Founding signature**:
The claimed signature a connection was created from, which is part of that connection's identity. It can be pointed at a different system (a **re-point**), or switched for another signature or for none, which puts another connection in this one's place. A connection mapped from a jump that claimed no signature has none.
_Avoid_: Root signature, origin signature

**Re-point**:
Pointing a founding signature at a different system, onto a new hole or onto an open end of a connection already on the map. What lies beyond the old hole stays on the map.
_Avoid_: Re-target, re-link

**Conflicting claim**:
A wormhole signature claimed for more than one connection still on the map: members claimed it without seeing each other's edits, or undo brought a removed connection back after its signature was claimed for another. The map shows it to every member until one of them keeps one claim or none.
_Avoid_: Duplicate claim, double claim

## Wormhole state

**Reported state**:
What a member saw in game and recorded, such as end of life or mass reduced, with when it was reported. It always takes precedence over an estimate.
_Avoid_: Status (ambiguous)

**Estimate**:
The expiry or end-of-life state worked out from first-seen time and the hole type's lifetime.
_Avoid_: Timer (when meaning the computed value)

**End of life (EOL)**:
The last part of a wormhole's life, four hours or less, in two stages the game shows: EOL 4h, then EOL 1h.
_Avoid_: EOL threshold (EOL starts at fixed times set by the game, not by a setting)

**EOL 4h**:
The first stage of end of life, when a wormhole has four hours or less left. An EOL report of this stage gives it four hours from the report.

**EOL 1h**:
The second stage of end of life, when a wormhole has one hour or less left. An EOL report of this stage gives it one hour from the report.
_Avoid_: Critical (that is a mass state)

**EOL report**:
A member's report that a wormhole was at EOL 4h or EOL 1h when they saw it, or an imported connection's source reporting EOL 4h. It sets how long the wormhole has left, its stage's four hours or one hour from the report, in place of the estimate from first seen, whatever its hole type. A wormhole or signature has at most one: a newer report replaces it, whatever its stage. Clearing it puts the wormhole back on its estimate.
_Avoid_: EOL 1h report and EOL 4h report as separate things, EOL as a flag apart from how long the wormhole has left

**Mass reduced**:
The mass state of a wormhole with under half its mass left.

**Mass critical**:
The mass state of a wormhole with under a tenth of its mass left.
_Avoid_: Critical alone, when it could be read as end of life

**Expired**:
The state of a wormhole that can no longer exist by its remaining lifetime: the time its EOL report's stage allows (four hours or one hour) has passed since the report or, with no EOL report, the hole type's lifetime has passed since it was first seen.
_Avoid_: Collapsed (a member reports a collapse; expiry is only estimated), dead

**Collapsed**:
The state of a connection whose wormholes no longer exist; the connection is kept on the map until it is **removed** or pruned. With expired connections removed automatically, a collapsed one goes when it would have without the collapse.
_Avoid_: Deleted, removed

## People and network

**Character**:
An EVE character logged in through SSO. One person often has several.
_Avoid_: Pilot, player, toon

**Shared character**:
A character switched on in more than one map, so its jumps go into each of them. Anyone in two of those maps could tell they belong to the same installation, so the app asks once before a character becomes shared.
_Avoid_: Linked maps, link

**Installation**:
One copy of the app on one machine, with its own data. It can belong to any number of maps and hold any number of characters.
_Avoid_: Client, node, profile, account

**Setting**:
A preference that belongs to one installation, such as its text size. No other member sees it, and changing it never changes a map. An option every member of a map shares, such as importing EVE-Scout's connections, is part of that map and not a setting.
_Avoid_: Map setting, option (when meaning a setting), preference (but for the **route preference**: whether routes are shorter, safer or less secure)

**Member**:
One installation's place in one map: it holds that map's secret, has its own onion address in that map, and has the characters switched on for that map. An installation in three maps is three members, which other members can't tell are the same installation.
_Avoid_: User, player, pilot

**Always-on member**:
A member on an installation with no UI, run on a machine that stays on so that members who come online while nobody else is around still get updates. It is an ordinary member, with no special status, and has no characters except the gate characters a gated map needs.
_Avoid_: Relay, server, bot

**Active map**:
The map an installation is showing in its main view and overlay; pasted signatures and manual edits go into it.
_Avoid_: Current map, selected map

**Selected system**:
The system in the active map that pasted signatures go into. It follows the jumps and respawns of the **followed character** until you pick a different system, and only one system is selected at a time. A scan pasted during a **held jump** waits, and goes where that jump leads instead.
_Avoid_: Current system, focused system

**Followed character**:
The character the **selected system** follows: of your online characters switched on for the map, the one that jumped or respawned most recently. One that jumps counts as online even if ESI, whose answer can be a minute old, still says otherwise. Picking a system by hand doesn't change which character is followed.
_Avoid_: Active character, main character

**Auto-centre**:
A setting that keeps the map view centred on the **followed character**, moving it there whenever that character's system changes.
_Avoid_: Auto-follow (the **selected system** follows the character whether or not this is on), tracking

**Jump**:
A character travelling from one system to another, through a wormhole, a stargate or otherwise. Only one that may have gone through a wormhole is mapped.
_Avoid_: Connection (that is the link, not the trip), move

**Respawn**:
A character arriving in a system by waking up in a clone, after a pod death, self-destruct or clone jump, instead of travelling there. It moves the selected system as a jump does, but never maps a connection. It never ends in J-space, except in Thera.
_Avoid_: Jump, death, podding (a clone jump is a respawn with no death)

**Local chat log**:
The file in which a character's EVE client records its Local channel, including each system the character arrives in. Polarized uses only those arrivals, never what players write.
_Avoid_: Gamelog (a different file, which Polarized doesn't read), chat log (when another channel's could be meant)

**Jump source**:
What a character's jumps are currently taken from: its **Local chat log** or ESI. Each character has one at a time, and it can change during a session.
_Avoid_: Leader, leading log, primary

**Held jump**:
A change of system in the **Local chat log** that may be a **respawn**, so it isn't mapped until ESI settles which it was, or stays silent too long. Meanwhile, on a map where the new system isn't showing, the character and the **selected system** stay where they were. Where it shows without an **anchor**, they move there, but the character anchors its old **chain** until the jump is settled.
_Avoid_: Pending jump, provisional jump, unconfirmed jump

**Peer**:
A member as seen from the network: the other end of a sync session.
_Avoid_: Node, client (when meaning a member)

**Known peer**:
A member that another member has an address for and counts as part of the map: one listed in the invite it joined with or in a later invite to the same map, or one it has already connected to (in a gated map, connected to and seen pass the gate). A member it has only heard of through the **online list**, or knows only from the **roster**, isn't a known peer until the two connect.
_Avoid_: Contact, bootstrap node

**Online list**:
The members of a map that are online, as each member knows them, with their **presence**. Members pass it on to each other, so everyone finds everyone, even those no invite lists. A member without characters is on it too.
_Avoid_: Peer list, member list, roster (that is every character ever switched on)

**Invite**:
The text a member sends privately to let someone join a map. It contains the map's secret, so anyone who sees it can join until the members move to a new map.
_Avoid_: Link, code, token

**Gated map**:
A map whose members must each show characters in an allowed corporation or alliance, as well as hold its secret. Whether a map is gated, and which corporations and alliances it allows, is fixed when the map is created.
_Avoid_: Private map, restricted map, corp map

**Access policy**:
The corporations and alliances a gated map allows. It is part of the map's identity, so changing it means moving to a new map.
_Avoid_: Allow-list (when meaning the policy as a whole), ACL (when meaning the corps and alliances), whitelist

**ACL**:
The characters a gated map admits, within its access policy. It is optional and can be changed without moving to a new map: being on it never lets in a character outside the access policy, and a character taken off it is cut off at once.
_Avoid_: Character list, allow-list, whitelist, roster

**Owner**:
The one member of a gated map who chooses its managers. It can also change the ACL, the homes and the map-wide destinations and rename the map, as a manager can. It starts as the member who created the map and can be handed to a manager.
_Avoid_: Admin, creator (when meaning the current owner), leader

**Manager**:
A member of a gated map whom the owner allows to change its ACL, its homes and its map-wide destinations and to rename it. Being a manager grants nothing else: managers edit the rest of the map like any other member.
_Avoid_: Admin, moderator, officer

**Signing key**:
A member's own keypair for one gated map, made when it creates or joins the map and never used for another. The owner and the managers are known by their signing keys; the founding owner's public key, the **owner key**, is part of the map's identity.
_Avoid_: Identity key, character key

**Binding**:
A member's claim, signed with its signing key, that the key is at its onion address in a map, so the app can show a role through that member's characters on the roster.
_Avoid_: Key mapping

**Gate character**:
A character switched on for a gated map. It must be in the map's access policy, and on its ACL if the map has one; it is shown to every member, and proven to each one its own member connects to. The others take it from those.
_Avoid_: Main, proof character

**Gate login**:
An EVE login that only proves to peers who a character is and grants no access to anything. The always-on member uses one for each of its characters. The app needs none: the login it tracks a character with proves the character too. It keeps using the gate logins that its earlier versions made.
_Avoid_: Auth token, gate token (when meaning the login rather than one token from it)

**Membership handshake**:
The exchange at the start of every connection where both peers prove they hold the map's secret without revealing it, and check they are on the same epoch, before any part of the map is sent.
_Avoid_: Login, authentication (when meaning this exchange specifically)

**Presence**:
Which character is where, in which ship, and whether online. Members pass it on with the **online list**, so it also reaches those not connected to the character's member. It is short-lived and never part of the map. An online character **anchors** its chain. In J-space, Thera included, its system shows even if it isn't on the map or is removed. That writes nothing: the first edit in the system, such as a pasted scan, adds or restores it. Presence from a member that hasn't been heard from recently is stale: still shown, marked with its age, until it is dropped.
_Avoid_: Location (when meaning the shared, live state)

**Kill**:
The destruction of a ship, capsule, structure or deployable in a system, as zKillboard published it. Every kill counts, including one done only by NPCs and a capsule lost right after its ship.
_Avoid_: Killmail (that is the game's own record of it), loss, death

**Recent kill**:
A kill whose own time is at most three hours ago, however late it arrived. Only recent kills are shown on a map and shared between members.
_Avoid_: New kill, live kill

**Kill warning**:
What tells a member that a kill happened near one of its online characters: a kill not done only by NPCs, at most 15 minutes old and within the warning range on the active map. Kills reach zKillboard late or never, so having no warning doesn't mean a system is safe.
_Avoid_: Alarm, intel, alert (that is the sound or OS notification a warning can come with)

**Warning range**:
A setting: the most jumps away from a character a kill can be and still give a kill warning. 0 means only the character's own system.
_Avoid_: Jump range (that is a ship's jump drive), radius

**Kill reader**:
The member currently reading zKillboard's feed for a map, whose kills reach the other members. Any member can be the kill reader, and it changes by itself when that member stops.
_Avoid_: Leader, fetcher, host

**Presence shown**:
A setting, chosen for each character in each map, of which parts of that character's presence the map's other members see: its system, and its ship with or without the ship's name. Whether it is online is always shown, and its jumps still go into the map whatever is hidden.
_Avoid_: Visibility, privacy, sharing (a **shared character** is something else)

**Roster**:
Every character that has been switched on in a map, with the member it belongs to and when it joined. It is part of the map, so every member sees who the map is shared with, and a member's characters leave it only when that member leaves the map or is revoked.
_Avoid_: Member list, character list, offline list

**Layout**:
Where each system sits in the map view, worked out automatically from the systems and connections shown. It is never part of the map. There are two, the **tree** and the **web**, and which one an installation uses is a setting.
_Avoid_: Positions (when meaning something members set or share)

**Picture**:
One result of a layout: the place of every card, the way every line goes, and where its label and its **leading signatures** sit. In the **web** each picture is worked out from the one before, so an installation keeps the last one of every map.
_Avoid_: Drawing, layout (that is how a picture comes about), screenshot

**Tree**:
The layout in which chains grow from their home in one direction, the **tree direction**. It comes out the same for every member who sees the same systems and connections with the same tree direction. Members who know of different online characters can see different chains.
_Avoid_: Chain (a chain is drawn as a tree, but may contain loops)

**Web**:
The layout in which chains grow from their home in every direction, with as few crossing lines as possible. Where a system sits also depends on where it was before, so members can see the same map arranged differently.
_Avoid_: Free-form (nobody can drag cards), network, graph

**Tidy up**:
Having the whole map drawn from scratch in the **web**. A member does it for their own picture only, and it never changes the map.
_Avoid_: Compaction, reset, re-layout

**Tree direction**:
The way chains grow from their home in the **tree**: left to right, or top to bottom. It is a setting. The **web** has none.
_Avoid_: Horizontal, vertical (ambiguous: they could mean how chains grow or how siblings stack)
