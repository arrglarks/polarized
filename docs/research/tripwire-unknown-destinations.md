# How Tripwire represents and resolves unknown wormhole destinations

Research for [#69](https://github.com/arrglarks/polarized/issues/69) (parent map [#68](https://github.com/arrglarks/polarized/issues/68)).

**Source.** Tripwire's canonical repository is `https://bitbucket.org/daimian/tripwire` (named as the repo in its own `package.json`). Everything below was read from commit [`a9c4917`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/) (branch `production`, 2026-11-08). Links pin that commit. `T/` below is short for `https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/`. The repo has no user docs or wiki on this topic, so this is all from code. Statements marked **(inference)** are my reading, not something the code says outright.

## Short answer

Tripwire has no "unknown system" entity. A wormhole is **one `wormholes` row joining two `signatures` rows**, one per side. The far side of an unexplored hole is an ordinary signature row whose `systemID` is **`NULL`** (nothing known) or a **small integer 0–19** that indexes a fixed list of generic classes ("Class-5", "High-Sec", "Unknown", ...). The map makes up a throwaway node for it each time it draws. The stand-in becomes a real system when someone writes a real EVE system ID into that far-side `systemID`. That happens in one of two ways: the automapper does it after a character jumps, or a user types a system name into "Leads To". No merge step exists. Nothing checks whether that system is already connected, apart from one automapper-only check.

## 1. What is stored and what is only displayed

**Stored.** These are the tables from [`T/.docker/mysql/tripwire.sql#lines-331:353`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/.docker/mysql/tripwire.sql#lines-331:353) and [`#lines-521:536`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/.docker/mysql/tripwire.sql#lines-521:536):

- `signatures(id, signatureID char(6) NULL, systemID int NULL, type enum('unknown','combat','data','relic','ore','gas','wormhole'), name, lifeTime, lifeLeft, lifeLength, ..., maskID)`
- `wormholes(id, initialID → signatures.id, secondaryID → signatures.id, type char(4) NULL, parent enum-ish 'initial'|'secondary' NULL, life enum('stable','critical'), mass enum('stable','destab','critical'), maskID)`. Both foreign keys are `ON DELETE CASCADE`.

So the far side is **a full signature row**. It has its own primary key, a nullable `signatureID` (the far-side scan ID, usually unknown), and a nullable `systemID`. The `wormholes` row holds the hole type (e.g. `"C247"`, or `"????"` for "the other side is a K162"). `parent` says which side the typed (non-K162) end is on.

The far-side `systemID` can hold three kinds of value:

| Value | Meaning | Source |
|---|---|---|
| `NULL` | nothing known | paste of a new wormhole sig sets it explicitly: [`T/app/js/tripwire/paste.js#lines-195:201`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/paste.js#lines-195:201) |
| `0`–`19` | index into `appData.genericSystemTypes` = `["Null-Sec","Low-Sec","High-Sec","Class-1"…"Class-6","Class-13","Triglavian","Unknown","Unknown (small)","Dangerous","Class-14"…"Class-18","Drifter"]` | [`T/app/js/tripwire/genericSystemTypes.js#lines-1:7`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/genericSystemTypes.js#lines-1:7); resolver in [`T/app/js/wormholeAnalysis.js#lines-6:21`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/wormholeAnalysis.js#lines-6:21) |
| `3xxxxxxx` | a real EVE system | same resolver |

The PHP model stores any numeric value as an int and anything else as `NULL` ([`T/signatures.php#L24`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-24), [`#L56-57`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-56:57)). The column is overloaded: real IDs and class indexes share it, and readers tell them apart by range (`tripwire.systems[id]` vs `appData.genericSystemTypes[id]`). One example is [`T/app/js/tripwire/addSignature.js#lines-11:21`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/addSignature.js#lines-11:21). The client receives every `type="wormhole"` signature in the mask, whatever system it is in, so the far-side rows arrive too ([`T/public/refresh.php#L267`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/public/refresh.php#lines-267)).

**Display only.** When the chain map is built, any side whose `systemID` is not a real system becomes a node with a made-up ID `"<systemID>|<random 0–9999>"`, e.g. `"7|4821"` or `"null|113"` ([`T/app/js/chain-map.js#L338`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/chain-map.js#lines-338), [`#L347`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/chain-map.js#lines-347)). `systemAnalysis` turns that ID into a dummy system with only a class, security or faction guess from the generic label ([`T/app/js/systemAnalysis.js#lines-55:82`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/systemAnalysis.js#lines-55:82)). **(inference)** Because of the random suffix, every unknown far side is its own leaf. Two holes that both "lead to Class-5" never share a node. The traversal looks for signatures whose `systemID == ` the node's ID, so nothing chains beyond a stand-in. The node ID is regenerated on every render and never stored.

## 2. What creates the stand-in

A stand-in exists exactly when a signature has `type = 'wormhole'`. A scanned sig of type `unknown` has no wormhole row and no far side. Three paths create one:

- **Scanner paste** of a new sig whose group is Wormhole creates a wormhole with `type: null, parent: "initial"`. The near sig gets the scanned ID. The far sig has `signatureID: null, systemID: null`. See [`T/app/js/tripwire/paste.js#lines-179:203`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/paste.js#lines-179:203). Re-pasting an existing non-wormhole sig as Wormhole converts it and adds a far side the same way ([`#lines-129:160`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/paste.js#lines-129:160)).
- **Add or Edit dialog** with type "Wormhole". The far side's `systemID = wormholeAnalysis.targetSystemID(leadsTo, wormholeType)` ([`T/app/js/dialogs/signature-dialog.js#lines-286:323`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/dialogs/signature-dialog.js#lines-286:323)), where:
  - if Leads To names a real system, it stores that system's ID;
  - else, if a hole type is entered and known, it stores the generic index of that type's `leadsTo` (a typed hole works out its destination class by itself);
  - else, if Leads To is one of the generic labels, it stores that index;
  - else it stores `NULL`.

  The type goes on the `wormholes` row. Entering `K162` on one side stores `"????"` and makes the *other* side the parent.
- **Automapper, no candidate.** If a jump matches no existing hole (see 3), it creates a wormhole with `type: null` and **both** sides set to real systems with no sig IDs ([`T/app/js/tripwire/automapper.js#lines-181:202`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/automapper.js#lines-181:202)). No stand-in is involved here. It is a known connection with unknown sigs.

So the hole type is optional. When it is known, it narrows the stand-in (to a class index). When it is not, the stand-in is `NULL`.

## 3. How a character jump resolves it

The automapper runs client-side on an ESI-observed location change `from → to` ([`T/app/js/tripwire/automapper.js#lines-5:231`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/automapper.js#lines-5:231)). It first rules out jumps it should not record: automapper off, a dialog still pending, unknown systems, `from == to`, Abyssal or special regions, Jita or Amarr, docked, in a pod, a stargate jump, a connection already present between `from` and `to`, or **both systems already in the chain** (the code assumes ESI missed a jump rather than recording a loop).

Then `wormholesForJump(from, to, …)` ([`#lines-233:259`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/automapper.js#lines-233:259)) picks candidates. A wormhole is a candidate when:

1. its **initial** signature is in `from` (only the initial side, not the secondary), **and**
2. its **secondary** signature's `systemID` is not a real system (the stand-in is still unresolved), **and** one of these holds:
   - the stored generic label equals `to`'s generic type (e.g. "Class-5", "Low-Sec"); or
   - the label's class set contains `to`'s class ("Unknown" → C2/C3, "Unknown (small)" → C1/C2/C3/C13, "Dangerous" → C4/C5, "Drifter" → C14–18); or
   - the hole type's known `leadsTo` equals `to`'s type; or
   - the far side is `NULL` **and** the hole has no known type.

How it picks:

- **Exactly one candidate.** It sends an update that sets the secondary signature's `systemID = to` and keeps the same wormhole and signature row IDs ([`#lines-159:180`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/automapper.js#lines-159:180)). The stand-in now names a real system in place.
- **More than one.** It **asks the user**. A "Which Signature?" dialog lists each candidate's sig ID, type, leads-to, life and mass with radio buttons. Ok sends the same update for the chosen one. Cancel does nothing. While the dialog is open, further jumps are ignored (`automapState.pendingDecision`) ([`#lines-85:158`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/automapper.js#lines-85:158)). There is no ranking or tie-break.
- **None.** It creates a fresh wormhole between `from` and `to` (see 2). **(inference)** So with one untyped hole whose initial side is `from`, any jump out of `from` claims it. A hole typed or labelled for a different class is skipped, and the jump makes a second, sig-less connection instead.

The tests in [`T/app/js-test/automapper.test.js`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js-test/automapper.test.js) pin this matching, e.g. "Sigs have type exit" picks only the hole whose far side is index 4 (Class-2) for a jump into a C2.

On the server, an automap *add* takes a MySQL named lock on `(mask, min(a,b), max(a,b))` and skips the insert if a wormhole already joins the two systems. This handles two browser tabs racing ([`T/signatures.php#lines-460:504`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-460:504), [`#lines-516:527`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-516:527)). Automap also writes a `jumps` row for mass tracking ([`#lines-432:463`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-432:463)).

## 4. How a user names the destination by hand

In the signature dialog, the user types a system name (autocomplete over real systems plus the generic labels) into **Leads To** and saves. The client checks only three things:

- the name is a real system or a generic label;
- it is not the system the sig is in (no self-loop);
- the sig ID is not already used *in the same system*.

See [`T/app/js/dialogs/signature-dialog.js#lines-234:282`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/dialogs/signature-dialog.js#lines-234:282). The update overwrites the far signature's `systemID` in place ([`T/signatures.php#lines-572:660`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-572:660)).

**If a connection to that system already exists: nothing special happens.** No merge and no warning; two wormhole rows simply join the same pair of systems. The server says so on purpose, in the comment above `automapLock`: *"Manual adds are left alone: two scanned holes between the same systems is rare but real, and the scanner knows better than the server."* ([`T/signatures.php#lines-460:467`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-460:467)). On the map, a system that shows up a second time gets the CSS class `loop` ([`T/app/js/chain-map.js#L459`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/chain-map.js#lines-459), [`#L494`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/chain-map.js#lines-494)).

**(inference)** A related gap: the far-side signature's `signatureID` stays `NULL` until someone fills it in. Paste matches existing sigs by `signatureID` and system ([`T/app/js/tripwire/paste.js#L126`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/paste.js#lines-126)). So pasting the destination's scan adds the return sig as a *new* wormhole, with a far side of its own, instead of filling in the resolved one. Tripwire offers a manual fix for this. It works out the hole you arrived through from the chain node; if that hole's return sig has no ID, every other sig row gets a ">> Set XXX-nnn" link. Clicking one copies that sig's ID onto the return sig and deletes the duplicate. See [`T/app/js/tripwire/parse.js#lines-116:125`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/parse.js#lines-116:125) and [`T/app/js/tripwire/addSignature.js#lines-39:52`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/addSignature.js#lines-39:52), [`#lines-110:123`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/addSignature.js#lines-110:123).

## 5. Deletion, collapse and expiry

- **Deleting either signature deletes the whole wormhole.** The server removes the `wormholes` row and both signature rows ([`T/signatures.php#lines-693:740`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-693:740)). The stand-in disappears with it. Turning a wormhole sig back into a non-wormhole sig also deletes the far signature and the wormhole row ([`#lines-664:680`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-664:680)). A "full paste" removes wormhole sigs in the viewed system that are missing from the paste, the same way ([`T/app/js/tripwire/paste.js#lines-265:298`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/app/js/tripwire/paste.js#lines-265:298)).
- **Collapse has no state of its own.** `mass` only goes up to `critical` and `life` only to `critical` (EOL; the client also sends `<1h`). A collapsed hole is handled by deleting it, as above. **(inference)** A collapse is not modelled separately from a deletion.
- **Expiry is server-side, through MySQL events** ([`T/.docker/mysql/tripwire.sql#lines-616:660`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/.docker/mysql/tripwire.sql#lines-616:660)):
  - `wormholeClean` / `wormholeCritical` run every minute and mark a wormhole `critical` once `lifeLeft < now + 4h`.
  - They delete wormhole signatures once `lifeLeft < now − 10% of lifeLength`.
  - They then delete any `wormholes` row that has lost either signature; the FK `ON DELETE CASCADE` covers this as well.
  - The two sides' life fields are forced equal on update ([`T/signatures.php#lines-595:598`](https://bitbucket.org/daimian/tripwire/src/a9c49177eb4f695497d26103bc632a496ee08b2d/signatures.php#lines-595:598)), so both expire together.
  - Non-wormhole sigs expire at `lifeLeft` exactly (`signatureClean`).
  - A `lifeLength` of 0 means "never expires".

## What this means for polarized

**(inference)**

- Tripwire puts the unknown far side on the *signature* (one nullable or overloaded system field per side), not as a node of its own. The connection always has two sides; one side's location is optional. That fits a `ConnectionId` that cannot be two real `SystemId`s until the far side is resolved.
- Resolving rewrites that field in place, so the identities of the hole and both sigs survive. Tripwire never merges two nodes, because unknown nodes are never shared.
- The only uncertainty Tripwire stores is a coarse class (20 labels). The candidate match on a jump is "same initial system, far side not real, class compatible". Ambiguity goes to a human; there is no automatic tie-break.
- Duplicate connections between the same two systems are allowed on purpose for manual entry and deduped only for automap.
