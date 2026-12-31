# What depends on today's removal rule

Research for [#735](https://github.com/arrglarks/polarized/issues/735), on the map [#734](https://github.com/arrglarks/polarized/issues/734). Facts about the code at `928019f`; it recommends no rule. All line numbers are of that commit.

**How each claim is known.** Everything is from reading the code and its tests, unless it says **ran**: those are throwaway checks, not committed. **Inferred** marks what I conclude about the new rule, which no code does yet.

Terms are the glossary's. In addition, "mark" is a `removed_at` time, "holds" is what #734 settled for homes, pinned systems and online characters, and a "hidden chain" is one that nothing holds, without marks on it.

## Summary

File names are short here; [the paths](#abbreviations) are below.

1. **Two separate things say what shows today.** `is_shown` (cascade.rs:722-730) looks at marks only and is what nearly all of `core` asks. `drawn`/`on_view` (map_view.rs:951-961) is what the view, kills and destinations ask, and is the only place where presence counts. A hidden chain has no marks, so for `is_shown` it is still on the map.
2. **Marking only the connection hides nothing beyond it.** `kept_by_map` (map_view.rs:975-990) keeps every unmarked system that has a connection, even a removed one. Ran: with one marked connection in Home–A–B–C, all four systems stay on the view, A–B–C as a detached chain. So the hiding has to come from a change to that rule. That change also hides every detached chain and island that shows today.
3. **Most of `core` can keep judging from the map alone.** Both ends of an unremoved connection are always in the same chain, so claims, conflicting claims, merged holes and unknown systems in a hidden chain only concern systems that are hidden with it (inferred). This needs a hold to pass over collapsed connections too. Today reach from a home doesn't (cascade.rs:137).
4. **Some places would let a hidden chain show through** if they keep judging from the map alone: routes (ran: a route goes through one), a jump over a pair that a hidden chain still has connected (ran: the old connection counts, with its old first seen, and nothing is written), and the list of connections in the view, which isn't filtered by what is drawn (map_view.rs:103-111).
5. **Presence must stay out of what is written.** Members know different online characters. If the shown state depended on presence, two members making the same edit could delete different signatures, map the same jump differently, or import different EVE-Scout entries. The list is [below](#writes-that-depend-on-what-is-shown). Today presence decides one write only: whether an edit also adds the system it is made in.
6. **"Is its system on the map" is circular for a held jump.** The app decides where a character is by asking whether the new system is drawn without any presence (presence.rs:366-368). For a chain that only characters hold, the answer to that would be no.
7. **A character counts for up to 10 minutes after its member has gone silent**, and at app start with no peer connected no other member's character is known. So chains held by others are hidden until a peer connects.
8. **Mixed versions can be kept apart, but only by a new protocol version.** Members of different protocol generations refuse each other. Without a new generation, an older app syncs, shows every hidden chain as a detached one, and can still mark whole chains, also by itself when it retires imports. Marks don't go away when something holds the chain.
9. **Working out what is held is cheap; building the view again isn't.** Ran: the walk takes 0.05 ms for 300 systems and 0.12 ms for 500. Building the view, as today after every edit, takes 0.4 s and 1.7 s on the same made-up maps. Each chain that shows or hides because of presence would add such a rebuild.

### Abbreviations

| Short | File |
| --- | --- |
| cascade.rs, unknown.rs, hole.rs, jumps.rs, routes.rs, document.rs, core/eve_scout.rs | `crates/core/src/` |
| map_view.rs | `crates/app/src/map_view.rs` |
| shell/… | `crates/app/src/shell/` |
| presence.rs | `crates/app/src/shell/presence.rs` |
| runtime/presence.rs, member.rs, network.rs, idle.rs | `crates/runtime/src/` |
| poll.rs | `crates/esi/src/poll.rs` |
| UI files (`.ts`) | `crates/app/ui/src/lib/` |

## How the parts fit today

- **Marks.** `MapDocument::remove` (document.rs:1175-1231) marks each system and connection of a `Removal` and deletes its signatures. Adding a system again clears its mark (document.rs:889-894). Adding a removed connection again starts it afresh, while one that isn't marked is left as it is (document.rs:976-991).
- **What a cascade removal takes.** `cascade_removal_from` (cascade.rs:117-185) walks from the homes over open connections (137), then takes everything reached from the ends that isn't anchored or pinned (146-153), and each connection with an end among those (155-162). When no end reaches a home, a member must choose which to keep (138-145).
- **What imports take.** `retirement_cascade` (cascade.rs:192-216) is the same, but with no home reached it takes only the import and the ends it leaves bare.
- **What is on view.** A home always; an unmarked system if it is pinned or has any connection, removed ones included (map_view.rs:975-990); and any J-space system with an online character in it (966-968).

## Readers by feature

"Map alone" answers whether the reader could keep judging from the map alone. Everything in the last two columns is inferred, unless it says ran.

### Signatures, claims, unknown systems

| Reader | Uses | Map alone? | What goes wrong otherwise |
| --- | --- | --- | --- |
| `holds_claim`, `is_claimed` (unknown.rs:17-41) | `is_shown` | Yes | With presence, a signature would turn into an unknown system and back as characters log in and out, and only for some members. `claim_signature` (document.rs:2738) would refuse for one member and not for another. |
| `stores_claim`, `hidden_at` (unknown.rs:49-72) | the earliest mark | Yes, but see right | A signature added after its connection was *marked* is a new sighting. A chain hidden without a mark has no such time, so a signature deleted and pasted again there is still claimed by its old connection. |
| `claimants`, `is_conflicting` (unknown.rs:79-97) | `is_shown` | Yes | Both claimants of a conflict end in the signature's system, so they are in one chain. |
| `unknown_systems` (unknown.rs:101-107) | `is_claimed` | Yes | The view leaves out those whose system isn't drawn (map_view.rs:116-119). |
| `jump_candidates`, `end_candidates`, `claim_suggestions` (unknown.rs:117, 148, 180) | `unknown_systems` | Yes | They look in the system jumped from or named only. |
| `Cascade::removing_connection` (cascade.rs:684-705) | which ends survive | Open question | It deletes the claimed signatures *in the ends that survive* and keeps the others with their systems. If only the connection goes, both ends survive and both signatures are deleted. If "survives" means "still held", the answer depends on presence, and it is a write. |
| `signature_cascade`, `removing_signature` (cascade.rs:262, 711-717) | cascade | Yes | Deletes only the one signature, whatever else goes. |

### Merged holes

`merged_twin`, `shown_as`, `shown_connections`, `open_connections` (hole.rs:19-148) and `hidden_twins` (46-60) ask `is_shown`. **Map alone: yes**, as both entries join the same two systems. `shown_connections` is documented as "every connection the view shows" (112-114), which stops being true for hidden chains.

### Removal, preview and undo

| Reader | Map alone? | Notes |
| --- | --- | --- |
| `cascade_removal*`, `conflict_cascade`, `missing_cascade` (cascade.rs:96-185, 301, 382) | Yes today | Work out the set to mark. Under "only the connection goes" the set is the starting connections. For the separate action that takes a whole chain, they are the closest thing there is, but they stop at homes and pins and choose an end to keep. |
| Paste: `sparing_signatures` (cascade.rs:408-462) | Yes today | Offers "only those taking no systems". If no removal takes a system, the two choices are always the same. If "takes" becomes "hides", the choice depends on presence, and it is evaluated again when written (member.rs:1538-1546). |
| Previews (map_view.rs:168-385; removal.ts:28-82, 106-160; flow.ts:232-258) | Would need presence to say what will *hide* | Today they list what is marked, "keep which end", "stays alone, pinned" and "X is inside Y". The last two contradict the new rule. The preview is worked out again with each view (shell/mod.rs:1118-1126), but the view isn't rebuilt when a character moves within what is shown (shell/mod.rs:447-449). |
| `confirm_removal` (shell/removal.rs:387-392) | No | Clears the selection only if the selected system was *marked*. A system that goes off view without a mark would stay selected. |
| `stands_alone`, Remove system (cascade.rs:735-745, member.rs:1206 ff.) | Yes | It needs a system that isn't a home, pinned or connected. Nothing holds such a system except a character in it, so under the new rule it is off view otherwise. |
| `undo_removal`, `undo_claims_and_additions`, `claimed_since`, `used_since` (document.rs:1675-1882, 3639-3690 ff.) | **Must** stay map-only | They compare `is_shown` now with `is_shown` in an earlier state of the document (1802, 3644). Nobody knows who was online then. |
| `resolve_conflict` (document.rs:1564-1609) | Yes | Takes the founding loser's cascade. |
| `remove_home` (shell/edits.rs:44-64), `unpin_system` (79-96) | No | Each asks whether *that system* left the view. Under the new rule either can hide a whole chain. Unpin has an undo; removing a home has none. |

### Re-points and switched founding signatures

`repoint_cascade` (cascade.rs:343-374) works on a copy of the map in which the target is unmarked and the signature's system counts as a home. `repoint_founding` (document.rs:1251-1387) and `switch_founding` (1412-1549) refuse or skip what isn't `is_shown` (1318-1324, 1422). **Map alone: yes.** A re-point onto a system in a hidden chain joins the two, so all of that chain shows.

### Jumps and "Leads to"

- **`map_jump`** (document.rs:2688-2724): if an `is_shown` connection joins the two systems, the jump went through it and nothing is written. **Map alone: possible, but it changes behaviour.** Ran: with A–B in a cut-off chain without marks, a jump from A to B gives `was_connected: true`. With today's marks it gives a new hole, first seen at the jump. So a jump much later over a pair that a hidden chain still has connected would be taken as the old, expired connection. With presence instead, two members' apps could write different things for one jump, against the promise in 2685-2687.
- **Gate jumps aren't mapped** (member.rs:1160-1162). A character that leaves its chain by stargate to a system that isn't on the map no longer holds it, and holds it again on the way back.
- **"Leads to"**: `lead_to` (document.rs:2586-2670), `name_unknown_system` (2046-2086) and Connect (member.rs:1127-1140) add the target and a connection. If the target is in a hidden chain, all of it shows from then on. That is the effect ADR 0011 gave as a reason against working it out on read. The quick list of targets (map_view.rs:857-882) holds neighbours in the same chain only.
- **After a jump** the app reads the map again at once only if something was written (shell/jump_sources.rs:191-193). A jump through a connection the map already has writes nothing, so it relies on the presence push to show the chain.

### Held jumps, "on the map"

`held_off` (shell/jump_sources.rs:213-218) shows a character in its old system until the new one is on the map. `is_on_map` (presence.rs:366-368) decides that with `drawn` and *no* presence, because "the character that made it must not be what puts its new system on the map". `heard_on` (242-248) feeds everything that asks where a character is, `present` included. So who holds a chain would depend on what is drawn, and the other way round. Judged without presence, no system in a chain that only characters hold is "on the map", not even one next to the character. Judged from marks alone, a system in a hidden chain is. Waiting scans ask the same function (shell/waiting_scans.rs:161).

### Routes, destinations, jumps away, kills

| Reader | Uses | Map alone? | What goes wrong otherwise |
| --- | --- | --- | --- |
| `Routes::find` (routes.rs:214-269) | `shown_connections` plus stargates | It works, but goes through hidden chains | Ran: from a K-space system next to C, a route to B goes by gate to C and through B–C, both cut off from every home. Known-expired connections are never used (routes.rs:395-398). |
| Destinations topic (shell/destinations.rs:357, 361) | `drawn` for "on the map", `Routes::find` for the way | Uses both already | A route could name connections that aren't on view. |
| `jumps_from` (jumps.rs:15-38) | `is_shown` | Yes | It starts at an online character, so it stays in a held chain, if that character counts as holding. |
| Kill warnings (shell/kills.rs:222-241) | `jumps_from`, then `on_view` | Uses both already | Follows `on_view`. |
| Kills on cards (shell/kills.rs:178-193) | `drawn` | Uses presence already | Every kill is held, wherever it happened, so a chain that comes back has its recent kills. |

Kills and destinations are already worked out again when peers' presence changes (shell/changes.rs:275-281).

### Pastes, scans and edits

- A paste is refused if its system isn't `on_view` (shell/paste.rs:246). `apply_scan` itself only asks that the document has the system (member.rs:1722-1724).
- `select_system` takes any system in the document, marked or hidden (shell/paste.rs:25-30).
- `editing_in` (presence.rs:201-209) adds or restores a system when a character gives its card. `gives_card` covers J-space only (map_view.rs:966-968).
- Pinning a system in a hidden chain needs no new code to bring it back, since a pin holds (member.rs:1184-1190). It clears a mark on that system, but not on its connections or on what lies beyond.

### EVE-Scout imports

| Reader | Map alone? | Notes |
| --- | --- | --- |
| `plan_import` (core/eve_scout.rs:404-498) | **Must** be the same for all | An entry is imported if its hub or far system is reached from a home (`reached_from_homes`, 421, 435; cascade.rs:224-239). Pins and islands don't count, by test (`entries_touching_only_pins_islands_collapsed_or_removed_systems_are_left_out`). If characters counted, members would import different sets. |
| `decide` (612-686) | Yes | A shown import is updated or re-pointed whether or not it touches a home (635-651), so EVE-Scout's changes go on being written in a hidden chain. |
| `bring_back` (693-703) | Yes | Tells an import removed directly from one taken along. If only the connection is marked, none is taken along any more. Maps have old ones. |
| `signatures_left_by_retirement` (538-566) | Yes | Deletes import signatures only in systems without a mark. With the far system unmarked, its signature is deleted too. |
| `plan_retirement` (940-980), `write_retirements` (document.rs:2208-2237) | **Must** be the same for all | Every app retires expired imports of every map, on launch and every minute (shell/eve_scout.rs:58-70, 151-155), at the expiry time so that all write the same. It judges `is_shown`, so it would go on in hidden chains. |

So a hidden chain with imports in it doesn't stay as it was left: its expired imports are removed, by any member's app.

### View, folding, layouts, selection

- **`drawn`** is the one place to filter by, but the view's connections come from `shown_connections` unfiltered (map_view.rs:103, 111), and `mark_imports` (451) and `dead_ends` (476-492) use the same list. Today that is right, as each end of a shown connection is drawn. The tree and the web both drop lines without both cards (layout.ts:93-95, web/cards.ts:77).
- **When presence changes the view.** The view is rebuilt only if `is_outdated` says so (presence.rs:401-406). That compares single cards that exist only because of a character (map_view.rs:153-162), J-space ones and folded dead ends. It knows nothing of chains or of K-space.
- **Folding.** Rust lists each hub's dead ends, minus those with an online character in them (map_view.rs:497-520), and the UI hides them (folding.ts:19-34). It follows `drawn`.
- **Tree.** Worked out from the shown systems, homes and connections alone, so that members see the same picture (layout.ts:1-25; ADR 0023). Homes' chains come first, then all others (134-161) one below the other. A chain that shows or hides moves every chain after it. Two members who know different characters would see different trees.
- **Web.** A chain that goes and comes back while the app runs gets its cards' places back (web/memory.ts:13-21, 102-108). What has gone isn't saved (savedPicture.ts:15-24). So a chain that was hidden when the app closed is placed as new. At each start without peers, others' chains are missing from the first picture.
- **Selection.** `selected` keeps a picked system that isn't drawn; the view only leaves it out (map_view.rs:112-114). When its chain comes back it is selected again. A paste meanwhile is refused as not on the map.

### The headless member

It never edits: its requests are join, leave, list, invite, switch, characters, log out and add character (`crates/headless/src/command.rs:40-66`), and nothing in `crates/headless/src` reads marks, `is_shown` or imports. It retires nothing. It never calls `set_presence` (only the app does, presence.rs:58), so none of its characters hold a chain. It does pass on others' online lists, as every member does ([ADR 0022](../adr/0022-members-pass-an-online-list-on-and-connect-to-about-ten-others.md)). So with one running, a member who starts up learns of the characters it knows as soon as it connects.

## Writes that depend on what is shown

Two members with the same map but different known characters write the same today, with one exception. If these judged by who holds a chain, they would not:

| Write | Where | What would differ |
| --- | --- | --- |
| Remove a connection | cascade.rs:684-705 | which ends' signatures are deleted |
| Paste, "only those taking no systems" | cascade.rs:408-462 | which signatures are deleted |
| Map a jump | document.rs:2697-2719 | nothing, or a new hole; which signature is claimed |
| Import | core/eve_scout.rs:421-435 | which entries are added |
| Retire an import | document.rs:2218-2231 | which import is retired; which signatures are deleted |
| Claim a signature, "Leads to" | document.rs:2738, 2586-2670 | refused or done |
| Remove system | cascade.rs:735-745 | refused or done |
| Choose the end to keep | cascade.rs:138-145 | asked or not |

The exception today is `editing_in` (presence.rs:201-209): the same edit adds or restores the system only for a member who knows of a character in it.

**Why members know different characters:**

- A location hidden in presence shown counts only on its own installation (runtime/presence.rs:88-105). That is as #734 settled.
- In a gated map each member checks characters itself (`passing`, `admits`; runtime/presence.rs:211-217, 614-624).
- The online list has limits: 250 members beyond the known and connected ones, 50 of them from one peer, and 1 report a second (runtime/presence.rs:22-41).
- A member reached by nobody, or only for a moment, isn't known.
- An own character whose login has expired still counts on its own installation (`presence_characters`, presence.rs:103-130), while peers aren't told of it (`current_presence`, 376-386).

## When presence changes, and what the view does

`present` (presence.rs:424-430) counts every online character with a known system, **stale or not**. By test, a stale character keeps counting (`a_stale_character_still_keeps_its_dead_end_out_of_the_group`).

| Event | When others' apps know | Effect on the view today |
| --- | --- | --- |
| Login | ESI says who is online with a cache of 60 s, asked each 60 s (poll.rs:203). Then within about 1 s per hop. | A card in J-space, within 1 s |
| Logout | The same: up to about 60 s late, plus the hop | The card goes at once |
| Online check fails | Never: the last answer counts "however long that lasts" (poll.rs:135-136, 931-933) | Card stays |
| Jump | Asked every 5 s in space, 15 s docked (poll.rs:196-199), or read at once from the Local chat log | Card moves |
| App quits, map left | Goodbye, at most 1 s (network.rs:62): gone at once (runtime/presence.rs:295-302) | Card goes at once |
| Crash, power or network loss | Stale when the connection drops, at the latest after 150 s of silence (idle.rs:15, runtime/presence.rs:203-205, 314-328) | None: a stale character still counts |
| … and then | Forgotten 600 s after its last report (runtime/presence.rs:35, 525-529). Reports repeat each 60 s (29), so 9 to 10 minutes after the crash | Card goes |
| This app loses its network | The same for every peer: all stale within 150 s, all forgotten within 10 minutes | All others' cards go |
| This computer slept | The time counts, noticed within 10 s (network.rs:65-67, runtime/presence.rs:533-546) | After 10 minutes asleep, all others' cards go until peers connect again |
| App start, no peer connected | Nothing heard: the book starts empty and nothing is on disk (runtime/presence.rs:225-240, 4) | Only own characters count, and those only once ESI has answered |
| Peer connects | Its online list comes first, before any map change (`a_new_peer_gets_presence_before_any_sync_message`) | Cards appear |

A lost peer is dialed again after 60 s at first (network.rs:51), then ever less often, up to 15 minutes (`crates/runtime/src/connections.rs:48`). Presence is pushed at most once a second (shell/mod.rs:169).

Under the new rule each of these would show or hide whole chains rather than one card (inferred).

## Mixed versions

**How they are handled today.** The document has no version or feature marker. The version is in the handshake: each change to what peers send raises the protocol version by a generation, and members of different generations refuse each other (`crates/net/src/handshake.rs:76-92`; now 10 to 12, the 4th generation). The app then says which side has to update (member.rs:175-183). Two ways have been taken:

- **A new generation**, for kills and the online list: "Members on older versions can't sync with those on newer ones until they update" ([ADR 0019](../adr/0019-members-pass-kills-on-in-short-lived-peer-messages.md), [ADR 0022](../adr/0022-members-pass-an-online-list-on-and-connect-to-about-ten-others.md)).
- **No new generation**, where old apps can live with it: signed homes, with a copy for old clients ([ADR 0018](../adr/0018-gated-maps-admit-characters-through-an-acl-signed-by-the-owner-and-managers.md)), and the end-of-life report, which an old app writes in a format that reads as no report ([ADR 0012](../adr/0012-one-eol-report-latest-report-time-wins.md)).

So far a new generation came with new messages. The new rule needs none (inferred).

**If they do sync** (inferred from the code above):

- *An older app on a map edited under the new rule* sees one marked connection. Everything beyond stays on its view as a detached chain, for good. Its member may well remove that chain. In there no home is reached, so its app asks which end to keep.
- *An older app writes marks.* A cascade removal marks everything beyond. So does its automatic retirement, with nobody asking: when the import that joins a chain to a home expires, whichever app sees it first writes, and an old one marks all that lies beyond it (cascade.rs:192-196).
- *A newer app after that* finds marked systems. A mark means removed, so nothing that holds the chain brings it back, only adding each system again. Connections stay marked, and added again they are new holes.
- *A newer app can't tell* a system marked as "beyond" from one a member removed on purpose. There is no record of the author or of the removal, except on imports (`source_dismissed_at`, core/eve_scout.rs:697).

**A new generation doesn't cover everything.** An older app that made changes offline brings its marks when it updates. And every map in use already has marks from past cascade removals, which the settled rule doesn't mention, and detached chains that show today and would be hidden from the first start.

## Cost

Ran: a throwaway test in map_view.rs, in a release build on an Apple M1 Max. The maps are made up: 10 chains, 8 signatures per system, 3 of them wormholes, 30 online characters over all chains. "Held" is a walk from the homes, pins and characters over all unremoved connections, written for the test. The others are today's functions. Median of 11 runs.

| Systems, connections, signatures | Held | `reached_from_homes` | `drawn` today | Read the document | Build the view |
| --- | --- | --- | --- | --- | --- |
| 50, 40, 400 | 0.006 ms | 0.006 ms | 0.004 ms | 0.6 ms | 9 ms |
| 300, 293, 2,400 | 0.055 ms | 0.039 ms | 0.064 ms | 3.6 ms | 392 ms |
| 300, 293, 2,400, nothing claimed | 0.051 ms | 0.034 ms | 0.064 ms | 3.5 ms | 489 ms |
| 500, 494, 4,000 | 0.116 ms | 0.072 ms | 0.167 ms | 6.1 ms | 1,660 ms |

A real map with fewer signatures per system would build faster; I measured none.

- The walk needs only the map as last read, which the app keeps, and the systems with characters in them. So it can run on each presence change without being noticed.
- `present` is worked out on each presence change already, at most once a second (presence.rs:390-420). Comparing the held chains there would add the walk.
- Only when a chain shows or hides must the view be built again. That reads the whole document (shell/mod.rs:1088) and builds every card. The latter grows with about the square of the map, or worse: for each signature, `is_claimed`, `far_end` and `conflict` look through every connection (map_view.rs:59-98, unknown.rs:17-22), and `drawn` looks through every connection for each system (map_view.rs:980-985).
- That cost is there today for any edit. The new rule would add rebuilds, when characters enter or leave chains that nothing else holds.

## Tests that pin today's rule

- `crates/core/tests/it/cascade.rs`: all of it, such as `it_takes_everything_beyond_the_connection_that_no_home_reaches`, `a_pin_survives_but_anchors_nothing_beyond_it`, `with_no_home_reached_the_kept_end_is_the_anchor`.
- `crates/core/tests/it/`: `repoint.rs` (`re_pointing_takes_what_lay_beyond_the_old_system`), `conflict.rs`, `hidden_claim.rs`, `eve_scout_retirement.rs` (`what_members_mapped_beyond_an_import_goes_with_it_unless_a_home_reaches_it`), `eve_scout_readd.rs`, `eve_scout_late_removal.rs`, `eve_scout_switch.rs`, `switch_founding.rs`.
- `crates/runtime/tests/it/cascade_removal.rs`.
- `crates/app/tests/it/`: `cascade_removal.rs`, `paste_removal.rs`, `removal_choice.rs`, `remove_system.rs`, `undo_removal.rs`, `unpin_undo.rs`, `peer_removes_selected.rs`, `repoint_founding.rs`, `conflicting_claims.rs`; and on presence `occupied_systems.rs` (`a_character_in_k_space_gives_no_card`), `dead_end_presence.rs`, `held_jumps.rs`.
- map_view.rs:1162-1292, unit tests of `drawn`: islands, homes that always show, cards from characters.
- UI unit tests of `removal.ts`, `flow.ts` and `layout.ts`, and `e2e/tests/removal-question.test.js`, `remove-system.test.js`, `occupied-system.test.js`, `held-card.test.js`.

`cascade.rs` and `drawn` are both plain functions of the map (and a set of systems), tested without an app.

## Where this differs from the Notes in #734

- **"A pinned system survives, but alone."** Two pinned systems next to each other keep the connection between them (cascade.rs:155-162, test `a_pin_that_keeps_a_connection_is_not_alone`).
- **"Nothing comes back on login."** One card does: a removed J-space system shows again when a character logs in there (map_view.rs:966-968). The chain doesn't.
- **"One rule for every chain"** changes more than what a deletion cuts off. Detached chains, such as those a character maps far from home, show today until somebody removes them. They would go when the last character in them logs off.
- **"Any member's online character counts, for everyone"** holds as far as members know of each other's characters, see [above](#writes-that-depend-on-what-is-shown).
- **"A chain comes back exactly as it was left"** isn't so for imports, which are updated and retired in hidden chains, or for places in the web after a restart.

## Questions for later tickets

1. Does a hold pass over collapsed connections? The tree and today's "taken" walk do, today's reach from a home doesn't.
2. Which signatures does removing a connection delete, now that both ends stay on the map? What does removing one signature do at the far end?
3. Is a jump over a pair that a hidden chain still has connected the old connection or a new hole? By which test that every member's app answers alike?
4. Does a route go through hidden chains?
5. What does "the system is on the map" mean for a character, for a held jump and for a waiting scan: no mark, or drawn? How is the circle broken?
6. Does a stale character hold a chain? Until when? Does one whose login has expired, on its own installation?
7. What shows between app start and the first peer, and after a lost network: chains that go and come back, or something steadier?
8. Do imports touch chains that only pins hold? Are imports in hidden chains still updated and retired?
9. What happens to marks already in maps: do systems that past cascade removals took stay removed?
10. Does the new rule take a new protocol generation?
11. Is a member told, before deleting a connection, removing a home, unpinning or logging off, that a chain will hide? That preview is the one reader that needs presence and shows it to one member only.
12. What do the paste's second choice, "keep which end" and Remove system become?
13. What does the undo of a removal have to bring back, if only a connection and its signatures were written?
14. Does the selection stay on a system in a hidden chain?
