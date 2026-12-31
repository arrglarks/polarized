# Invite as a base32 string, and a mutual HMAC handshake bound to the dialed address

An **invite** is `polarized:` followed by lowercase base32 (no padding) of a binary payload: a version byte, the map ID (16 random bytes), the map secret (32 random bytes), the map name (at most 64 UTF-8 bytes), an ordered list of up to 8 onion addresses (most reliably online first), and a 4-byte truncated SHA-256 checksum that catches truncated pastes. It carries no epoch, because a joiner starts empty and adopts its first peer's epoch (ADR 0002). It has no expiry, since nothing could enforce one, and doesn't say who sent it. Base32 is about 20% longer than base64url (around 295 characters with three addresses), but it survives EVE mail, EVE chat and Discord without case changes, `-`/`_` mangling or false auto-linking. A reader **rejects** any version it doesn't know.

The **membership handshake** is a mutual challenge-response, and the listener proves first:

1. D→L `Hello { proto_version, map_id, nonce_D, dialer_onion, dialed_onion }`
2. L→D `Challenge { nonce_L, proof_L }`
3. D→L `Proof { proof_D }`
4. D→L `Doc { epoch: Option<Epoch> }` (`None` means a joiner with an empty document)
5. L→D `Accept { epoch }` or `Refuse(EpochMismatch | NoDocument)`

`K = HKDF-SHA256(ikm = secret, salt = map_id, info = "polarized/handshake/v1")`. Each proof is `HMAC-SHA256(K, role label ‖ transcript)`, and the transcript covers the version, both nonces (32 random bytes each) and both onion addresses. Fresh nonces on both sides prevent replay. The epoch is exchanged only after both proofs, so non-members never learn it. After `Accept`, the same stream carries the sync session.

## Why the transcript binds `dialed_onion`

Without it, a non-member M whose address got into someone's peer list could accept A's connection, open its own to member B, and relay the proofs between them. M would then sit in the middle and read the sync in plaintext, because Tor only encrypts each leg separately. B refuses any `Hello` whose `dialed_onion` isn't its own address, and A's proof covers that field, so a relay can't succeed.

## Why the dialer's onion address is claimed, not proven

Onion services authenticate only the listener, so the dialer is anonymous to Tor. The dialer states its own address, and its proof covers that statement, so the address can't be altered in transit. A member could still lie about it, but any member can already vandalise the map (ADR 0004), and a lie only makes sync less efficient. Sync state stays keyed by onion address (ADR 0005).

## Considered options

- **Proving the dialer's address** with a signature from its onion identity key: more machinery, and Arti may not expose the key. Rejected for now.
- **Calling back** to the claimed address: doubles the Tor setup per session. Rejected.
- **Only the dialer proves membership:** a listener holding an old, revoked secret would then go undetected. Rejected in favour of mutual proof.
- **An extra encryption layer on top of Tor:** Tor already encrypts end to end to the onion service. Rejected.
- **base64url encoding:** shorter but more fragile in EVE chat and mail. Rejected.

## Consequences

- **Failures:** a bad proof or a map ID mismatch closes the stream without a reason, so there is no oracle. An unknown `proto_version` gets `Unsupported { supported range }` before auth. The handshake must finish within 30 s. Frames before auth are capped at 512 B. Each onion service limits concurrent unauthenticated handshakes and backs off after repeated failures. Nothing is written to disk before `Accept`.
- **Epoch checks:** a joiner adopts the listener's epoch. Two empty members refuse each other (`NoDocument`). A peer with a lower `seq` is the stale one. Equal `seq` with a different `id` is refused until M4's winner rule.
- There is one sync session per peer per map. If two members dial each other at once, the connection dialed by the lexicographically smaller onion address is kept.
- **Revocation (M3+)** adds the admin public key as invite v2. The handshake's `proto_version` and HKDF label are versioned the same way. Moving to a new map is just a new invite, so v1 reserves nothing.
- An invite **is** the secret: anyone who sees it is a member until a revocation. Any member can make one. It lists their own address first, then members' addresses they have seen recently.

## Amendment: which epoch an empty listener takes, and what a claimed address keys (#55 review)

**An empty listener adopts the dialer's epoch.** The epoch check above is written from the joiner's side, but a joiner also listens, and a member that already holds the map may dial it first. So when the listener has no document and the dialer has one, the listener takes the dialer's epoch and accepts, just as a joining dialer takes the listener's. Either way, an empty member gets the document from whichever member reaches it first. The risk is the same in both directions: an empty member adopts whatever epoch its first peer is on, even a stale one, and is then refused by members on the newer epoch as the stale one. That can only happen once a map has been re-based (M4), and a member on a stale epoch is still a member, so nothing leaks.

