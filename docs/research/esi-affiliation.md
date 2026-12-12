# Research: looking up a character's corporation and alliance through ESI

For "Research: looking up a character's corporation and alliance through ESI"
(#148), feeding "Decide: re-check interval, ESI-down grace period, and where
lookups run" (#152). Gathered 2026-12-12.

Sources, in order of trust:

- **Spec**: the live OpenAPI spec,
  `https://esi.evetech.net/meta/openapi.json?compatibility_date=2026-11-19`
  (`info.version` 2026-11-19, the latest date listed by
  `https://esi.evetech.net/meta/compatibility-dates`).
- **Headers**: real unauthenticated requests made from this machine (clearnet)
  on 2026-12-12, with `X-Compatibility-Date: 2026-11-19`.
- **Docs**: CCP's developer docs,
  [Rate limiting](https://developers.eveonline.com/docs/services/esi/rate-limiting/) and
  [Best practices](https://developers.eveonline.com/docs/services/esi/best-practices/).
- **Code**: this repo, `crates/esi` and `crates/app`.
- **Community**: EVE forum threads. Used only where CCP says nothing, and
  marked unconfirmed.

## Answer in brief

- Use **`POST /characters/affiliation`**: public (no token), up to 1000
  character IDs per call, returns `corporation_id` and `alliance_id` (and
  `faction_id`) for each. Its answer can be **up to 1 hour stale**
  (server-side cache TTL 3600 s).
- To expand an allowed alliance, don't list its corporations: compare the
  character's `alliance_id` from affiliation with the policy directly.
  `GET /alliances/{id}/corporations` exists (1 h cache) but isn't needed.
- None of these routes is in a rate-limit group today. Only the **error
  limit** applies: 100 non-2xx/3xx answers a minute, then 420 on every route.
  One invalid ID makes the whole affiliation batch a 400, which counts as an
  error.
- **Tor: unconfirmed.** No Tor client on this machine, so it wasn't tried. ESI
  is served directly from AWS (no Cloudflare, no CDN), and SSO and JWKS sit
  behind Amazon CloudFront. CCP's docs say nothing about Tor, proxies or
  blocking.
- Today the app calls ESI over clearnet with `reqwest`, never over Tor, from
  `crates/esi` (`Poller`, `Characters`/SSO). Arti is used only for peer
  traffic.

## Endpoints

| Route | Auth | Bulk | Gives | Server cache (spec) | Live headers |
|---|---|---|---|---|---|
| `POST /characters/affiliation` | none | 1–1000 unique IDs (`maxItems: 1000`) | `character_id`, `corporation_id`, `alliance_id`?, `faction_id`? | `x-server-cache-ttl: 3600`, `x-client-cache-ttl: 3600` | no `Cache-Control`/`Expires`/`ETag`; `x-esi-cache-status: MISS` on repeats |
| `GET /characters/{id}` | none | one | `corporation_id`, `alliance_id`, name, … | 86400 (24 h) | `cache-control: public, max-age=86400, must-revalidate, stale-if-error=900`; `Expires` +24 h; `ETag`; `Last-Modified` |
| `GET /characters/{id}/corporationhistory` | none | one | list of `corporation_id` + `start_date` | 86400 | — |
| `GET /corporations/{id}` | none | one | `alliance_id`, name, ticker, … | 3600 | `max-age=3600`, `Expires` +1 h, `ETag` |
| `GET /alliances/{id}/corporations` | none | one | IDs of current member corps | 3600 | `Expires` +1 h, `ETag` (strong) |
| `GET /alliances/{id}` | none | one | name, ticker, executor | 3600 | — |
| `POST /universe/ids` | none | 1–500 names | names to IDs (for the policy picker) | "names cached 12 hours" | — |

Spec: none of these operations has a `security` requirement, so none needs a
token. (Spec.)

Affiliation sample (Headers):

```
POST /characters/affiliation  [196379789,443630591]
200 [{"alliance_id":159826257,"character_id":196379789,"corporation_id":1164409536},
     {"character_id":443630591,"corporation_id":1000167}]
```

A character in an NPC corp, or a corp in no alliance, has no `alliance_id`.

**Bad IDs fail the batch.** `[1]` and `[196379789,123]` both answered
`400 {"error":"Invalid character ID"}`, and each took one off
`x-esi-error-limit-remain`. (Headers.) So a peer that claims a bogus character
ID can cost an error and poison a batch: validate IDs, or fall back to
one-by-one after a 400. What affiliation answers for a deleted (biomassed)
character wasn't tested. (Unconfirmed.)

`/characters/{id}` gives the same two fields but with a 24-hour cache, so it is
the wrong route for gating.

## Freshness

- **ESI side**: affiliation is cached server-side for up to **1 hour** (spec
  `x-server-cache-ttl: 3600`). It sends no `Expires` or `ETag`; CCP's best
  practices say "typically POST methods have no cache information". So after
  a character changes corp, the gate sees it within **≤ 1 h**; re-asking more
  often than hourly gains nothing for a given character (but costs nothing in
  rate-limit tokens either). `x-esi-cache-status: MISS` on a repeat of the same
  body suggests the cache is keyed per character rather than per request; that
  is not documented. (Unconfirmed.)
- `/characters/{id}` would lag up to **24 h** (spec and `Expires`).
- **Game side** (when the corp change itself happens): CCP's docs say nothing.
  Forum reports: a member without roles can be expelled instantly; a member
  with roles must have them removed and then wait 24 h before being kicked;
  someone in space can't be kicked until they dock or go offline; quitting to
  an NPC corp is immediate. (Community, unconfirmed:
  [Corp Management: Role and 24h Kick Timer](https://forums.eveonline.com/t/corp-management-role-and-24h-kick-timer/518536),
  [How to kick?](https://forums.eveonline.com/t/how-to-kick/119446).)
  In wormhole space, where members rarely dock, a kick may wait until the
  member logs off.

So the worst case from "kicked" to "gate drops the peer" is roughly: game-side
delay + ≤ 1 h ESI cache + the gate's own re-check interval.

## Rate and error limits

From [Rate limiting](https://developers.eveonline.com/docs/services/esi/rate-limiting/) (Docs):

- Token buckets per *rate-limit group* and user, floating 15-minute window.
  Authenticated routes are keyed `<applicationID>:<characterID>`;
  unauthenticated routes are keyed on **`<sourceIP>`** (or
  `<sourceIP>:<applicationID>` if a token is sent). 2xx costs 2 tokens, 3xx 1,
  4xx 5, 5xx 0; an empty bucket answers 429 with `Retry-After`.
- "isn't active on all routes yet": routes outside a group have only the older
  **error limit**: at most 100 non-2xx/3xx answers a minute, after which ESI
  answers **420 on all routes**, including rate-limited ones. The docs don't
  say what the error limit is keyed on.
- There are also per-IP limits in front of ESI ("monolith" limits) that can
  answer 429 or 520 without the usual headers.

From the spec and headers:

- The spec's `x-rate-limit` groups (e.g. `char-location`, `char-detail`) are
  **not** on affiliation, `/characters/{id}`, `/corporations/{id}` or the
  alliance routes. The live answers carried no `X-Ratelimit-*` headers, only
  `X-Esi-Error-Limit-Remain` / `-Reset`. (Spec, Headers.) So today, only the
  error limit binds these lookups. CCP may add a group later; the code should
  honour 429/`Retry-After` anyway.

From [Best practices](https://developers.eveonline.com/docs/services/esi/best-practices/) (Docs):
"Circumventing the ESI caching can get you banned from ESI"; send a
`User-Agent` naming the app.

What this means for "every member checks every peer at every handshake, and
re-checks periodically":

- One affiliation call covers up to 1000 peers, so a member's whole peer list
  is one request per re-check. Cache each answer locally for an hour (the
  server does anyway) and a handshake with a recently checked peer needs no
  request at all.
- Successful calls cost nothing against any limit today. The risk is errors:
  bad IDs (400) and ESI outages count toward the 100/minute error limit. The
  existing poller already stops at `ERROR_LIMIT_FLOOR` (10 left) and shares
  that pause with these lookups if they use the same client.

## Tor

**Not tried; unconfirmed.** No Tor client (`tor`, `torsocks`, `arti`) on this
machine and nothing listening on 9050/9150. The app embeds arti
(`polarized-net-arti`) for peer traffic, but building it was out of scope on
this Raspberry Pi.

What was seen (Headers, from clearnet):

- `esi.evetech.net` resolves to AWS eu-west-1 addresses (34.247.35.230,
  34.250.66.74, 52.214.161.156) and answers with no `server: cloudflare`,
  `cf-ray` or CloudFront headers. No CDN or bot-challenge layer is visible.
- `login.eveonline.com` (including `/oauth/jwks` and
  `/.well-known/oauth-authorization-server`) is served by **Amazon
  CloudFront** (`via: … cloudfront.net`, `x-amz-cf-pop`). CloudFront can be
  fronted by AWS WAF, which can block anonymizer IPs by a managed rule; whether
  CCP enables that is unknown.
- CCP's docs don't mention Tor, proxies, VPNs or IP blocking. A web search found
  no reports either way.

Risks if lookups go over Tor even if they aren't blocked:

- Unauthenticated limits are keyed on source IP, so every Tor user leaving
  through the same exit shares the per-IP limits (and possibly the error
  limit). A busy exit could already be at 420.
- CCP bans abusive clients by IP; a banned exit would fail for everyone on it.

To settle it: run `curl --socks5-hostname 127.0.0.1:9050` against
`https://esi.evetech.net/characters/affiliation` and
`https://login.eveonline.com/oauth/jwks` from a machine with Tor, across a few
circuits.

## The existing ESI client

`crates/esi` (`polarized-esi`) (Code):

- `sso.rs`: EVE SSO v2 with PKCE; `https://login.eveonline.com/v2/oauth/authorize`,
  `/v2/oauth/token`, and `/oauth/jwks` for verifying access-token JWTs
  (`jwt.rs`). Client ID `REGISTERED_CLIENT_ID`; scopes in `lib.rs::SCOPES`
  (location, ship type, online only).
- `poll.rs`: `Poller` polls `GET /characters/{id}/location`, `/online` and
  `/ship` with a bearer token. It builds one `reqwest::Client` (native-tls,
  `USER_AGENT` = `Polarized/<version> (+repo URL)`, 10 s timeout), sends
  `X-Compatibility-Date: 2026-11-19` (`COMPATIBILITY_DATE`), uses unversioned
  routes, honours `Expires`, `ETag`/`If-None-Match`, 429 `Retry-After`, and 420
  with a shared pause; it pauses all polling when
  `X-Esi-Error-Limit-Remain` ≤ `ERROR_LIMIT_FLOOR` (10). Base URL comes from
  `EsiConfig` (`https://esi.evetech.net/`), so tests point it at the fake in
  `crates/esi/src/fake/`.
- Everything goes over **clearnet**; there's no proxy or SOCKS setup. Arti
  (`polarized-net-arti`, wired in `crates/app/src/lib.rs`) carries only peer
  traffic.

Reuse: an affiliation lookup fits next to the poller, sharing its client,
`EsiConfig`, compatibility date, user agent and error-limit pause. It needs no
token and no new scope. If the gate character must be *proven* (not just
named), that proof is the SSO JWT the app already verifies against JWKS (the
`sub` claim carries the character ID); that question belongs to other tickets.
