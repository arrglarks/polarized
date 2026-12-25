# A character's jumps come from its Local chat log or from ESI, never both

The EVE client writes each system a character arrives in to its Local chat log within about a second, J-space included. ESI takes several seconds, and jumps are lost while it is down or rate-limited. So each character has one **jump source**. While its Local chat log works, that log alone reports its jumps, and ESI only checks it. When the log can't be read, misses a jump, flaps between systems or is contradicted by ESI, ESI becomes the source and works as it did before logs were read, until the log proves itself again. See [Decide: how the logs and ESI combine into one stream of jumps](https://github.com/arrglarks/polarized/issues/530), which holds the exact rules.

- **ESI stays a complete fallback.** CCP approves no third-party tool. It tolerates programs that read chat logs, but it could change that, or delay the logs, at any time ([#527](https://github.com/arrglarks/polarized/issues/527)). Many characters also have no log on this computer. So nothing may work only with logs.
- **A jump that may be a respawn is held.** A log line says where a character is, not how it got there, and nothing in the logs marks a pod death ([#525](https://github.com/arrglarks/polarized/issues/525)). A clone can't wake up in J-space except in Thera, so jumps to anywhere else in J-space are mapped at once. Those into known space or Thera wait for ESI to rule out a respawn, for at most 30 s if it is silent ([#529](https://github.com/arrglarks/polarized/issues/529)).
- **A mapped jump is never taken back.** Other members may already have it, and may have built on it.
- **The gamelog isn't read.** It records stargate jumps and clone jumps, but neither wormhole jumps nor pod deaths. It would help only while ESI is silent, and knowing that the character was last docked already covers clone jumps then.

## Considered options

- **Take jumps from both and match up the duplicates:** a quick A→B→A is ambiguous, and every late ESI answer would have to be explained away.
- **Map every logged change at once, and take back the respawns:** each pod death would draw a false connection on every member's map, and might resolve the wrong unknown system. Undoing that would have to cope with other members' edits.
- **Hold every logged jump until ESI confirms it:** gives up the speed the logs are read for, and stops mapping while ESI is down.

## Consequences

- Jumps into known space or Thera reach the map about as late as they did with ESI alone.
- The first jump a log misses is mapped about 10 s later than ESI alone would have, as the log gets that long to name it.
- While ESI is silent, a pod death can be mapped as a jump, and jumps made while the log isn't the source are lost. A false connection has to be removed by hand.
