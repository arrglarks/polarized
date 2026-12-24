# What zKillboard's live kill feeds offer and allow

Research for [#384](https://github.com/arrglarks/polarized/issues/384) (parent map [#383](https://github.com/arrglarks/polarized/issues/383), spec draft [#382](https://github.com/arrglarks/polarized/issues/382)). Researched 2026-12-24.

## Sources

- **API docs (primary).** [zkillboard.com/api/docs/](https://zkillboard.com/api/docs/), rendered from [`public/api/api.json`](https://github.com/zKillboard/zKillboard/blob/d33112f74931187ba295bd39817b963c4ded5f37/public/api/api.json) (**D** below). The [GitHub wiki](https://github.com/zKillboard/zKillboard/wiki) pages are now marked "retained for historical reference" and point here. The wiki's [R2Z2 page](https://github.com/zKillboard/zKillboard/wiki/API-(R2Z2)) (**W**) still explains some things D doesn't.
- **Client rules (primary).** [`setup/r2z2/AGENTS.md`](https://github.com/zKillboard/zKillboard/blob/d33112f74931187ba295bd39817b963c4ded5f37/setup/r2z2/AGENTS.md) (**A**), instructions for programs that read the feed, and [`public/llms.txt`](https://github.com/zKillboard/zKillboard/blob/d33112f74931187ba295bd39817b963c4ded5f37/public/llms.txt) (**L**).
- **Server source (primary).** [zKillboard/zKillboard](https://github.com/zKillboard/zKillboard) at `d33112f` (2026-12-23). Paths below are in that commit. It is the public code; the live server could differ.
- **Info pages.** [`information/delayed.md`](https://github.com/zKillboard/zKillboard/blob/d33112f74931187ba295bd39817b963c4ded5f37/information/delayed.md), `faq.md`, `legal.md`, `about.md`, served under `zkillboard.com/information/`.
- **RedisQ.** [README](https://github.com/zKillboard/RedisQ) at `6d81225`, repo archived.
- **ESI.** The [OpenAPI spec](https://esi.evetech.net/meta/openapi.json) (compatibility date 2026-12-01), [Rate Limiting](https://developers.eveonline.com/docs/services/esi/rate-limiting/), [Best Practices](https://developers.eveonline.com/docs/services/esi/best-practices/), [Developer License Agreement](https://developers.eveonline.com/license-agreement).
- **EVE Ref.** [Daily killmail archives](https://docs.everef.net/datasets/killmails.html): ESI killmails for the IDs and hashes zKillboard knows. Not a primary source for zKillboard, used only to measure volume and delay.

**(documented)**: stated in the docs. **(source)**: read in the server code, not promised. **(sample)**: observed. **(inference)**: my reading.

**Limit on sampling.** A and L tell clients to send a User-Agent with a maintainer contact or project URL. This research had to stay anonymous, so live requests to zKillboard stopped at three (the sequence pointer, the daily totals and the docs page). **No numbered R2Z2 file and no `/api/` query was fetched.** Their shape and behaviour below come from the docs and source. Delay was measured indirectly (§3).

## Short answers

| Bullet | Answer |
|---|---|
| Feeds | **R2Z2** is the live feed: one static JSON file per killmail at `https://r2z2.zkillboard.com/ephemeral/{sequence}.json`, numbered in order **(documented)**. **RedisQ is shut down**: sunset announced for 2026-05-31, repo archived, its hosts no longer resolve **(documented, sample)**. No public websocket is documented. R2Z2 has no filters, so requests say nothing about the map. |
| Per-system API | `/api/systemID/{id}/` works but is a poor live source: it **withholds kills less than 5 minutes old** **(documented)**, is cached for 1 hour **(documented)**, and names the system. |
| Contents | Everything #382 needs is in the one file: ID, hash, the full ESI killmail (time, system, victim, attackers) and zKillboard's `npc`, `solo`, value and labels **(documented, source)**. Only names need another lookup. |
| Resume | The cursor is just a number, the same for everyone, with no session. Any client can carry on from another's. Files last **at least 24 hours** **(documented)**; daily archives cover older gaps. |
| Volume | About **10 kills/min** (600/h) in all New Eden, about **0.9/min** (56/h) in wormhole space, **0.2 to 1 per hour** in a random 10 to 50 J-space systems, very bursty **(sample)**. |
| Delay | Not real time. zKillboard polls ESI, which caches for 5 minutes. In the sample, 39% of kills had been fetched from ESI by anyone within 2 minutes and 72% within 5. Pilots can also delay posting by 1 to 72 hours. |
| Limits | 15 requests/s per IP; wait at least 6 s after a 404; don't poll the pointer; non-empty User-Agent, with contact or project URL asked for **(documented)**. |
| Terms | No stated ban on passing data on, and no attribution demanded. L asks agents to include zKillboard links. |
| Checking a kill | `GET /killmails/{id}/{hash}` on ESI needs no login and settles it. The hash alone **can't**: anyone can compute a valid one, and it doesn't cover the system. |
| ESI `system_kills` | **Excludes wormhole space** **(documented)**, hourly counts only. Not a fallback for J-space. |

## 1. Feeds

### What is live

| Feed | State on 2026-12-24 |
|---|---|
| **R2Z2** | Live **(documented, sample)**. The pointer answered with `{"sequence":101146633}`. |
| **RedisQ** (`zkillredisq.stream`, earlier `redisq.zkillboard.com`) | Gone. README: "RedisQ will be sunsetted on May 31, 2026" **(documented)**. Neither host resolved **(sample)**. |
| Websocket | The site uses `/websocket/` for its own pages (`public/js/common.js`, `public/map/map.js`). D doesn't list it, and L forbids using internal UI endpoints. Its `littlekill` message has no hash or system (`cron/9.queuePublish.php`) **(source)**. |
| `zkillboard-redisq-websocket` | A relay in front of RedisQ, so without a source now **(inference)**. |
| `/api/{modifiers}/` | Live and documented, a search rather than a feed. |
| Daily archives (`r2z2…/history/…`) | Live **(sample, `totals.json`)**. |

### How R2Z2 works (documented: D, A, W)

1. With no saved position, read `/ephemeral/sequence.json` once.
2. Fetch `/ephemeral/{sequence}.json`. On 200, process it and add one.
3. On 404, wait **at least 6 seconds** and retry the **same** number. Don't skip ahead or go back to the pointer.

The pointer is a hint, updated about every 51 killmails. In the sample it was 10 minutes old.

**What it reveals (inference).** Every client asks for the same numbers in the same order, and D says "filter locally after retrieval". zKillboard and Cloudflare see an IP address, a User-Agent and when the client runs, nothing about the map. That matches the EVE-Scout fetch.

### Compared with the per-system API

| | R2Z2 | `/api/systemID/{id}/` |
|---|---|---|
| Newest kill | When zKillboard publishes it | Withheld until 5 min old **(documented; `view/api.php`)** |
| Caching | New file per kill | `max-age=3600` **(documented, source)** |
| Requests | One per kill in New Eden, whatever the map's size | One per system per poll |
| Reveals | Nothing about the map | Every system on the map |
| Good for | Live use | A one-off lookup of a system's past |

`/api/w-space/` alone could list all wormhole kills without naming a system, but has the same hold and cache.

## 2. Contents

One R2Z2 file **(documented in A; fields read in `cron/9.queueSequences.php`)**:

| Field | Meaning |
|---|---|
| `killmail_id`, `hash` | The ID and ESI hash |
| `esi` | The raw ESI killmail: `killmail_time`, `solar_system_id`, `victim` (character, corporation, alliance, `ship_type_id`, `damage_taken`, `items`, `position`), `attackers[]` (character, corporation, alliance, ship, weapon, damage, `final_blow`) |
| `zkb` | `totalValue`, `fittedValue`, `droppedValue`, `destroyedValue`, `points`, `locationID`, `npc`, `solo`, `awox`, `labels`, `attackerCount`, `href` (the ESI URL) |
| `uploaded_at` | Unix seconds when the file was uploaded, **not** the kill time |
| `sequence_id` | Matches the file name |
| `sequence_updated` | Optional: an *earlier* sequence whose file changed |

- A says not to assume every optional metadata field is present or non-null.
- **`npc`**: no attacker is a player or in a player corporation, or the victim is itself an NPC-corporation entity with no character. **`solo`**: exactly one player attacker, victim a ship but not a capsule, shuttle or corvette, no structure among the attackers **(source, `cron/3.queueProcess.php`)**.
- `labels` include `loc:w-space`, `loc:drifter`, `cat:6` (ship) and `cat:65` (structure), `pvp`, `npc` and ISK bands **(source)**.
- **From ESI:** nothing for a count, time, link or "what died"; ship type IDs resolve from the SDE. A says to use the embedded `esi` instead of fetching each kill. **Character, corporation and alliance names aren't included**, only IDs.

## 3. Delivery

### Ordering, gaps and duplicates

- Sequence numbers are global, strictly increasing and not reused **(documented, W)**. They follow **publishing** order, not kill time.
- **Old kills arrive too.** W: "Older killmails can be added to zKillboard at any time!" So filter on `esi.killmail_time`.
- **The same kill can come back** under a new sequence **(documented)**. Deduplicate by `killmail_id`.
- A 404 means "not yet" at the live edge and "expired" for an old number **(documented)**.
- The uploader stops and retries when a sequence has no killmail, rather than skipping it **(source)**, so a missing number should mean waiting, not a hole **(inference)**.

### Disconnecting, sharing and catching up

- **No queue ID or session.** The position is a plain integer kept by the client, so several clients can read the same files and any of them can resume from a number another hands over **(inference from the documented design)**. RedisQ was different: it kept a per-`queueID` position for 3 hours.
- **Within 24 hours:** nothing is lost. Files "remain available for at least 24 hours" **(documented)**.
- **Beyond that:** daily archives, `/history/{YYYYMMDD}.json` (IDs and hashes) and `/history/raw/{YYYYMMDD}.json` (full ESI, no `zkb`). They're built once a day, after 06:00 UTC **(source, `cron/9.dayDump.php`)**; today's `totals.json` was written at 06:28 UTC and ended with yesterday **(sample)**.
- **Catch-up cost (inference):** about 600 files per hour missed. At W's example pace (10/s) that's 1 minute per hour missed, or about 25 minutes for a full day. A says not to use parallel bursts.

### Where the delay comes from

Kills reach zKillboard by authorised character or corporation access, manual posts and war data. If neither side has authorised it or posts, **the kill never appears** **(documented, `faq.md`)**.

| Step | Time |
|---|---|
| ESI's own cache on `/characters/…/killmails/recent` and `/corporations/…/killmails/recent` | 300 s **(documented, OpenAPI)** |
| Polling a corporation | every 305 s **(source, `cron/1.corporations.nolock.php`)** |
| Polling a character | every 900 ± 30 s ("every 15 minutes" in the FAQ) **(documented, source)** |
| Anyone on a kill in the last 160 minutes | checked again about every 5 minutes **(source, `cron/5.activity*.php`)** |
| Characters without a recent kill | 1 h (over a week), 4 h (a month), 24 h (90 days), 72 h (a year) **(source)** |
| Corporations without a recent kill | 15 min (over 3 days), 1 h (a month), 24 h (a year) **(source)** |
| Manual post | At once; the API waits up to 28 s for processing **(source, `view/api/killmail-add.php`)** |
| Chosen delay | 0, 1, 3, 8, 24 or 72 h after the kill. The shortest among the parties wins, and a manual post overrides it **(documented, `delayed.md`)** |

Delayed kills stay out of R2Z2 too **(documented)**. The page recommends 3 hours for "wormhole chains" and lists "Wormhole Operations: Close holes before your activity is public" as a reason to delay. How many wormhole pilots do this isn't published.

### Measured delay (sample, with limits)

EVE Ref records ESI's `Last-Modified` for each killmail. ESI caches a killmail for 30 days, and on a cache miss `Last-Modified` was the moment of the request (seen in my own sample). So it approximates **when anybody first fetched that kill from ESI**. For 41,402 kills on 2026-12-16, 19 and 22:

| Fetched within | All kills | Wormhole space |
|---|---|---|
| 1 min | 22% | 23% |
| 2 min | 39% | 40% |
| 5 min | 72% | 73% |
| 15 min | 76% | 78% |
| 1 h | 77% | 79% |

Among those fetched within an hour the median was about 2 minutes and the 90th percentile under 5, the same in wormhole space.

- **This isn't R2Z2 latency.** The first fetcher may be another killboard or tool. zKillboard fetches from ESI *before* applying a chosen delay, so delayed kills look fast here. Treat it as a rough best case, plus zKillboard's processing time.
- **The other 23% say nothing.** Their times cluster at 06:00 to 10:00 UTC the next day, which looks like EVE Ref's own daily run refilling the cache.
- `uploaded_at − esi.killmail_time` on R2Z2 files would measure the real figure. That needs a client with a proper User-Agent.

**Is a "nearby kill" warning realistic? (inference)** Partly. Many kills should arrive 1 to 5 minutes late, enough for "there was a fight two jumps away". It can't be a safety alarm: some come hours late and some never, and silence doesn't mean a system is safe. A warning needs a maximum age on `killmail_time`, and should show it.

## 4. Volume

### Method

- **New Eden:** zKillboard's `totals.json`, killmails per day of the kill.
- **By space:** three EVE Ref days: Wednesday 16, Saturday 19 and Tuesday 22 December 2026. They held 99.3 to 99.6% of zKillboard's own count. System IDs `31xxxxxx` are wormhole space ([ID ranges](https://developers.eveonline.com/docs/guides/id-ranges/)); ESI lists 2,604 of them.
- **Per map:** for each of the 72 hours, 400 random picks of N wormhole systems.

### Results (sample)

| | Per day | Per hour | Per minute |
|---|---|---|---|
| New Eden, last 30 days | 14,343 (11,233 to 19,995) | 598 | 10.0 |
| New Eden, last 365 days | 16,527 (up to 36,994) | 689 | 11.5 |
| Known space, three days | 12,124 | 505 | 8.4 |
| **Wormhole space, three days** | **1,342** | **56** (3 to 247) | **0.93** |

Wormhole space was 9.7% of kills. Of those, 4.4% were NPC-only (by zKillboard's rule) and 19% were capsules, usually a second kill beside the ship.

| Random wormhole systems | Kills per hour, mean | Chance of any in a given hour |
|---|---|---|
| 10 | 0.2 | 5% |
| 25 | 0.5 | 13% |
| 50 | 1.1 | 24% |

- **Real maps will be busier (inference).** A mapped chain is where people are. Only 241 to 279 wormhole systems a day had any kill, averaging 5.3 each. If *every* system on the map were one of those, 10 systems would see about 2 per hour and 50 about 11. The likely range is **0.2 to 2 per hour for 10 systems and 1 to 11 for 50**.
- **Bursts matter more than the mean.** One wormhole system had 164 kills in one hour. A warning per kill would flood.
- **Known-space exits** add little unless they're busy. Kills concentrate in a few systems: one had 2,780 of 36,372 over the three days, while the median system with any kill had 3.
- These are three December days. The daily average over the year was about 15% higher than over the last 30 days.

### Cost of reading R2Z2 (inference)

About 14,000 to 20,000 files a day, plus up to 14,400 polls that end in 404 (one per 6 s). Killmails averaged 2.6 KB uncompressed, so roughly 40 to 50 MB a day before compression. About 1 file in 10 is a wormhole kill. There's no way to download only those.

## 5. Limits and terms

### R2Z2 (documented)

- **15 requests/s per IP** (D). W adds that violators are banned for 1 hour; the newer D says there's "no guaranteed fixed duration".
- **At least 6 s after a 404**, more after repeated ones.
- Excessive 404s or repeated polling of `sequence.json` can block the IP for all of `r2z2.zkillboard.com`. Cached answers count. Check the pointer "no more often than once every few minutes".
- Blocked: HTTP 429 with `error: "temporarily_blocked"`. Stop everything, honour `Retry-After`. On `403 ACCESS DENIED`, stop and report.
- Limits "may be adjusted without notice". They're **per IP**, so members behind one address share them.

### User-Agent (documented)

- **Enforced:** non-empty. A blank one gets 403 (W).
- **Asked for:** "a descriptive `User-Agent` identifying the application and a maintainer contact or project URL" (A, L; D says "maintainer or project URL"). A project URL is enough, so no personal contact is needed.
- ESI's Best Practices wants one or more of: e-mail, app name with version, source URL, Discord name, character.

### Reuse, passing on, attribution

- `legal.md` asks for responsible use and bans service disruption, "API abuse" and scraping around the API. **Nothing restricts passing killmails on**, and nothing grants it explicitly. The FAQ treats onward copies as normal: "Once a killmail is public, other services can save a copy through the R2Z2 live feed."
- **No attribution demand found** in D, A, `legal.md`, `about.md` or `faq.md`. The closest is L: "Include relevant zKillboard links so users can view the results themselves." The link is `https://zkillboard.com/kill/{killmail_id}/`.
- The AGPLv3 licence covers zKillboard's code. Applying it to the data would be a misreading **(inference)**.
- The killmail data is CCP's (`legal.md`), under the Developer License Agreement: it allows an application to "use, display, and distribute the Game Data", non-commercially, with CCP's notice kept. It also bars using an application "as a means of tracking Player information or Player activity without the express knowledge and consent of such Player". Killboards name players openly, but the clause is worth knowing before showing pilots' names. This is a reading, not legal advice.

## 6. Checking a kill someone else sent

### Against ESI

`GET https://esi.evetech.net/killmails/{id}/{hash}` needs **no login (documented, sample)**:

| Request | Result (sample) |
|---|---|
| Right ID and hash | 200 with the whole killmail; `expires` 30 days later |
| Right ID, wrong hash | 422 `{"error":"Invalid killmail_id and/or killmail_hash"}` |

- **Budget:** 3,600 tokens per 15 minutes, per IP without a login **(documented)**. A 200 costs 2, a 4xx costs 5, a 5xx nothing. That's 1,800 good lookups or 720 bad ones per 15 minutes. At a map's volume it's negligible.
- **Error limit:** the older limit (100 errors a minute, then 420 on every route) is for routes without token limits. This route has token limits, and the 422 returned token headers and no error-limit ones **(documented, sample)**.
- **Caching:** the OpenAPI entry gives it a 30-day TTL, so check once per kill and keep the result.
- **Privacy (inference):** each lookup tells CCP which kills the client cares about. Checking only kills on the map says something about the map, unlike R2Z2.
- It proves the kill is real and gives its true time and system. It says nothing about zKillboard's fields (value, `solo`, `npc`); `npc` and `solo` can be recomputed from the ESI body.

### Offline, from the hash

The formula is in zKillboard's own code (`scratch/hashfix.php`, `mer/load_mer_dump.php`):

```
sha1( victim character ID or "None"
    + final-blow character ID or "None"
    + victim ship type ID
    + kill time as a Windows FILETIME (unix seconds × 10,000,000 + 116444736000000000) )
```

Joined as decimal text. I recomputed all 41,402 killmails: **every one matched (sample)**. CCP doesn't document it, so it could change.

An offline check only shows that victim, final blow, ship and time agree with the hash:

- **It doesn't prove the kill happened.** There's no secret in it, so anyone can invent a kill and compute its hash.
- **It doesn't cover the system**, the killmail ID, the other attackers, the items or the value. Moving a real kill to another system passes, and the system is what a "nearby" warning depends on.

So the offline check catches corruption, not lies. Only ESI, or fetching the same R2Z2 sequence, settles it. A sender who includes `sequence_id` lets a receiver check against R2Z2 with one request for as long as the file exists **(inference)**.

## 7. ESI `universe/system_kills`

- "Get the number of ship, pod and NPC kills per solar system within the last hour ending at the timestamp of the Last-Modified header, **excluding wormhole space**. Only systems with kills will be listed" **(documented)**. The sample had 2,696 systems, none with a `31xxxxxx` ID.
- Cached for 3,600 s **(documented)**. No login.
- Counts only (`ship_kills`, `pod_kills`, `npc_kills`): no time, ID or victim. `npc_kills` counts **NPCs killed**, a sign of ratting, not player losses **(inference from the values, up to 1,414 in one system)**.
- One unfiltered request covers everything, so it reveals nothing about the map.

It can't stand in for zKillboard in J-space. It could complement it on known-space exits, because it's CCP's own count and includes kills zKillboard never receives **(inference)**.

## What this changes for #382

1. **RedisQ is gone; R2Z2 replaces it.** It's plain HTTP polling, not a push stream.
2. **"Live" means minutes, with holes.** Some kills come hours late, some never, and zKillboard suggests delays to wormhole groups. The warning should be worded and aged accordingly.
3. **Sharing is easier than the draft assumes.** Position is one integer valid for everyone for at least 24 hours, so a takeover can resume without loss if the last sequence is shared.
4. **Sharing saves less for zKillboard than assumed (inference).** The files are static and served by Cloudflare. It does save each member some 14,000 to 20,000 downloads a day, and helps members behind one IP.
5. **The hash is not proof.** A receiver who wants certainty must ask ESI or R2Z2.
6. **The app needs a User-Agent with a project URL or contact** to follow zKillboard's rules.

## Not established

- Real R2Z2 latency (`uploaded_at` minus kill time), and the live files' exact fields.
- How many kills never reach zKillboard, and how many are posted with a delay, especially in wormhole space. ESI publishes no wormhole count to compare with.
- The 404 and pointer-polling thresholds that trigger a block (deliberately not published).
- Kill rates on real mapped chains; §4 brackets them from random and active systems.

## Samples

All on 2026-12-24 between about 09:13 and 09:30 UTC, User-Agent `research-sample/1.0`:

- zKillboard: `r2z2…/ephemeral/sequence.json`, `r2z2…/history/totals.json` and `zkillboard.com/api/docs/`, once each.
- RedisQ: one attempt at each of the two hosts; neither resolved.
- ESI: `/universe/system_kills/`, `/universe/systems/`, `/meta/openapi.json`, and killmail 138006538 (the example in D) with the right hash and with a wrong one.
- EVE Ref: three daily archives and three docs pages. CCP: the licence page.
