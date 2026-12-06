# One onion service per map, not one per installation

An installation can belong to several maps (a corp map, an alliance map, a personal one). We give each map its **own onion service**, so the installation has a different `.onion` address in every map. With one shared address, a spy who sits in two of your maps would see the same address in both, and so learn that both members are the same installation and, through the characters, link your alts. Separate services keep maps unlinkable by address. All of them run in **one Arti client** (one bootstrap, one state directory), each under a random nickname stored locally per map, and each map's outgoing connections use their own isolation token so no circuit is shared between maps.

## Considered options

- **One onion service per installation:** cheapest, but links every map an installation is in. Rejected for the reason above.
- **One Arti client per map:** one bootstrap (up to ~30 s) and one set of guards per map, more memory, and no privacy gain any peer can observe. Rejected.

## Consequences

- The cost is resources, not money: per extra map, a few idle introduction circuits, a descriptor of a few kilobytes published every hour or two, a little memory and one more key folder. Each service publishes its descriptor after bootstrap, in parallel; that delay still needs measuring.
- "Member" now means one installation's place in one map (see `GLOSSARY.md`). An installation in three maps is three members.
- Invites carry per-map onion addresses. On revocation (M3+), the remaining members can take new addresses for the new map, so a kicked member doesn't know where to dial.
- Restricted discovery, once stable, applies per map, which matches its per-service client keys and its 160-client cap.
- Residual risk, accepted: someone in two of your maps can still correlate when both addresses come online and go offline together. Switching one character on in two maps also links them; the app warns once when you do that.
