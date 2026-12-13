# An EOL report sets how long a wormhole has left, in place of the estimate

An EOL report sets a wormhole's remaining lifetime: its stage's four hours or one hour from the report time. It replaces the estimate from first seen plus the hole type's lifetime, rather than capping it. A hole first seen 22 hours into a 24-hour lifetime has 2 hours left, and an EOL 4h report gives it 4 hours. A report also wins when the hole type is set or changed after it, and it brings back a hole whose estimate says it has expired: the member saw it alive, so the estimate was wrong. This is what a reported state taking precedence over an estimate means. Undoing the report puts the wormhole back on its estimate. See [EOL is tracked as separate state instead of following the wormhole's remaining lifetime](https://github.com/arrglarks/polarized/issues/178).

## Considered options

- **Expiry as the earlier of the estimate and the report**, which is what we had before. A report could only shorten a hole's life, so pressing EOL 4h on a hole the estimate gave 2 hours did nothing. The panel then showed EOL as a flag apart from how long the hole had left.
- **Storing an expiry timestamp** in place of the report. It would allow free-form lifetimes later, but it would change the report format a second time (see ADR 0012) and drop the stage the member actually saw.

## Consequences

- The stored report is unchanged, so are the rules in ADR 0012: one report, latest report time wins, carried onto a connection when a signature is claimed.
- Clearing EOL becomes **Undo EOL**: it removes the report, and a report made concurrently with the undo survives it.
- The panel shows only the lifetime in force, not the estimate a report overrode.
