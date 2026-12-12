# What a peer can verify from an EVE SSO token

Research for "Research: what a peer can verify from an EVE SSO token" (issue 147), feeding
"Decide: how a member proves its gate character in the handshake" (issue 149).
Gathered 2026-12-12. Throwaway branch, not merged.

Sources (primary unless marked):

- [SSO] CCP, EVE SSO docs: https://developers.eveonline.com/docs/services/sso/
- [META] Live SSO metadata: https://login.eveonline.com/.well-known/oauth-authorization-server
- [JWKS] Live JWKS: https://login.eveonline.com/oauth/jwks
- [JWT] CCP's former ESI docs (archived, "will no longer be updated", superseded by [SSO]):
  https://github.com/esi/esi-docs/blob/master/docs/sso/validating_eve_jwt.md
- [NATIVE] same archive: `docs/sso/native_sso_flow.md`
- [REFRESH] same archive: `docs/sso/refreshing_access_tokens.md`
- [MIGRATE] same archive: `docs/sso/migrate_v1_v2.md`
- [BEST] same archive: `docs/best_practices.md`
- [ESI] Live ESI OpenAPI spec: https://esi.evetech.net/meta/openapi.json, plus live responses from
  `GET /characters/{id}` and `POST /characters/affiliation`
- [ARTICLE] CCP, "EVE Online SSO and what you need to know":
  https://www.eveonline.com/news/view/eve-online-sso-and-what-you-need-to-know

## 1. Access token claims and offline verification

The access token is a JWT. CCP's example payload [JWT]:

```json
{
  "scp": ["esi-skills.read_skills.v1", "esi-skills.read_skillqueue.v1"],
  "jti": "998e12c7-3241-43c5-8355-2c48822e0a1b",
  "kid": "JWT-Signature-Key",
  "sub": "CHARACTER:EVE:123123",
  "azp": "my3rdpartyclientid",
  "tenant": "tranquility",
  "tier": "live",
  "region": "world",
  "aud": ["my3rdpartyclientid", "EVE Online"],
  "name": "Some Bloke",
  "owner": "8PmzCeTKb4VFUDrHLc/AeZXDSWM=",
  "exp": 1648563218,
  "iat": 1648562018,
  "iss": "login.eveonline.com"
}
```

| Claim | Meaning | Source |
|---|---|---|
| `sub` | `CHARACTER:EVE:<character_id>` | [SSO] |
| `name` | character name | [SSO] |
| `scp` | granted scopes (array; see note below on single scope) | [SSO] |
| `aud` | array; must contain the app's client ID **and** `"EVE Online"` | [SSO], [JWT] |
| `azp` | the client ID the token was issued to (shown in example, not explained) | [JWT] |
| `iss` | `login.eveonline.com` or `https://login.eveonline.com/`; accept both, reject others | [SSO], [JWT] |
| `exp`, `iat` | Unix timestamps; example gap is 1200 s | [JWT] |
| `owner` | owner hash (see section 6) | [JWT], [MIGRATE] |
| `jti`, `kid`, `tenant`, `tier`, `region` | present in example, not documented | [JWT] |

Unconfirmed: whether `scp` is a bare string when one scope is granted (common community lore;
CCP docs only show the array form). Parse both.

**No corporation, alliance or nonce claim exists** in any CCP-documented payload.

**Offline verification.** Fully possible with no call to CCP other than fetching public keys:

- Metadata [META] gives `jwks_uri: https://login.eveonline.com/oauth/jwks`.
- JWKS [JWKS] (fetched 2026-12-12) has two signing keys: RSA `kid: "JWT-Signature-Key"`, `alg: RS256`,
  and EC P-256 `kid: "8878a23f-2489-4045-989e-4d2f3ec1ae1a"`, `alg: ES256`.
  [JWT] says tokens are RS256 today with ES256 planned. Verifiers should accept both and match key by
  `kid` and `alg` from the header, as CCP's example does [SSO].
- Key rotation: no published rotation schedule (unconfirmed). [SSO] says fetch `jwks_uri` from
  metadata at runtime; its example caches for 300 s. A verifier should cache the JWKS and refetch on
  an unknown `kid`. A peer that cannot reach CCP can still verify with a cached JWKS.
- Note: [META] advertises `id_token_signing_alg_values_supported: ["HS256"]` and no `openid` /
  `nonce` support; there is no documented OIDC ID token. The access token is the only signed artifact.

## 2. Lifetime and refresh tokens

- Access token: 20 minutes. "can only be used for as long as is left of its 20 minute lifetime";
  token responses show `expires_in: 1199`/`1200` [NATIVE], [REFRESH]; example `exp - iat = 1200` [JWT].
- Refresh token: long-lived, usable "indefinitely, as long as the user has not revoked the
  application's access" [SSO], [REFRESH]. It gets new access tokens, optionally with a **subset** of
  the original scopes [REFRESH]. Native apps refresh with `client_id` only, no secret [REFRESH].
  It "may not be the same" as the one sent; native apps should "expect the refresh token to be
  volatile" (rotation) [REFRESH], [NATIVE]. "Store the refresh token somewhere secure and never share
  it" [NATIVE].
- So a member's app can mint a fresh 20-minute access token whenever a peer asks, without user
  interaction, as long as it keeps its refresh token. The refresh token itself must never be shown.