**A dialer's claimed address is trusted as its identity.** On an incoming connection, the peer's onion address is the one the dialer claimed. Its proof covers the claim, so nobody in between can change it, but nothing checks that the dialer owns that address. The runtime keys known peers, each peer's saved sync state (`sync/<peer>.bin`) and the one-session-per-peer rule by that address. So a member can claim another member's address: it would then be saved as a known peer under that address, could replace that member's live session with its own, and would resume from (and overwrite) the sync state kept for it. That is within the trust model: every member already holds the secret and can edit or vandalise the whole map (ADR 0004), and the worst outcome is slower sync, never a non-member getting in. Proving the address (rejected above) would close it.

## Amendment: invite v2 and `proto_version` 2 are gated maps (ADR 0014)

Invite v2 is now taken by gated maps, not by revocation's admin key, and revocation will take a later version. Ungated maps keep invite v1, `proto_version` 1 and `polarized/handshake/v1` unchanged. Readers accept both versions.

- **Invite v2** keeps every v1 field and adds the access policy after the map name: `corp_count: u8`, `corp_ids: u32 BE × n`, `alliance_count: u8`, `alliance_ids: u32 BE × m`, with 1 ≤ n+m ≤ 16 and each list sorted ascending with no duplicates. A reader rejects anything non-canonical, so each policy has exactly one byte form. The invite carries IDs only, never names. A full policy adds about 106 characters, so the longest invite is about 400.
- **The key binds the policy:** `K = HKDF-SHA256(ikm = secret, salt = map_id, info = "polarized/handshake/v2/gated" ‖ policy bytes)`, with role labels `polarized/handshake/v2/gated/listener` and `…/dialer`. An invite stripped back to v1, or one with an edited policy, fails the secret proof and is closed without a reason. `Hello` carries nothing about the policy.
- **`proto_version` 2** adds a `Gate` step after `Proof`: L→D `Gate { tokens }`, then D→L `Gate { tokens }`, then `Doc`/`Accept`. Either side may answer `Refuse(Gate(BadToken | NotAllowed | Unverifiable))`. It also adds in-session frames that renew, add and remove gate tokens. A listener accepts only the version that matches its own map's gating and answers any other with `Unsupported`. That tells only someone who already has the map ID that the map is gated. The 512 B frame cap still applies until both proofs are done. Gate frames come after that and carry tokens of about 1–2 KB each.

## Amendment: a gated map's owner key (ADR 0018)

A gated map created with an owner key needs a new invite version and `proto_version`. The invite carries the founding owner's public key, and that key is mixed into the handshake key next to the access policy. After both HMAC proofs and before the gate tokens, each side sends its ownership chain, list of managers and ACL. See ADR 0018 ([#393](https://github.com/arrglarks/polarized/issues/393)).

## Amendment: `proto_version` counts generations of each kind of map (#401)

Presence shown ([#401](https://github.com/arrglarks/polarized/issues/401)) changed what peers send, so every member of a map had to move to a new version together. Each kind of map already had its own `proto_version` (1 ungated, 2 gated, 3 gated with an owner key), and a peer of another kind is refused the same way as a peer on another version. To keep the two cases apart, a change to what peers send moves all three versions on by 3. So `(version - 1) % 3` is the kind of map and `(version - 1) / 3` is the generation. Presence shown is generation 1: versions 4, 5 and 6. Kill messages (ADR 0019, [#501](https://github.com/arrglarks/polarized/issues/501)) are generation 2: versions 7, 8 and 9.

A dialer reads the listener's `Unsupported { min, max }` against its own version and tells the user whether the peer runs an **older** app, a **newer** one (update to sync with it), or another kind of map (no update helps). We considered negotiating a version both sides speak instead. That would let members update one at a time, but every later change would then have to keep speaking the old messages too. For now we decided to require all members to update together. The labels in the HKDF key keep their names (`…/v1`, `…/v2/gated`, `…/v3/acl`): the transcript already covers the version.

## Amendment: the online list is generation 3, and a surplus session is closed (ADR 0022)

The online list ([#680](https://github.com/arrglarks/polarized/issues/680)) replaces the presence message and adds one that closes a surplus session, so it is generation 3: versions 10, 11 and 12.

There is still at most one sync session per peer per map, and of two dialed at once the one dialed by the smaller address is kept. But members no longer try to have one with every known peer: each aims for about 10, and closes one that is more than it keeps. A peer closed that way is online, not lost.

## Amendment: the anchor rule is generation 4

With the anchor rule ([#745](https://github.com/arrglarks/polarized/issues/745)), a removal marks only what it takes off the map, and a chain that nothing anchors is hidden, not removed. What peers send stays the same, but members still have to update together: an older app would show hidden chains as detached ones, and could still mark whole chains removed for everyone, by itself when an EVE-Scout import expires. So this is generation 4: versions 13, 14 and 15.

A generation therefore counts every change that all members of a map have to make together, not only changes to what they send.
