# Non-wormhole EVE-Scout signatures

The EVE-Scout import takes only wormholes. It doesn't import signatures of any other signature kind (data, relic, gas, combat or ore).

## Why this is out of scope

EVE-Scout only provides data about wormholes, so there is nothing else to import. Its OpenAPI spec (v2.1.55) does allow other values for `signature_type`, but the live feed (`GET /v2/public/signatures`) listed only `wormhole` entries both times it was checked on 2026-12-22.

What happens if one turns up anyway: an entry without the wormhole fields (`wh_type`, `in_system_id`, `in_signature`) is skipped as malformed and logged. The rest of the feed imports as usual.

Revisit this if EVE-Scout starts publishing other signature kinds. A real entry would show which fields they carry, and #415 lists the design questions to settle first.

## Prior requests

- #415: "Import every kind of EVE-Scout signature, not just wormholes"
