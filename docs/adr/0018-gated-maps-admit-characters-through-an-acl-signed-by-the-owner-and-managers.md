# Gated maps admit characters through an ACL signed by the owner and managers

Corp/alliance gating (ADR 0014) lets in everyone in the corp or alliance. Groups want a smaller circle, and a way to cut one person off right away while that person is still in the corp, without moving everyone to a new map ([#393](https://github.com/arrglarks/polarized/issues/393)). So a gated map can have an **ACL**: the characters it admits. A character passes the gate only if it is on the ACL **and** its corp or alliance is in the access policy. The ACL can be edited without moving to a new map. Taking someone off it only works if they can't put themselves back on, and with every member equal (ADR 0004) they could. So the ACL is signed by an **owner** and the **managers** the owner chooses. Those are the first roles in the app. They control the ACL and, since the amendments below, the map's homes, its name and its map-wide destinations, and nothing else.

## The ACL

- **It narrows the access policy and never widens it.** The corps and alliances stay fixed and part of the map's identity, as ADR 0014 sets out. A character on the ACL that leaves the allowed corps is still dropped as ADR 0014 describes. A stolen owner or manager key can shut members out, but can't let anyone in from outside the policy.
- **It is optional.** A gated map with no ACL works exactly as it does now. The owner or a manager can turn the ACL on and off. Turning it off widens access back to the access policy.
- **It holds characters only**, at most 1,000. A manager adds a character by name: the app resolves the name through ESI's public `POST /universe/ids`, and warns, without refusing, when the character isn't in the access policy.
- **A character taken off it is refused at once.** No ESI lookup is needed. Peers refuse it with `Refuse(Gate(NotAdmitted))`. Its own member switches it off as soon as it has that ACL, in the runtime, whether or not an app is following, and the app says "Removed from this map's ACL". It is not redialed and is forgotten right away, unlike ADR 0014's hourly redial and 7-day forgetting, which exist because the corp check can change by itself. (Since [#719](https://github.com/arrglarks/polarized/issues/719) it can still be dialed as an address on the roster, but only while another of its characters there is on the ACL, and not within an hour unless the ACL changes: ADR 0022. The same wait holds if a second invite makes it a known peer again, [#706](https://github.com/arrglarks/polarized/issues/706).) A peer none of whose characters pass is dropped, as now. Switching on a character that isn't on the ACL is refused, with the same reason.
- **A signer can't lock itself out.** The app refuses to sign an ACL that would take every one of the signing member's characters off it, or turn it on without any of them. The signing member's characters are the ones switched on for the map and the ones on the map's roster under its address, switched on or not. The roster alone isn't enough: a character is on it only some time after it is switched on, once its login is saved, the map's onion address is known and the entry is written. When only the roster counted, a signer was meanwhile refused turning the ACL on with its character on it, and could take its only character off while it was on ([#656](https://github.com/arrglarks/polarized/issues/656)).

## Owner and managers

- **A role belongs to a member's signing key for this map.** It is a new keypair, made once per member per map, so maps can't be linked (ADR 0003). A character can't hold a key, because CCP signs nothing we could build on. The UI shows a role through that member's characters on the roster. To tie a key to the roster, each member signs a **binding** of its key, the map and its onion address for the map, and sends it with its snapshots. A peer checks the binding a member shows for itself in the handshake against the address it connected with; bindings passed on from others are only signature-checked. The roster's entries name their member by that address, so the UI names a key by the roster's characters at the address its binding gives. A key with no binding, or no character on the roster yet, is shown as such.
- **The owner** starts as the member who created the map. Its public key is part of the map's identity: it travels in the invite and is mixed into the handshake key, so a spy can't swap in a key of its own. The owner chooses the managers and can edit the ACL.
- **Managers** edit the ACL, the homes and the map-wide destinations, rename the map, and nothing else. They can't change who the managers are. We considered a third tier of admins who manage the managers, and dropped it: only the owner needs that power, and every extra tier that can remove its own peers brings back the problem of a rogue member removing the others first.
- **Ownership is handed over through a signed chain.** The current owner signs "ownership passes to key K", and K must belong to a current manager. Peers follow the chain to its latest link, and the previous owner's signatures stop counting. If someone holds two different handovers signed from the same link (a fork), that peer **freezes owner actions**: nobody can change the managers or hand ownership over until the group moves to a new map. The ACL stays editable, by the managers and by the key the chain forked at. The owner's app refuses to leave the map until ownership has been handed over, unless the owner confirms that nobody will be able to change the managers again.
- **A handover carries the managers list and the ACL in force when it is signed.** The new owner starts with those until it signs its own. The carried ACL counts, though its signer may be the old owner, who is no longer owner or manager: the old owner's signature on the link endorses it. Without that, every ACL the old owner signed would stop counting at the handover, and peers would fall back to an older ACL, or to none, letting removed characters back in. A carried ACL counts until a newer valid ACL supersedes it, and only the latest link's: a manager's ACL that an earlier link carried stays void once that manager is removed, as everything else they signed.
- **While forked, the managers list in force is the lowest-version one the two forking links carry.** Neither link can be trusted over the other, since a fork means the owner's key signed two contradictory handovers, so it may be stolen. The earlier list is the safe choice: a later one may be one a thief signed to put itself or an accomplice on the list. No list signed after the fork counts.

## How the ACL and the roles are carried

- **As signed, versioned snapshots, never in the shared document.** Edits to the document aren't signed (ADR 0004), so anyone could rewrite it there. There are three kinds of snapshot (the amendment below adds the homes): the ownership chain; the list of managers, signed by the owner; and the ACL, signed by the owner or a manager. Each carries the whole list and a version number. Each member keeps the latest of each in its local map record.
- **The latest valid snapshot wins.** A peer uses the highest-version ACL whose signer is the owner or a current manager *now*, or that the latest link of the ownership chain carries. Once a manager is removed, everything they signed stops counting, including any version number they inflated in advance. When two managers sign the same version, a deterministic tie-break picks one. The losing manager's app sees that its edit lost and applies it again on top. Edits are made one change at a time (on or off, add or remove a character), so the app remembers its latest changes, not only the ACL it signed, and makes them again on top of the winner. It stops remembering them once an ACL at a higher version is in force, since whoever signed that saw them, and it doesn't keep them across a restart.
- **The invite carries only the founding owner's public key.** In the handshake, after both HMAC proofs and before the gate tokens, each side sends its ownership chain, list of managers and ACL. Each side keeps the latest valid snapshot of each, then checks the other side's characters against the access policy and the ACL. During a session, a new snapshot is sent to every peer as soon as it is signed. So a removal reaches every peer the next time it is connected to anyone who has it, and a peer can't keep a removal from the peers it talks to.
- **A member with no character switched on still fetches snapshots.** This is an exception to ADR 0014's rule that such a member neither dials nor accepts. Once all of a member's characters are taken off the ACL, the member switches them off, its peers forget it, and the stale ACL it holds keeps refusing to switch them back on. Nothing would bring it a later ACL that lets one back in. So a member of a map with an owner key that has no character switched on dials its known peers every 15 minutes, and at start, only to swap snapshots. It answers the listener's snapshots with its own in a `Fetch` message and both sides end the handshake there, before any gate token. It doesn't sync the map, and it still accepts nobody. The peer doesn't count the dial as a refusal: it doesn't redial the member, doesn't keep it as a known or dropped peer, and writes to its map record only when the snapshots bring something new. Once a fetched ACL admits one of the member's characters, switching it on works again. Maps without an owner key don't fetch.

## Accepted risks

- **A lost or abandoned owner key freezes the list of managers.** Managers can still edit the ACL, so the map keeps working. Changing the managers then means moving to a new map.
- **A manager can shut out any member** by taking that member's characters off the ACL, until the owner removes the manager and another manager puts the characters back. We accept this for the same reason we accept vandalism of the map: the members chose whom to trust.
- **A removed character's member keeps its copy of the map** and every member's address, as with any dropped peer (ADR 0014). The gate is what keeps it out.
- **Maps created before this ADR have no owner key**, so they can't have an ACL until the group moves to a new map.

## Considered options

- **Any member edits the ACL, and removals are permanent** (a grow-only set): rejected. It needs no keys, but a member who expects to be cut off can first take everyone else off the ACL, killing the map.
- **An ACL that is part of the map's identity**, as the access policy is: rejected. Every edit would mean moving to a new map, which defeats both goals.
- **An EVE-style ACL** of characters, corps and alliances, marked allowed or blocked, that replaces the fixed policy: rejected. A character allowed by name would stay in after leaving the corp, and a stolen key could let anyone in.
- **Signed add and remove operations merged as a CRDT:** rejected. Concurrent edits would merge without loss, but a removed manager could backdate operations onto old history, and nothing short of consensus prevents that.
- **Giving the new owner the owner's private key:** rejected. The old owner would keep a copy that can't be taken away.

## Consequences

- **ADR 0004 is amended.** Every member is still equal in what they can do to the map, and edits are still unsigned. But a gated map now has an owner and managers who sign its ACL. This is the "admin-signed control actions" ADR 0004 deferred. A later revocation can be signed with the same keys.
- **ADR 0014 is amended.** A gate character must also be on the ACL when the map has one. The access policy itself is still fixed. An owner key now exists, but only for the ACL. Changing the corps and alliances still means moving to a new map.
- **ADR 0006 is amended.** A gated map with an owner key needs a new invite version and `proto_version`.

## Amendment: the owner and the managers also control the homes

Every chain is laid out from a home, and a cascade removal takes whatever no home still reaches. So one member who changes the homes, by mistake or on purpose, changes the whole map for everyone, and what the next removal takes with it. In a map with an owner key, only the owner and the managers can now add or remove homes ([#465](https://github.com/arrglarks/polarized/issues/465)). Maps without an owner key work as before: any member edits the homes.

**Every peer enforces it, by not taking the homes from the document.** ADR 0004 rules out rejecting a change to the document, and that still holds: any member can still write the document's homes. Updated peers just don't use them. The homes are a snapshot like the ACL:

- **The home list** holds every home in order, at most 100, with a version number, signed by the owner or a manager. It may be empty, for a map that has no home yet, though the last home can't be removed. The highest version whose signer may edit the ACL *now* wins, with the ACL's tie-break, and an edit that loses it is made again on top of the winner. While ownership is forked, that is the managers in force and the key the chain forked at.
- **The homes in force** are that list or, only if no signed list counts, the document's homes. Everything that reads the homes uses them: the view, the layout, removals and their preview, re-points and undo.
- **The first list.** A new map starts with a signed empty list. In a map from before this, the app of the first member who may sign signs the document's homes as they are (the first 100, if there are more).
- **A handover carries the homes in a snapshot of its own**, signed by the old owner and naming that exact link by its hash. It isn't a field of the handover, since old clients would refuse such a link and disagree about who the owner is. The carried homes count only for the link that made the current owner (or the key the chain forked at) the owner, only from that link's signer, and only until the new owner has signed a home list as the owner, which its app does as soon as it sees the handover. After that, nothing more the old owner signs has any effect.
- **Each home list says how many handovers its signer had seen.** The new owner was a manager, and may have been the owner before, so it may have signed lists already. Without the count, such an old list would look like the new owner's own and end the carried homes at once.
- **Removing the manager who signed the homes in force** doesn't change them: the owner's app signs them again in the same step, one version above the lists that still count then.
- **An inflated version can't be taken over.** Versions go up by one per edit, so one above 2^62 was made up. Nobody signs on top of a manager's list at such a version, since the number would then outlive the manager. Edits are refused, saying so, until the owner removes that manager.
- **A signer also copies its list into the document's homes**, for old clients. It does so only when it signs, so it never fights an old client's later change.

Old clients skip the two new kinds of snapshot, and the byte forms of the others haven't changed. So the invite and `proto_version` stay as they are, and old and updated members keep syncing.

We accept these limits:

- **Old clients keep using the document's homes**, so any member can still change what they show.
- **Old clients don't pass the new snapshots on.** A change of homes reaches an updated peer once it connects to another updated peer that has it.
- **A handover passed on by an old client arrives without its homes.** The new owner's app then signs the homes it had until then. If those weren't the latest, the later change is lost.
- **Concurrent edits can still be lost** if the other signer is two or more versions ahead when the lists meet, as with the ACL: only a tie is made again.
- **An owner on an old client carries nothing.** If it hands ownership over, or removes the manager who signed the homes, and no signed list then counts, the document's homes are used until an updated member who may sign does.
- **If the owner's key is lost and there are no managers**, the homes can't be changed without moving to a new map, like the managers.
- **A full set of snapshots is about 50 KB larger** than an old client takes in one message. Only a map with close to 100 managers, each with a signed ACL of close to 1,000 characters, gets there.

## Amendment: the owner and the managers also control the map's name

In a map with an owner key, only the owner and the managers can now rename the map ([#511](https://github.com/arrglarks/polarized/issues/511)): whoever may sign an ACL now. While ownership is forked, that is the managers in force and the key the chain forked at. Maps without an owner key work as before: any member renames them.

**Only the member's own app enforces it.** It refuses the rename and writes nothing. The name stays in the shared document, unsigned, and a name that comes from a peer is taken whoever wrote it. The homes needed a signed snapshot because changing them changes the whole map and what the next removal takes with it. A wrong name is only cosmetic, and the owner or a manager can put it right with one edit. That doesn't justify another kind of snapshot, with its own first version, handovers and removed signers. The signed snapshots, the invite and `proto_version` stay as they are.

We accept this limit:

- **An old or modified client can still rename the map** for everyone. The owner or a manager can rename it back.

## Amendment: the owner and the managers also control the map-wide destinations

A map can have **map-wide destinations**: systems that every member sees on the Destinations list, besides the homes ([#614](https://github.com/arrglarks/polarized/issues/614)). In a map with an owner key, only the owner and the managers can add or remove them, by the same check as for the homes: whoever may sign an ACL now, while ownership is forked too. In maps without an owner key, any member edits them, as with the homes.

**Only the member's own app enforces it**, as for the name. It refuses the edit and writes nothing, and undoing a removal needs the right too. The destinations are in the shared document, unsigned, and an entry that comes from a peer is taken whoever wrote it. Unlike the homes, they change nothing on the map itself: a wrong one is an extra line on a list, and one edit puts it right. The signed snapshots, the invite and `proto_version` stay as they are, and older versions keep the entries and pass them on.

A home has no entry of its own. Signing a list that adds or removes a home deletes that system's entry in the same step as it copies the list into the document. Signing the same homes again, as a new owner does, deletes none.

We accept these limits:

- **A modified client can still change the map-wide destinations** for everyone. The owner or a manager can change them back.
- **An older version that adds or removes a home leaves the entry.** It doesn't show while the system is a home, but can again afterwards.
