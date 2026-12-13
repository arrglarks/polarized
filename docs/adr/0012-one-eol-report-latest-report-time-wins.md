# One EOL report per wormhole, and the latest report time wins

How a report affects expiry is in ADR 0013: it sets the remaining lifetime rather than capping the estimate.

The game shows two end-of-life stages, EOL 4h and EOL 1h, and a member can report either. A connection or signature holds **one EOL report**, which carries its stage. A newer report replaces it, whatever the stages: a member who reports EOL 4h over an EOL 1h report puts the hole back at EOL 4h. That is how a mistaken report is corrected without clearing it first. The report is the one with the **latest report time**, even when members reported without seeing each other's edits. Automerge would settle such a conflict by actor ID, so an older report could win. The same rule applies when a claim carries a signature's report onto a connection: the more recent of the two is kept. See [Report EOL 1h on a connection or a signature](https://github.com/arrglarks/polarized/issues/137).

## Considered options

- **A separate report per stage**, with expiry taken from the earlier of the two. An EOL 1h report would then survive a later EOL 4h report, but there would be no way to take EOL 1h back short of clearing both. Two reports that disagree would also leave members to work out which one to believe.
- **Automerge's last-writer-wins on the field.** It is simpler, but between concurrent reports it picks by actor ID rather than by when the hole was seen, so the map could show a stage nobody saw last.

## Consequences

- The stage is encoded in the report, so the report format changed. Members don't support older versions: an EOL report written in the old format reads as no report.
- Clearing EOL (now **Undo EOL**, ADR 0013) clears the report, whichever stage it is. A report made concurrently with the clear survives it, as before.