- Revocation: [META] lists `revocation_endpoint`, but it requires client auth
  (`client_secret_*` only), so its use by a PKCE app is unconfirmed. Users can revoke an app's access
  on CCP's side [SSO]. Revocation does not invalidate an already-issued JWT offline; a peer verifying
  offline sees it as valid until `exp`.

## 3. Native app with no scopes; what showing a token exposes

- PKCE is supported for desktop apps that cannot keep a secret: `code_challenge_method=S256` only,
  verifier 32 random bytes base64url, token request sends `client_id` + `code_verifier`, no secret
  [SSO], [NATIVE], [META].
- **Scopeless token: unconfirmed in CCP docs.** CCP docs never say whether `scope` may be empty.
  Third-party integration docs (next-auth/Auth.js EVE provider, SeAT) tell developers to register an
  "Authentication Only" application, and a zkillboard library says no scopes means authentication
  only. Worth a quick live test with a registered client before relying on it. Also unconfirmed
  whether a scopeless login returns a refresh token; if not, the user would need to log in through
  the browser each time a fresh token is needed, which matters for re-checks.
- **A scopeless token unlocks nothing in ESI.** In the live ESI spec [ESI], all 119 authenticated
  operations name at least one required scope; none accepts an empty-scope token. Public endpoints
  (character, corporation, affiliation) need no token at all.
- **What showing any access token exposes** (it is a bearer token):
  - The holder can call ESI as that character with every scope in `scp`, until `exp` (at most
    20 min). With no scopes, nothing.
  - It names the character (`sub`, `name`) and its `owner` hash.
  - It can be **replayed to any verifier that accepts the same `aud`**, i.e. any other Polarized peer
    (same client ID), until `exp`. Verifiers for other apps reject it if they check `aud` (their own
    client ID differs).
  - CCP: a site using SSO "will only ever get your character" and "will not know what account that
    character is on" [ARTICLE].

## 4. Binding and replay

- Nothing the verifier chooses can be put into the token. Documented claims carry no nonce, no
  verifier audience, no channel binding [JWT], [SSO]. `state` is checked by the client app only
  [SSO] and does not appear in the token. [META] lists no `nonce`, OIDC, or DPoP support
  (`dpop_signing_alg_values_supported` absent), so sender-constrained tokens are not available.
- `aud` is fixed to the app's client ID plus `"EVE Online"`, so all Polarized users share it.
- Therefore a token is **replayable by whoever sees it until `exp`**. A peer that received another
  member's token could present it to a third peer within the 20-minute window. Any binding to the map
  or the handshake has to come from Polarized's own protocol, e.g. require a token with a recent `iat`
  only inside the already authenticated (map-secret HMAC) channel, and treat `jti` as single-use per
  verifier. These limit replay but cannot prevent a malicious member who already holds the map secret
  from relaying a token it was shown (design consideration, not a CCP fact).

## 5. Corporation and alliance

- **CCP signs nothing that states corp or alliance.** The JWT has no such claim [JWT].
- It must come from a separate public ESI lookup, no token needed [ESI]:
  - `POST /characters/affiliation` with a list of character IDs: returns `character_id`,
    `corporation_id`, `alliance_id` (and faction). Unauthenticated, cached 3600 s.
  - `GET /characters/{character_id}`: includes `corporation_id`, `alliance_id`. Unauthenticated,
    cached 86400 s (live response: `cache-control: public, max-age=86400`).
  - `GET /corporations/{corporation_id}`: includes `alliance_id`, cached 3600 s.
- ESI responses are served over TLS but are **not signed**; a peer cannot forward a lookup result as
  proof. Each verifier has to do its own ESI lookup (over Tor this is fine: no token is involved).
- Freshness: corp changes can take up to the cache time to show (about 1 hour via affiliation; up to
  24 hours via the character endpoint). Use `/characters/affiliation` for gate checks.

## 6. Owner hash and character transfer

- `owner` is the v2 replacement for the v1 `CharacterOwnerHash` [MIGRATE].
- CCP best practice: "Do not use character_id as an primary identifier for a character/user link.
  Instead, use CharacterOwnerHash. This is so, if a character is sold, the new owner doesn't appear to
  be the same as the old owner." [BEST]
- So the hash changes when the character moves to another account and stays the same otherwise
  (stability under no transfer is from community/forum statements, unconfirmed in CCP docs).
- A verifier can tell "same character, different account than last time", but cannot learn which
  account. Whether the hash is per-character (so alts on one account do not share it) is not stated by
  CCP; [ARTICLE] implies third parties cannot link characters on one account. Unconfirmed.
- For gating, transfer does not change corp membership, so the owner hash is mostly useful to detect
  a sold gate character (e.g. pin `owner` with the member) rather than for the corp check itself.

## Summary for the handshake decision

1. A member can prove "I control character X right now" with a CCP-signed JWT that any peer verifies
   offline against cached JWKS (RS256 today, ES256 key published).
2. Lifetime is 20 minutes; a refresh token (kept private) mints new ones without the user.
3. A scopeless token is likely possible (unconfirmed by CCP docs) and would grant nothing in ESI; then
   showing it to peers leaks only identity plus a short replay window.
4. Tokens cannot be bound to a nonce or the map; replay until `exp` must be limited by the protocol.
5. Corp/alliance is never CCP-signed; each peer looks it up itself via public, unauthenticated
   `POST /characters/affiliation` (cached up to 1 h).
6. `owner` changes on character transfer, useful to notice a sold gate character.
