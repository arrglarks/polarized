# Gated maps admit characters through an ACL signed by the owner and managers

Corp/alliance gating (ADR 0014) lets in everyone in the corp or alliance. Groups want a smaller circle, and a way to cut one person off right away while that person is still in the corp, without moving everyone to a new map ([#393](https://github.com/arrglarks/polarized/issues/393)). So a gated map can have an **ACL**: the characters it admits. A character passes the gate only if it is on the ACL **and** its corp or alliance is in the access policy. The ACL can be edited without moving to a new map. Taking someone off it only works if they can't put themselves back on, and with every member equal (ADR 0004) they could. So the ACL is signed by an **owner** and the **managers** the owner chooses. Those are the first roles in the app. They control the ACL and nothing else.

## The ACL

- **It narrows the access policy and never widens it.** The corps and alliances stay fixed and part of the map's identity, as ADR 0014 sets out. A character on the ACL that leaves the allowed corps is still dropped as ADR 0014 describes. A stolen owner or manager key can shut members out, but can't let anyone in from outside the policy.
- **It is optional.** A gated map with no ACL works exactly as it does now. The owner or a manager can turn the ACL on and off. Turning it off widens access back to the access policy.
- **It holds characters only**, at most 1,000. A manager adds a character by name: the app resolves the name through ESI's public `POST /universe/ids`, and warns, without refusing, when the character isn't in the access policy.
- **A character taken off it is refused at once.** No ESI lookup is needed. Peers refuse it with `Refuse(Gate(NotAdmitted))`. Its own member's app switches it off and says "Removed from this map's ACL". It is not redialed and is forgotten right away, unlike ADR 0014's hourly redial and 7-day forgetting, which exist because the corp check can change by itself. A peer none of whose characters pass is dropped, as now. Switching on a character that isn't on the ACL is refused, with the same reason.
- **A signer can't lock itself out.** The app refuses to sign an ACL that would take every one of the signing member's characters off it, or turn it on without any of them. The signing member's characters are this installation's characters on the map's roster: the ones its peers know it by.

## Owner and managers

- **A role belongs to a member's signing key for this map.** It is a new keypair, made once per member per map, so maps can't be linked (ADR 0003). A character can't hold a key, because CCP signs nothing we could build on. The UI shows a role through that member's characters on the roster. To tie a key to the roster, each member signs a **binding** of its key, the map and its onion address for the map, and sends it with its snapshots. A peer checks the binding a member shows for itself in the handshake against the address it connected with; bindings passed on from others are only signature-checked. The roster's entries name their member by that address, so the UI names a key by the roster's characters at the address its binding gives. A key with no binding, or no character on the roster yet, is shown as such.
- **The owner** starts as the member who created the map. Its public key is part of the map's identity: it travels in the invite and is mixed into the handshake key, so a spy can't swap in a key of its own. The owner chooses the managers and can edit the ACL.
- **Managers** edit the ACL and nothing else. They can't change who the managers are. We considered a third tier of admins who manage the managers, and dropped it: only the owner needs that power, and every extra tier that can remove its own peers brings back the problem of a rogue member removing the others first.
- **Ownership is handed over through a signed chain.** The current owner signs "ownership passes to key K", and K must belong to a current manager. Peers follow the chain to its latest link, and the previous owner's signatures stop counting. If someone holds two different handovers signed from the same link (a fork), that peer **freezes owner actions**: managers can still edit the ACL, but nobody can change the managers until the group moves to a new map. The owner's app refuses to leave the map until ownership has been handed over, unless the owner confirms that nobody will be able to change the managers again.

## How the ACL and the roles are carried

- **As signed, versioned snapshots, never in the shared document.** Edits to the document aren't signed (ADR 0004), so anyone could rewrite it there. There are three kinds of snapshot: the ownership chain; the list of managers, signed by the owner; and the ACL, signed by the owner or a manager. Each carries the whole list and a version number. Each member keeps the latest of each in its local map record.
- **The latest valid snapshot wins.** A peer uses the highest-version ACL whose signer is the owner or a current manager *now*. Once a manager is removed, everything they signed stops counting, including any version number they inflated in advance. When two managers sign the same version, a deterministic tie-break picks one. The losing manager's app sees that its edit lost and applies it again on top. Edits are made one change at a time (on or off, add or remove a character), so the app remembers its latest changes, not only the ACL it signed, and makes them again on top of the winner. It stops remembering them once an ACL at a higher version is in force, since whoever signed that saw them, and it doesn't keep them across a restart.
- **The invite carries only the founding owner's public key.** In the handshake, after both HMAC proofs and before the gate tokens, each side sends its ownership chain, list of managers and ACL. Each side keeps the latest valid snapshot of each, then checks the other side's characters against the access policy and the ACL. During a session, a new snapshot is sent to every peer as soon as it is signed. So a removal reaches every peer the next time it is connected to anyone who has it, and a peer can't keep a removal from the peers it talks to.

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
