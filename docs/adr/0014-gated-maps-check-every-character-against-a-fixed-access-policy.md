# Gated maps check every switched-on character against a fixed access policy

A map can be **gated** when it is created: only members whose characters are in an allowed corporation or alliance can sync it. This closes two gaps that the map secret alone leaves open: a **leaked invite** lets an outsider in, and a member who **leaves or is kicked from the corp** keeps access until the group moves to a new map. The second gap is the main reason for gating. A gated map still has its map secret and the HMAC handshake (ADR 0006). The corp/alliance check is an extra step after both proofs. Ungated maps work exactly as before. See [Wayfinder: gate a map on corporation and alliance membership](https://github.com/arrglarks/polarized/issues/146).

## What a gated map is

- **The access policy** is an allow-list of 1–16 corporation and alliance IDs, in any mix. A character passes if its corp is listed, or its corp's alliance is.
- **The policy is fixed for the map's life and is part of the map's identity.** It travels in the invite and is mixed into the handshake key, so members holding different policies fail the secret proof and never sync. It is kept only in each member's local map record, next to the secret, and never in the shared document, where any member could edit it (ADR 0004). Changing the policy, or gating an existing map, means moving to a new map. So **no admin key is needed**, and ADR 0004 is unchanged.
- **Every character switched on for a gated map is a gate character**, and each one must pass the policy. A member needs at least one: with none switched on, it neither dials nor accepts the map's peers, and keeps its copy. A character outside the policy can't be switched on, even when another of the member's characters passes.
- **Gated maps give up anonymity between members.** Each gate character is shown to every peer, so the app warns on create and join: "Every character you switch on for a gated map is shown to all its members and checked against these corps and alliances." Ungated maps keep ADR 0003's anonymity. **Shared character** and its prompt are unchanged.

## How a gate character is proven

CCP signs nothing that states a character's corp or alliance. A peer proves the character with a signed **EVE SSO access token**, and the verifier looks the corp and alliance up in ESI itself.

- **The token comes from a gate login.** This is a second SSO login for the character, with **no scopes**, kept apart from the tracking login. EVE SSO issues it to the registered client as it stands, with no `scp` claim, and ESI refuses it everywhere (401). Showing peers the tracking token instead would let any of them read the character's location, ship and online status for 20 minutes.
- **Checks on receipt:** the signature against CCP's JWKS; `iss` is `login.eveonline.com`; `aud` holds our registered client ID and `"EVE Online"`; `exp` is in the future, with 60 s of skew allowed; `scp` is absent (`""` and `[]` count as absent, and anything else is refused); then the character ID from `sub` is looked up against the policy. If a later token for the same character carries a different `owner` hash, the character changed hands, and it is refused.
- **In the handshake**, after both HMAC proofs and before `Doc`/`Accept`, the listener sends its gate tokens and then the dialer sends its own. Either side may answer `Refuse(Gate(BadToken | NotAllowed | Unverifiable))`. Both sides have already proven the secret, so a reason gives nothing away. A side none of whose characters can get a token right now (a revoked gate login, EVE SSO out of reach) never sends an empty set: it closes the connection before its tokens, and tells its own user so; the peer sees an ordinary failed handshake, and the dial is retried as usual.
- **In the session**, each side sends a fresh token before the old one expires (about every 20 minutes), and sends a new character's token when it is switched on. A character whose token lapses with no replacement is dropped.

## How membership is re-checked

- **Each side looks up the other on its own timer.** It makes one batched `POST /characters/affiliation` per peer every 60 minutes, or later if ESI says its answer is still fresh. A new token doesn't force a lookup. Results are cached on disk per map as `character → (corp, alliance, checked_at)`, and a handshake whose characters were all checked within the last 60 minutes uses the cache. Someone who leaves the corp is noticed within about 2 hours: up to 1 hour for ESI's cache plus up to 1 hour until the next lookup.
- **Checks are per character.** A character that fails is dropped on its own. The peer is refused or dropped only when **none** of its characters pass. A dropped member keeps its local copy but gets no new updates.
- **When ESI is unreachable**, a character whose last good check is under **24 hours** old keeps passing. A character that was never verified is refused with `Unverifiable` (fail closed).
- **Lookups and the JWKS fetch go over the clear net** through `crates/esi`, never over Tor. Each lookup covers one map, and lookups are never merged across maps.

## Known peers after the gate

In a gated map, a peer becomes a known peer only once it **passes the gate**, so an outsider with a leaked invite is never redialed or passed on. A dropped peer stays known, but is redialed at most hourly and is left out of invites and shared peer lists. It is forgotten after **7 days** of continuous `NotAllowed`. Being unreachable or `Unverifiable` doesn't advance that clock, and a pass resets it. Forgetting never locks a peer out: if it dials in, it gets a fresh lookup. The dropped side keeps all its peers and redials hourly, so it gets back in once its character rejoins an allowed corp.

## Accepted risks

- **Token replay for up to 20 minutes.** An SSO token can't be bound to a nonce, a session or a map. A secret-holder who has seen another member's token can show it as that character to a third peer until it expires. Only secret-holders ever see tokens, and a member every peer has dropped receives no fresh ones.
- **CCP sees the roster.** Each affiliation lookup tells CCP, or anyone who can read its logs, "this IP's map contains these characters". CCP already knows corp rosters and already sees this IP polling its own characters. ESI's reachability over Tor is unconfirmed, and failing closed would turn a Tor block into a lockout.
- **Up to 24 hours of access during an ESI outage.** Someone who leaves the corp while ESI is down keeps passing until their last good check is 24 hours old.
- **A failing character's jumps aren't filtered on receipt.** Presence is ignored per character, but a jump reaches peers as ordinary document edits that record no character. So a failing character's jumps keep arriving until its own member's re-check switches it off (within about an hour), or until the peer is dropped because none of its characters pass. Tagging edits with a character would protect nothing: with no signed operations (ADR 0004) a tampered client can name any passing character, and a member with one passing character can make the same edits by hand. See [`.out-of-scope/per-character-jump-filtering.md`](../../.out-of-scope/per-character-jump-filtering.md).
- **Leaving dropped peers out of invites and peer lists is not a security measure.** A dropped peer still holds the secret and every member's address. Leaving it out only spares invitees dials that would be refused. The gate is what keeps it out.

## Considered options

- **Gating without the secret** (corp membership alone admits a member): rejected. Two checks are better than one, and the secret keeps non-members from ever seeing a character.
- **An editable policy signed by an admin key:** rejected. It would bring back the admin key that ADR 0004 leaves out. Fixing the policy into the map's identity gets the same result by moving to a new map.
- **Proving corp membership without naming a character** (a trusted server, zero-knowledge proofs): rejected. There is no server, and CCP signs nothing that zero-knowledge proofs could build on.
- **One designated gate character per member**, with other characters left unchecked: rejected. A member could then put an out-of-corp scout on the map, and peers would have to trust the member's own app to enforce the rule.
- **Showing the tracking token:** rejected, because of its location scopes (see above).
- **Lookups over Tor:** rejected for now, for the reasons under Accepted risks.

## Consequences

- ADR 0006 is amended: invite v2 and `proto_version` 2 mean a gated map, and revocation takes a later version.
- Revocation (moving members to a new map with the document carried over) is its own effort. Gating relies only on the rule that changing the policy means moving to a new map.

## Amendment: the ACL narrows the access policy (ADR 0018)

A gated map can also have an **ACL** of the characters it admits. When it has one, a gate character must be on the ACL as well as in the access policy. The ACL can be changed without moving to a new map, because the owner and managers sign it with keys this ADR rejected for the policy itself. The access policy stays fixed and part of the map's identity. A character taken off the ACL is refused with `NotAdmitted`, at once and with no ESI lookup, and it is forgotten right away, without the hourly redial and the 7 days. See ADR 0018 ([#393](https://github.com/arrglarks/polarized/issues/393)).

A member of a map with an owner key that has no character switched on is an exception to "neither dials nor accepts": it still dials its known peers now and then, only to fetch the latest signed snapshots, so it learns when the ACL lets one of its characters back in. It shows no gate token and doesn't sync. See ADR 0018 ([#410](https://github.com/arrglarks/polarized/issues/410)).

## Amendment: a member that disconnects still hears whether it was refused

A member that switches its last character off disconnects, but often it does so because of the very ACL its peers are about to drop it for (ADR 0018). If it closed the session at once, it would miss the peer's `GateDrop` and show the peer as unreachable instead of as refusing it ([#562](https://github.com/arrglarks/polarized/issues/562)).

- **The disconnecting member** sends a `GateForget` for each character and an empty presence snapshot, then keeps reading until the peer hangs up, for at most 5 seconds, not counting time it spends handling a message itself. It doesn't shut down its side of the stream first: Tor has no half-open streams, so nothing more would arrive. From the moment it closes the session it takes in only signed snapshots, `GateForget` and `GateDrop`, and no edits, presence, kills or gate tokens.
- **The peer** hangs up once the last character is switched off. If the ACL it holds had already taken that character off, it sends its `GateDrop` first.

## Amendment: a gate token may carry only `publicData`

A character on a gated map needs two EVE logins, but EVE SSO can narrow a token when it is refreshed, so one login could give both tokens ([#628](https://github.com/arrglarks/polarized/issues/628)). This comes in two releases, because a member that doesn't accept a narrowed token refuses the peer that shows one. The first release accepts such tokens and sends none ([#630](https://github.com/arrglarks/polarized/issues/630)).

- **The rule:** `scp` is absent, `""` or `[]` as before, or is exactly `publicData`: the string `"publicData"` or the list `["publicData"]`. Anything else is still refused as `BadToken`, including `publicData` next to another scope, in a list or in a space-separated string.
- **The tracking login** asks for the three location scopes and `publicData`, so that its tokens can later be narrowed to that one. A login made before this doesn't have `publicData`. It keeps tracking its character, and nobody is asked to log in again.
- **Gate logins** still ask for no scopes, in the app and on the always-on member.

**Why it's safe.** `publicData` opens nothing at ESI: in its OpenAPI spec, 119 of 197 operations need a login, each names a specific scope, and none names `publicData`. So a peer shown such a token can do no more with it than with a scopeless one. The tracking token itself is still refused, because it carries the location scopes.

**What EVE SSO does**, tested on 2026-12-27 against the live SSO with our registered client and one real login with all four scopes. Each refresh used that login's refresh token:

| `scope` in the refresh | `scp` in the new token | Location, ship and online at ESI |
|---|---|---|
| `publicData` | `publicData` (a string) | 401 for all three |
| omitted, afterwards | all four (a list) | 200 for all three |
| the three location scopes | those three (a list) | 200 for all three |

- A narrowed token has what the other checks need: the expected `iss`, both audiences and the same `owner` as the login. It lasts 1200 s.
- Narrowing doesn't affect the login: the refresh token wasn't rotated, and still gave all four scopes afterwards.
- A **scopeless** token can't be had from a tracking login. In an earlier test, with a login that had only the three location scopes, a refresh with `scope` empty, a single space or omitted gave all three.
- **Not tested:** what EVE SSO answers when a login made without `publicData` asks to be narrowed to it.

## Amendment: the app's gate tokens come from the tracking login

This is the second release of the amendment above ([#631](https://github.com/arrglarks/polarized/issues/631)). In the desktop app a character needs only its tracking login: its gate tokens are that login's, narrowed to `publicData` when it is refreshed. A member that runs a version from before the first release refuses them with `BadToken`. It can't say why, so the message shown for that refusal says the peer may need to update Polarized.

- **A gate login is still used where there is one.** Characters that got one in an earlier version keep it, with no new login. If it is revoked, the tracking login takes over. The app no longer makes gate logins. The always-on member still makes them and has nothing else: it doesn't track characters, so it shouldn't hold location access.
- **A token is checked before it is sent.** A narrowed one must have a `scp` of exactly `publicData`. EVE SSO answers a wrongly put request with every scope of the login, so a successful refresh proves nothing. A token that fails the check is dropped and never sent.
- **A login made before `publicData` was asked for is never narrowed.** What EVE SSO answers to that is still not tested, and the app doesn't depend on it: the `scp` of the login's own tracking token says whether it has `publicData`, and that is read first. Without it, the character has to log in once more, in the normal way, to be shown on a gated map. It is tracked as before until then.
- **Both uses share one refresh token.** Their access tokens are kept apart, but a new refresh token replaces the old one for both. So a character's refreshes run one at a time, and each runs to its end even if nobody waits for its token any more. Otherwise one use could spend or lose the refresh token of the other.

## Amendment: members list each other as online (ADR 0022)

Members now pass on who is online, with their characters ([#680](https://github.com/arrglarks/polarized/issues/680)). For a gated map:

- **An address that was only heard of isn't a known peer.** It is saved apart and may be dialed, and becomes a known peer once it passes the gate. Until then it isn't shown or put in invites.
- **A dropped peer isn't listed**, and what others list of it is ignored until it passes. The rules for redialing it stay as they are: it is dialed hourly also by a member that has enough sessions, and being listed as online doesn't bring that forward.
- **Presence that was passed on hasn't been checked by this member.** The one connected to the character's member passes it on only if the character passed there, and the receiver leaves out characters not on the ACL. It is shown, and never counts towards the gate.
- A member that disconnects tells its peers that it is gone, instead of sending an empty presence snapshot.
- Known peers that can't be reached are dialed ever less often, up to every 15 minutes.

## Amendment: addresses on the roster are dialed too (ADR 0022)

A member with too few sessions now also dials the addresses on the map's roster ([#719](https://github.com/arrglarks/polarized/issues/719)). For a gated map:

- **An address on the roster isn't a known peer** until it passes the gate, just like one that was only heard of.
- **The rules for dropped known peers stay as they are.** Being on the roster never makes one be dialed sooner.
- **A forgotten peer can still be on the roster**, after 7 days of `NotAllowed` or a `NotAdmitted`. So it may be dialed again: at the earliest an hour after the last refusal (or once the ACL changes), about once per run while this member has a session, and hourly while it has none. We accept that: the gate still refuses it.

## Amendment: a second invite can make a forgotten peer known again (ADR 0022)

The addresses of a second invite to a map become known peers, as those of the first do ([#706](https://github.com/arrglarks/polarized/issues/706)). So a peer that was forgotten can be one again, and be in this member's own invites, until it is next refused. It isn't dialed sooner for that: at the earliest an hour after the last refusal, or once the ACL changes. Nothing is saved of that wait, so it ends with the run, as it does for one on the roster. A dropped peer that is still known keeps its record and its wait, also after a restart.
