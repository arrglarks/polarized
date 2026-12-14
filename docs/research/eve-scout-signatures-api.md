# What EVE-Scout's public signatures API guarantees

Research for [#220](https://github.com/arrglarks/polarized/issues/220) (parent map [#219](https://github.com/arrglarks/polarized/issues/219), destination [#131](https://github.com/arrglarks/polarized/issues/131)). Researched 2026-12-14.

## Sources

- **OpenAPI spec (primary).** `https://api.eve-scout.com/` redirects to `/ui/`, a RapiDoc page titled "EvE-Scout Backend API v2" that loads `./openapi.yaml`. The spec is split into files with relative `$ref`s, all served under `/ui/`. It is OpenAPI 3.1.0, `info.version: 2.1.55`, `last-modified: Thu, 25 Dec 2025`. The files used here:
  - [`/ui/openapi.yaml`](https://api.eve-scout.com/ui/openapi.yaml): the root, with the API description (S below).
  - [`/ui/paths/public/signatures.yaml`](https://api.eve-scout.com/ui/paths/public/signatures.yaml): `GET /v2/public/signatures` (P below).
  - [`/ui/schemas/signature_representation.yaml`](https://api.eve-scout.com/ui/schemas/signature_representation.yaml): the entry schema (R below).
  - [`/ui/paths/private/signatures.yaml`](https://api.eve-scout.com/ui/paths/private/signatures.yaml), [`/ui/paths/private/signatures/signatures.yaml`](https://api.eve-scout.com/ui/paths/private/signatures/signatures.yaml), [`/ui/paths/private/signatures/signature_type.yaml`](https://api.eve-scout.com/ui/paths/private/signatures/signature_type.yaml), [`/ui/schemas/signature_modification.yaml`](https://api.eve-scout.com/ui/schemas/signature_modification.yaml): how scouts create, patch, retype and delete entries (private, needs EVE SSO; read only for what they say about the data's life cycle).
  - [`/ui/schemas/public_wormhole.yaml`](https://api.eve-scout.com/ui/schemas/public_wormhole.yaml) and `GET /v2/public/wormholetypes`: EVE-Scout's own hole-type table, used to cross-check samples.
- **Website.** [www.eve-scout.com](https://www.eve-scout.com/) is a Vue app (bundle `/assets/index-D9jZ1MXl.js`). Its About page links the API docs and names the GitHub issue tracker. How it renders the feed is quoted below as a hint of the publisher's own reading, not as a guarantee.
- **GitHub.** [Signal-Cartel/EveScout](https://github.com/Signal-Cartel/EveScout) is an issue tracker only (README, no code, no licence, last push 2023-09). Its README lists the public endpoints and a staging system (`https://esapi.ultramega.info/v2`).
- **Live samples.** A few unauthenticated `GET https://api.eve-scout.com/v2/public/signatures` with a generic User-Agent, on 2026-12-14 from 10:36Z (see "Samples" at the end).

A web search found no other EVE-Scout page on terms, rate limits or attribution.

Anything marked **(documented)** is stated in the spec. **(sample)** is what the live responses showed. **(inference)** is my reading, not stated anywhere.

## Short answers

| Bullet | Answer |
|---|---|
| Partial entries | The public feed never contains them **(documented)**: an entry is "public" only once it "has been fully scanned and has not expired or been deleted". Every sampled entry was `completed: true` with every field present and none `null`. Partial entries exist only on the private endpoint. |
| Identity | `id` is the hub-side **signature** row's ID, assigned when a scout first pastes it from the probe scanner and used for PATCH/DELETE **(documented)**. It stays the same through completion and edits, but edits can change the far system, far signature, hole type and direction **(documented)**. A hole that gets deleted and re-added comes back under a new `id` **(inference)**. In JSON the `id` is a **string** (`"80341"`), although the spec says `int64` **(sample)**. |
| Sides | `out_*` is always the hub, Thera (`31000005`) or Turnur (`30002086`) **(documented, enum)**. `wh_type` is never K162. `wh_exits_outward: true` means `wh_type` is on the hub side and K162 is outside; `false` means the reverse **(documented)**. So the other side is always K162. All 24 samples agreed with EVE-Scout's own type table. |
| Lifetime | `expires_at` is EVE-Scout's own estimate **(sample/inference)**: in all 24 samples it was exactly `created_at` + the type's max lifetime + 1 h (17 h for 16 h holes, 25 h for 24 h holes), counted from when a scout first logged the signature. A scout's EOL report resets it to now + 4 h **(documented, `set_eol`)**, so it can change, but only earlier. There is no EOL flag; "below 4 hours" is the documented EOL cue. `remaining_hours` is just the floor of `expires_at` − response time, in whole hours **(sample)**, and goes stale in the cache. |
| Retirement | Both **(documented)**: an entry leaves when `expires_at` passes, or when a scout (soft-)deletes it. Nothing is documented about how quickly scouts delete holes they find gone. Yes, the feed does list entries past `expires_at` **(sample)**: the CDN served responses generated 8 to 15+ minutes earlier, and two entries were already about 3 minutes past `expires_at`. A freshly generated copy had dropped them. |
| Size | Enum `small`, `medium`, `large`, `xlarge`, `capital`, `unknown` **(documented)**. Samples matched max jump mass as: 62 Mt → `medium`, 375 Mt → `large`, 1 Gt → `xlarge`, 2 Gt → `capital` **(sample)**. Mapped onto our **Size**: small→S, medium→M, large→L, xlarge→XL, capital→XL, unknown→none **(inference)**. |
| Terms | No rate limit, terms of use, licence or attribution request is published anywhere I could find. The spec says the public endpoints "can also be consumed by third parties to feed the provided information into other tools related to EVE-Online" **(documented)**. The TTL is 300 s (`Cache-Control: max-age=300`) **(documented)**. The contact is Sky Diamond (spec `info.contact`, GitHub README, Discord). |

## 1. Partial entries

**Documented.** P's description of the public list says:

> A `signature` is considered "public" if it has been fully scanned and has not expired or been deleted.

The private `GET /v2/private/signatures`, by contrast, lists every "open" signature (not expired or deleted), including unscanned and non-wormhole ones. Partial entries live there and are not public.

R makes only these fields `required`: `id, created_at, created_by_id, created_by_name, completed, expires_at, signature_type, out_system_id, out_system_name, out_signature`. Everything else (`updated_*`, `completed_*`, `wh_exits_outward`, `wh_type`, `max_ship_size`, `remaining_hours`, all `in_*`, `comment`) is optional. That shape belongs to the private, partial case. A completed public entry should have them all, but the schema doesn't promise it.

**Sample.** 24 of 24 entries had `completed: true`, `signature_type: "wormhole"`, every key from `id` through `in_signature`, and no `null`s. No entry had a `comment` key. The modification schema calls `comment` "Internal comment", so the public feed apparently leaves it out **(inference)**. `completed_at == updated_at` in 23 of 24. The other one (`80378`) was edited after completion.

**Inference.** "How often do partial entries occur" doesn't apply to the public feed: an import never sees them. A parser should still accept missing optional fields and skip any entry with `completed != true` or without `in_system_id`. The website does the same kind of thing: it renders `wh_type ?? "K162"`.

## 2. Identity

**Documented.**
- R: `id` is "A unique, numeric ID assigned to this signature when it was added to the system. This is used for PATCH and DELETE operations."
- An entry is created by "Bulk Add Signatures" from a pasted probe-scanner list. That happens before the signature is known to be a wormhole (`signature_type` may be `unknown`). An existing signature with a known type is skipped. One with type `unknown` is updated in place, keeping its row.
- Completion and corrections go through `PATCH /v2/private/signatures/{id}` on the same row. The patchable fields are `in_system_name`, `in_signature`, `wh_type`, `wh_exits_outward`, `comment` and `set_eol`.
- "Switch Signature Type" (`PUT .../{id}/type`): if the current type is `wormhole`, "all data except create data, update data and the comment get purged". The row, and so the `id`, stays.
- DELETE is a soft delete, and soft-deleted rows are hidden from GET.

**What follows (inference).**
- `id` is stable from first paste through completion and every edit. But **an edit can change what the `id` points at**: the far system (`in_system_*`), the far sig, `wh_type` and the direction. A consumer that keeps the first version it saw can end up wrong.
- `id` identifies a **hub-side signature**, not a wormhole. If a scout deletes an entry and later pastes the same sig again, Bulk Add sees no existing (non-deleted) row and creates a new one, so the same hole comes back under a new `id`. The spec doesn't say whether "already exists" includes soft-deleted rows, so I can't confirm it either way.
- A direct Thera↔Turnur hole (Thera has V898 holes to lowsec, and Turnur is lowsec) could in principle be listed twice, once under each hub, with two `id`s. No sample had a hub as `in_system_name`. This is an edge case, not confirmed.
- **The `id` is a JSON string** (`"id": "80341"`), although R declares `integer`/`int64` **(sample)**. Parse both.

## 3. Sides

**Documented.**
- R: `out_system_id` enum `[31000005, 30002086]`, `out_system_name` enum `[Thera, Turnur]`, "The in-game ID of the system being scanned". `in_*` is "the other side of the wormhole from the system being scanned". `out_signature` and `in_signature` are the probe-scanner IDs on each side.
- R, `wh_type`: "The in-game wormhole entrance type (e.g., not `K162`)."
- R, `wh_exits_outward`: "If set to `true`, it's expected that the assigned wormhole type is on the Thera/Turnur side of the signature and K162 is on the other side of the signature."
- P adds: "To locate the entrance and exit of the wormhole, `wh_exits_outward` can be used. When set to `true`, the wormhole type is on the hub's side (Thera or Turnur) and K162 can be found on the outside."

So: `true` → hub end is `wh_type`, far end is K162. `false` → far end is `wh_type`, hub end is K162. The other end is always K162 by construction. That matches the game, where every hole is a typed end paired with a K162.

**Sample (cross-check).** 12 `true`, 12 `false`. Every `true` type had EVE-Scout's `wormholetypes` source set to the hub class: E587 (source c12 → ns), S199/N944/B449 (source ls/ns, i.e. from Turnur). Every `false` type targets the hub: F135, M164, L031, T458 → c12 (Thera); J377 → ls (Turnur). The website draws the same way: it puts the type next to `out_signature` when `wh_exits_outward` and next to `in_signature` otherwise.

`in_system_class` uses EVE-Scout's own enum (`c1`–`c6`, `c12`–`c18`, `c25`, `hs`, `ls`, `ns`, `drone`, `jove`, `exit`, `unknown`). For an import we'd rather look `in_system_id` up in our SDE **(inference)**.

## 4. Lifetime

**Documented.**
- R: `expires_at`: "The time when the signature will expire." `remaining_hours`: "The remaining hours between now and the expiry time of the signature."
- P: "The EOL status of a signature can be determined by its `expires_at` property. If this drops below 4 hours, the wormhole is getting close to its end of life."
- Modification schema, `set_eol`: "If set to `true`, the signatures expiry time will be recalculated (4h from now)". This is how a scout reports EOL.

The spec doesn't say how the initial `expires_at` is set.

**Sample.** In all 24 entries, `expires_at − created_at` was exactly **17:00:00** for types whose `max_stable_time` is 960 min (16 h): E587, F135, M164, T458, B449, S199, L031, T405. It was exactly **25:00:00** for types with 1440 min (24 h): J377, N944, A982, N770. So `expires_at` = time a scout first pasted the sig + nominal max lifetime + 1 h. No sample showed a `set_eol` reset. The data can't tell one apart anyway, except that it would break this formula.

**Inference.**
- `expires_at` is **EVE-Scout's own estimate, not a game value**. It runs from when the sig was first logged, not from when the hole spawned (which may have been earlier), plus an hour's margin. Treat it as a generous upper bound. Without an EOL report, the hole may well die before it.
- It changes over an entry's life only through `set_eol` (→ now + 4 h, normally earlier than before). Possibly also through other private edits the spec doesn't show.
- There is **no explicit EOL flag**. "< 4 h left" is both the documented EOL cue and the natural end of every entry, so a consumer can't tell "a scout saw it EOL" from "it's old". At best it can infer an EOL report when `expires_at` ≠ `created_at` + nominal + 1 h, which needs our own copy of each type's max lifetime.
- `remaining_hours` adds nothing. It's derived from `expires_at` and computed when the response is generated. In sample 1, it matched `floor((expires_at − t_gen) / 1 h)` for all 24 entries, where `t_gen` = `Expires` header − 300 s. Values ran from 0 to 19. A cached response carries a stale value, so compute from `expires_at` instead. The website shows "< (remaining_hours + 1) hours" and marks EOL below 3.
- The feed carries **no mass status** (fresh / reduced / critical) at all.

## 5. Retirement

**Documented.** The public list excludes entries that "expired or been deleted". Deletion is a scout's soft delete. So both routes exist: expiry by time, and a scout removing it. Nothing documents how diligently scouts delete collapsed holes, or whether a hole seen gone is deleted or EOL-marked.

The response also has an `X-Last-Signaleer-Hub-Interaction` header **(documented)**: "the last time one of our scouts interacted with our private Hub Scan Tool". It's a direct measure of how fresh the feed's human input is. In the samples it was `07:11:57Z`, about 3.5 h before the requests.

**Sample.** Yes, the feed lists entries past `expires_at`:
- Sample 1 (served 10:36:46Z, `x-cache: TCP_HIT`, `Expires: 10:33:38Z`) held `80355` and `80358` with `expires_at` 10:33:46Z, already 3 minutes past, with `remaining_hours: 0`.
- Sample 2 (served 10:38:11Z) was byte-identical (same ETag) but carried `Expires: 10:27:40Z`. The CDN (Azure Front Door, per `x-azure-ref`) was serving a copy generated around 10:22:40Z, more than 15 minutes old and over 10 minutes past its own `Expires`.

- Sample 3 (served 10:39:55Z, `?system_name=thera`, `x-cache: TCP_REMOTE_HIT`, `Expires: 10:43:03Z`, so generated around 10:38:03Z) no longer held `80355` or `80358`. Its other 12 Thera entries were the same as in sample 1, apart from `remaining_hours`. Nothing new appeared, which fits the hub-interaction header (no scout activity since 07:11Z).

The expiry filter runs when the origin builds the response: entries vanish once a fresh copy is generated after their `expires_at`. The CDN may then serve a response well past its TTL, and different edges hold different copies.

**Inference.** A consumer must also retire by its own clock (`expires_at <= now`), not only by an `id`'s absence from the feed. And absence from one fetch may lag reality by 15+ minutes.

## 6. Size

**Documented.** R, `max_ship_size`: "The maximum amount of mass that can transit a wormhole in one go", enum `small, medium, large, xlarge, capital, unknown`.

**Sample.** Joined against EVE-Scout's `wormholetypes` `max_jump_mass`:

| `max_ship_size` | types seen | `max_jump_mass` |
|---|---|---|
| `medium` | J377, T458 | 62,000,000 |
| `large` | F135, A982, N770, T405 | 375,000,000 |
| `xlarge` | E587, M164, L031, B449 | 1,000,000,000 |
| `capital` | S199, N944 | 2,000,000,000 |

`small` wasn't seen. The type table's only smaller jump mass is 5,000,000. One type has 410,000,000. Its bucket is not observed, presumably `large`.

**Inference, mapped to our Size** (GLOSSARY: S < 62 Mt ≤ M < 375 Mt ≤ L < 1 Gt ≤ XL):

| EVE-Scout | ours |
|---|---|
| `small` | S |
| `medium` | M |
| `large` | L |
| `xlarge` | XL |
| `capital` | XL |
| `unknown` | none |

Since our Size is defined from the non-K162 end's hole type, and `wh_type` is always present on a completed entry, an import can compute Size from `wh_type` with our own data and ignore `max_ship_size`. That keeps it consistent with hand-entered connections.

## 7. Terms, rate limits, attribution

**Documented.**
- S: "The public endpoints available (`/v2/public`) are used to render our website but can also be consumed by third parties to feed the provided information into other tools related to EVE-Online."
- P: `Cache-Control` "The TTL for this resource is 300 seconds". Observed: `cache-control: public, max-age=300`, plus `access-control-allow-origin: *`.
- Errors: 400 and 503 (`ESAPI-0029` "service unavailable") on this endpoint. `system_name` must be `thera` or `turnur` (else `ESAPI-0010`).
- The `examples` query parameter produces random entries, "available on non-production system only" (staging `esapi.ultramega.info`).
- Contact: `info.contact` = Sky Diamond, `https://wiki.signalcartel.space/`. The README points to Sky Diamond on Discord and to the GitHub issue tracker.

**Not found.** No rate limit (no 429 documented, no rate-limit headers), no terms of use, no licence (the GitHub repo has none) and no attribution request. The website's "Info" section just links the API docs. Nothing was found on whether third-party traffic should identify itself or be cached.

**Inference.** Polling more often than every 5 minutes gets nothing new (the CDN may even serve older copies). Crediting EVE-Scout / Signal Cartel is courtesy, not a stated requirement. Each entry also names the scouts (`created_by_*`, `updated_by_*`, `completed_by_*` character IDs and names), which the website shows. Any credit could use them, and any copy we sync spreads them.

## Samples

| # | served (Z) | query | `x-cache` | `Expires` | entries |
|---|---|---|---|---|---|
| 1 | 10:36:46 | none | TCP_HIT | 10:33:38 | 24 (Thera 14, Turnur 10) |
| 2 | 10:38:11 | none | TCP_HIT | 10:27:40 | identical to 1 (same ETag) |
| 3 | 10:39:55 | `system_name=thera` | TCP_REMOTE_HIT | 10:43:03 | 12; sample 1's Thera entries minus the two expired ones |

Sample 1 distributions: `max_ship_size` large 7, xlarge 7, medium 5, capital 5. `in_system_class` ns 7, ls 4, c5 3, c4 2, hs 2, c2 2, c3 2, c6 1, c1 1. `wh_exits_outward` 12/12. One entry, trimmed:

```json
{
  "id": "80341",
  "created_at": "2026-12-13T14:10:13.000Z",
  "updated_at": "2026-12-13T14:16:30.000Z",
  "completed_at": "2026-12-13T14:16:30.000Z",
  "completed": true,
  "wh_exits_outward": false,
  "wh_type": "J377",
  "max_ship_size": "medium",
  "expires_at": "2026-12-14T15:10:13.000Z",
  "remaining_hours": 4,
  "signature_type": "wormhole",
  "out_system_id": 30002086, "out_system_name": "Turnur", "out_signature": "QTD-070",
  "in_system_id": 31001827, "in_system_class": "c4", "in_system_name": "J150625",
  "in_region_id": 11000022, "in_region_name": "D-R00022", "in_signature": "NEK-325"
}
```

(The `*_by_id` / `*_by_name` scout fields are omitted here.)
