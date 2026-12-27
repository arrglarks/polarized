# A connection is identified by its system pair, plus the signature it was created from

Two systems can be joined by more than one connection, so the system pair alone can't identify one. Two holes between the same systems can only be told apart by their signatures; a jump can't say which hole it went through. So a connection mapped from a jump keeps the **bare pair** as its ID (`low:high`, at most one per pair), and a connection created from a signature (an unknown system resolved by a jump or named by hand) gets the **pair plus that signature's key** (`low:high@<system>/<sig ID>`). Two members acting on the same knowledge still write the same keys, so their edits merge into one connection, as before. The signature in the ID is the one the connection was created from; signatures claimed later are ordinary fields, so an ID never changes. Existing maps hold only bare pairs and need no migration. See [Decide: how a connection is identified when two wormholes join the same two systems](https://github.com/arrglarks/polarized/issues/75).

## Considered options

- **A per-pair counter** (`low:high#2`): two members adding a second hole concurrently both pick `#2`, merging two different holes.
- **A random ID per connection**: every fleet member whose character takes the same jump would add their own copy.

## Consequences

- **Switching the founding signature** in the Connection panel, or in the wormhole's opened row in the System panel, for when a jump claimed the wrong one ([#397](https://github.com/arrglarks/polarized/issues/397)), can't change the ID, so it replaces the connection: the old one (and its merged twin) is marked removed and gives up its claims, and one founded on the right signature takes its place, in one edit. Hole type, size, EOL, mass and first seen come from the new signature, and none is kept from the old connection, where the wrong signature put them. The far end's signature moves along, with the hole type seen on it. Switched to none, it becomes the pair's bare connection, first seen at the switch; a bare connection already shown apart is another hole and stays as it is. Nothing beyond the connection is removed, so there is no question, only an undo, which works as for a re-point (ADR 0011). Edits made to the old connection without seeing the switch stay hidden behind its mark.

- Members who knew different things when a hole was mapped can produce a bare and a signature-keyed connection for the same hole. On read, a pair's bare connection and its **only** signature-keyed connection are shown as one (earliest first seen, reports from either), unless they have different signatures claimed on the same side. This is a view rule, never written into the document. A real second hole that was jump-mapped without signatures is briefly shown merged, and separates as soon as its own signature is claimed.
- A jump between systems that are already connected resolves no unknown system; claiming or naming by hand covers a real second hole.
