# Which usage numbers the app already has

Research for [#772](https://github.com/arrglarks/polarized/issues/772), part of the map [#769](https://github.com/arrglarks/polarized/issues/769). This branch is never merged.

Everything here was read from the code at commit `cb4cff18` (version 0.13.0). Nothing was built, run or measured. Paths are relative to `crates/`; `ui/` is short for `app/ui/src/lib/`. Terms are those of `GLOSSARY.md`.

## In short

- **Sizes exist, activity and performance don't.** What a map holds can be counted at any time, in the app and in `polarized-headless`. Nothing in the production code counts scans, jumps or failed dials over time, and nothing times Tor's start, a sync, building the view, loading or saving.
- **Two listed numbers exist nowhere:** how long the app is open, and how old a map is.
- **Own edits can be told from other members'.** They take different paths in the code, and every change in the map's history carries its member's actor ID. Counting since the start needs no storage. Counting across restarts needs something new on disk, or a new way to read the history.
- **Whatever is counted from the map itself is the same for all its members** once they have synced: systems, connections, signatures, roster, imports, gated or not. Exact values would let a receiver match the reports of one map's members.
- **No exact member count exists.** The roster, the known peers and the online list each come close, and each misses someone.
- **The tree or web choice is known only to the UI.** It is in the webview's `localStorage`, as are the other settings for how things look.

## How to read the tables

- **Restart**: whether the number is still there after a restart.
- **Headless**: whether `polarized-headless` has it too. "Can" means that the code it shares with the app gives it, but that it doesn't use it today.
- **Same for all**: whether all members of a map would report the same value, once synced. "–" means that it isn't about a map.

## Installation

| Number | Where | Restart | Headless | Same for all | What is missing |
|---|---|---|---|---|---|
| Version | Compiled in: `app/src/about.rs:33`, `headless/src/main.rs:48`. At run time also `Releases::running()`, used at `app/src/shell/updates.rs:106` and `headless/src/updates.rs:58` | Yes | Yes | – | Nothing. The version that ran before isn't kept |
| Platform | `Os::current()`, `eve-logs/src/log_reader/places.rs:28`: Windows, Mac, or Linux for anything else | Yes | Compiled for Unix only, meant for Linux (`headless/src/main.rs:3-7`) | – | The OS version, processor type and kind of package aren't read anywhere I found |
| Number of maps | `Installation::members()`, `runtime/src/lib.rs:532`. On disk, one directory per map (`store/src/map.rs:342`) | Yes | Yes | – | Nothing. It includes joined maps that haven't arrived yet; the app knows those (`waiting`, `app/src/shell/mod.rs:309`) |
| Number of characters | `Installation::characters()`, `runtime/src/lib.rs:605`, from `installation.json` | Yes | Only its gate characters, so often none | – | Nothing |
| Characters switched on in a map | `Member::switched_on()`, `runtime/src/member.rs:852`, from the map's `map.json` (`store/src/map.rs:45`) | Yes | Yes | No: each member has its own. All members' together are the roster | Nothing |
| How long the app is open | Nowhere. The start time only goes to the update check (`app/src/shell/mod.rs:670`, `headless/src/updates.rs:40`) | No | No | – | Keep the start time. For totals across restarts, a new field on disk. A crash or a sleeping computer needs a rule |
| When it was installed | Nowhere. `InstallationRecord` (`store/src/lib.rs:87`) holds the format version, the characters and the settings | No | No | – | A new field |

## Each map

All of these but the last come from `MapState` (`core/src/document.rs:138-159`), which `Member::state()` returns (`runtime/src/member.rs:1031`), or from the map's `map.json`. The app also keeps every map's last state in memory (`maps`, `app/src/shell/mod.rs:364`). A joined map that hasn't arrived has none.

| Number | Where | Restart | Headless | Same for all | What is missing |
|---|---|---|---|---|---|
| Systems | `state.systems` | Yes | Can | Yes | A choice: it holds removed systems too, marked with `removed_at` |
| Connections | `state.connections` | Yes | Can | Yes | The same choice. `connections_on_map` (`core/src/hole.rs:117`) gives those still on the map |
| Signatures | `state.signatures` | Yes | Can | Yes | Removed signatures are gone from the state. Only the history has them |
| Chains | Not stored. `chains(map, online)`, `core/src/chains.rs:235` | Worked out anew | Can, but never does | The number of connected sets: yes. How many show or are hidden: no, that depends on who is online and on what is on screen (`app/src/map_view.rs:42`, `app/src/shell/presence.rs:403`) | Nothing |
| Members | No exact number; see below | | | | |
| Gated or not | `Member::policy()`, `runtime/src/member.rs:439`, from `map.json` (`store/src/map.rs:71`) | Yes | Yes | Yes | Nothing |
| EVE-Scout import on or off | `state.eve_scout_import.on`, `core/src/document.rs:147` | Yes | Can | Yes: it is switched for the whole map | Nothing. On is the default, so "on" doesn't say that anyone chose it |
| Age | Nowhere; see below | | | | |
| Size of the file | No function returns it; see below | Yes | Can | Nearly | Read the files' sizes |

**Removed items.** Systems and connections are only marked as removed. They are to be dropped in a re-base (ADR 0002), and I found no code that does one: a new map has epoch number 0 (`core/src/document.rs:564`), and nothing raises it. So raw counts and the file only grow.

**Members.** Three numbers come close:

| Number | Where | Same for all | Who is missing or too many |
|---|---|---|---|
| Distinct member addresses in the roster | `state.roster`, `core/src/roster.rs:12` | Yes | Misses members without a character switched on, such as an always-on member of an ungated map, and members that never ran a version with the roster. Keeps members that left while no peer was connected (`runtime/src/lib.rs:885`) |
| Known peers | `Member::known_peers()`, `runtime/src/member.rs:464`, from `map.json` (`store/src/map.rs:56`) | No | Only those this member has met. Keeps members that have gone for good |
| The addresses heard of | `heard_of` in `map.json` (`store/src/map.rs:61`) | No | At most 200, kept for 14 days (`runtime/src/heard_of.rs:22-24`) |

**Age.** Creating a map writes its name and three empty collections, without a time (`core/src/document.rs:558-576`). Automerge can store a time with each change, but the default is 0 (automerge 0.12.0, `src/transaction/inner.rs:83`) and the code never sets one. Two substitutes exist:
- the earliest time in the map, such as a roster entry's `joined_at` or a system's `added_at`. It is the same for all members, goes by the writers' clocks, and can be later than the creation;
- the age of the map's directory. That is when this member joined, so it differs between members.

A real age needs a new field, and existing maps wouldn't have it.

**Size.** A map is `snapshot.am` plus up to about ten change files (`MAX_CHANGE_FILES`, `store/src/lib.rs:80`; paths from `store/src/map.rs:416-426`). The number of bytes is at hand when a map is loaded (`load_document`, `runtime/src/lib.rs:1025`) and when it is compacted (`runtime/src/member.rs:2586`), and is dropped both times. Members' sizes differ by the changes not compacted yet. `map.json`, `web.json` and the others beside them are each member's own.

## Activity

Nothing here is counted today. What exists is the place where each thing happens.

| Number | Where it passes | Restart | Headless | Same for all | What is missing |
|---|---|---|---|---|---|
| Signatures scanned | `Member::apply_scan` (`runtime/src/member.rs:1755`) returns those added, updated and missing (`:2126`). The app shows the numbers in a notice (`app/src/shell/paste.rs:243`) | No | Never scans | No | A counter. Signatures that only got a stronger signal aren't in the result |
| Signatures added by hand | `Member::add_signature`, `runtime/src/member.rs:1708` | No | Never | No | A counter |
| Jumps | `record_jump`, `app/src/shell/jump_sources.rs:178`, calls `Member::record_jump` (`runtime/src/member.rs:1230`) | No | Never maps jumps | No | A counter. `jumps_seen` (`app/src/shell/mod.rs:361`) isn't one: it orders events since the start, and counts respawns and held changes too |
| Connections added | By a jump, by hand, by "leads to", by the import (`runtime/src/member.rs:1047`), and by undoing a removal (`:1670`) | No | Never | No | A counter at each, and a choice of which count |
| Connections removed | By hand (`runtime/src/member.rs:1559`), with a signature, by re-pointing, and by the import (`:1067`) | No | Never | No | The same. The state says which connections are removed now, not by whom |

- **One jump, several maps.** A jump is written to every map the character is switched on in. Gate jumps aren't written (`runtime/src/member.rs:1237`). Counted per map, one jump would be in several reports.
- **Automatic edits.** The import and the roster write through the same path as the user's edits. Counting all own edits counts those too.
- **Jumps leave no mark.** The map has the connection, but not that a jump made it, nor by which character.

### Can the app tell its own edits from other members'?

Yes, in two ways:

1. **As they happen.** An edit made here goes through `Member::edit` (`runtime/src/member.rs:1818`) and `Command::Edit` (`:2300`). A peer's arrives in `receive` (`:2475`). The event sent afterwards, `Status::Changed`, doesn't say which of the two it was.
2. **Afterwards, from the history.** Each member writes under a random actor ID of its own for each map, kept in `map.json` (`store/src/map.rs:40`), and Automerge keeps it with every change. Nothing in the code reads the history that way yet. The changes carry no time, so "in the last week" can't be read from it.

The state itself has no author on systems, connections or signatures. Only reported states (EOL, mass, collapse) name one.

**Would counting need something new on disk?** Not for a count since the app started. For a count over a fixed period, such as a week, yes: most likely a counter and the time it began, in `installation.json`, `map.json` or a new file.

## Network

| Number | Where | Restart | Headless | Same for all | What is missing |
|---|---|---|---|---|---|
| Peers connected | `Member::peers()`, `runtime/src/member.rs:434`, with a state for each (`:109`). The app counts those connected and those online through others (`app/src/shell/sharing.rs:202`) | No | Yes: `list` shows them (`headless/src/command.rs:458`) | No, but close at any one moment | Nothing for "now". A highest or average value needs a counter |
| Members online | The online list, `PresenceBook::listed`, `runtime/src/presence.rs:549` | No | Can | Nearly | It can't be reached from outside the runtime crate |
| How often and how long no other member is online | Nowhere | No | No | No | A timer on the states above |
| Failed dials | Only the failures in a row for each peer (`Redial`, `runtime/src/connections.rs:109`), private. A success sets them back to zero, and so can hearing that the peer is online, or waking from sleep | No | The same | No | A counter in `failed` (`runtime/src/network.rs:912`) |

- **Connected isn't online.** A member aims for 10 sessions and takes 15 at most (`runtime/src/connections.rs:31-33`). In a larger map, more members are online than connected.
- **Alone or offline?** With no session, the app can't tell "nobody else is online" from "my own network or Tor is down".
- **What a failed dial means.** Mostly that the other member is offline. Dials made before Tor is ready fail too and count the same (`net-arti/src/lib.rs:288-301`). Every failure in Arti gets the same kind, "connection refused", with Arti's own error inside (`:309-312`), and the dialer keeps only "unreachable". Retries start at 60 seconds and slow down to 15 minutes (`runtime/src/network.rs:51`, `runtime/src/connections.rs:48`), so the total mostly follows how long the app ran with members offline.
- **Stored and related:** for each other member, when it was last heard from and at which hours of the day (`store/src/map.rs:61-65`). This survives a restart and differs between members.

## Performance

No production code measures any of these. Every use of a clock I found is for a deadline, a wait or a timestamp. None of them is the same for all members, and none survives a restart.

| Number | Where a measurement would go | Headless | What is missing |
|---|---|---|---|
| Tor's start | From `bootstrap()` (`app/src/lib.rs:369`, `headless/src/main.rs:166`) to `TorStatus::Ready` (`net-arti/src/lib.rs:56`, `:169`). Both programs already follow that status | Yes, and it logs the progress (`headless/src/daemon.rs:232`) | Two times and their difference. `Ready` means that Tor is up, not that the map's onion service can be reached; nothing tracks that. Losing Tor later doesn't show either |
| Time until first sync | `Status::Synced`, `runtime/src/member.rs:63` | Yes, and it logs each sync (`headless/src/daemon.rs:177`) | The first one for each map since the start; only the latest is kept. It depends on another member being online |
| Building the map view | `map_view::build`, called at `app/src/shell/mod.rs:1101` | No: it has no views | A timer around the call. It is made for the active map only. Arranging the tree or web happens in the UI and would be measured there. A test that prints the build time exists (`app/src/map_view.rs:2390`) |
| Loading a map | `load_document`, `runtime/src/lib.rs:1025` | Yes | A timer. All maps load one after another at the start (`:498`) |
| Saving a map | `persist` and `compact`, `runtime/src/member.rs:2567`, `:2586` | Yes | A timer |
| Memory use | Nowhere, and no dependency is there for it | No | New code for each platform. The UI runs in the system's webview, which may be in processes of its own |

## Features

### Known to Rust, in `installation.json`

`Settings`, `store/src/lib.rs:118-220`, read through `Installation::settings()` (`runtime/src/lib.rs:587`). All survive a restart. They belong to the installation, not to a map. Headless has the same file and type, but doesn't read these settings.

| Feature | Setting | Tells "chosen" from "default" |
|---|---|---|
| Kills: off, show, show and warn | `kills` (`:142`) | Yes |
| Warning range | `kill_warning_range` (`:150`) | Yes |
| Warning sound, desktop notification | `kill_sound_off`, `kill_notification_off` (`:153-156`) | Only when off |
| Route preference and limits | `route_preference`, `route_eol`, `route_mass`, `route_smallest_hole` (`:165-189`) | Yes |
| Jumps from EVE's logs | `read_eve_logs` (`:198`) | Yes. The default depends on the system |
| Own folder for the logs | `eve_logs_folder` (`:206`) | Yes. It is a path, so only "set or not" is a count |
| Private destinations | `private_destinations` (`:219`) | The number is there. The systems are secret |
| Update check | `update_check_off` (`:129`) | Only when off |

### Known only to the UI, in `localStorage`

All survive a restart. Rust doesn't know them, and headless has none.

| Feature | Where |
|---|---|
| Tree or web | `ui/arrangement.ts:43`; the tree is the default |
| Tree direction, side of the panel, corner for notices | `ui/arrangement.ts:58`, `:15`, `:25` |
| Auto-centre | `ui/centring.svelte.ts:11` |
| Theme, text size, panel width | `ui/theme.ts:12`, `ui/textSize.ts:19`, `ui/panelWidth.ts:44` |
| Destinations box open or folded | `ui/destinationsState.svelte.ts:7-8` |

The UI would have to send them to Rust. The only trace of the web in Rust is a map's `web.json`, saved when the web has drawn it (`app/src/shell/web_picture.rs:17`). It says that the web was used at some time, not that it is now.

### Each map's

| Feature | Where | Same for all |
|---|---|---|
| Map-wide destinations, homes, pinned systems | `MapState`, `core/src/document.rs:138-159` | Yes |
| What a character's presence shows | `presence_shown` in `map.json`, `store/src/map.rs:88` | No |

### Use, as opposed to settings

Nothing counts how often a feature is used. In memory until the app closes:

- **Routes:** the destination picked now (`app/src/shell/destinations.rs:48`).
- **Kill warnings:** those showing now, and those about to alert (`app/src/shell/mod.rs:375-378`). Alerts are raised in one place, `alert` (`app/src/shell/kills.rs:204`), where a counter would fit.
- **Jumps from the logs:** which source each character uses now, logs or ESI (`app/src/shell/mod.rs:344`), and whether the logs can be read (`:325`). A recorded jump doesn't say which source it came from (`app/src/shell/jump_sources.rs:86`).

Headless has three switches, `--offline`, `--no-update-check` and `--no-kill-feed` (`headless/src/cli.rs:86-88`). They hold for one run and aren't stored.

## Would reports of one map match?

One map is counted once for each member that sends a usage report, always-on members included.

| Same for all members | Close, at the same moment | Different |
|---|---|---|
| Systems, connections, signatures, connected sets, roster, gated, import, homes, pins, map-wide destinations, earliest time in the map | Size of the file, peers connected, members online | Own scans and jumps, characters switched on here, known peers, failed dials, all times measured |

- The values in the first column are exact copies. Several of them together, unrounded, would mark a map's reports as belonging together. Coarse ranges leave less to match, but how much less depends on how unusual the map is: a very large map can be alone in its range.
- The same holds over time: raw counts of systems and connections never fall, so one map's reports could be put in order.
- The map ID would be the one way to count a map once. The notes of #769 rule it out.

## What I couldn't verify

- How large real maps are, and how long anything takes. Nothing was run.
- Whether two synced members' compacted files are the same byte for byte. That depends on how Automerge orders what it saves.
- Whether the webview's memory is in separate processes on each platform.
- How reliably `localStorage` is kept on each platform. The code treats it as something that can fail.
- That no number was missed. I searched for clocks, counters and uses of the history, and read the modules named here, but not every file.

## Questions for the later tickets

1. **How is a map counted that several members report?** Once per member, or is a correction possible, such as dividing by the number of members in the same report? That number is only an estimate.
2. **Which count of members is meant:** the roster's, the known peers', or the most seen online at once?
3. **Do removed systems and connections count?** With them, the number says how much the map has been used and how heavy it is. Without them, how large it is to look at.
4. **Is a map's age worth a new field in the map?** Every member would see it, and existing maps would lack it. Or is the earliest time, the time since joining, or the file's size enough?
5. **What period does activity cover?** Since the start needs no storage but favours long sessions. A fixed period needs counters on disk, which then also say how active someone was.
6. **Is a jump counted per map or per installation?** Per map, one jump lands in the reports of several maps, and equal numbers could link them.
7. **Which edits count as activity?** All of this installation's, or only the user's, without the import's and the roster's?
8. **What would failed dials change?** They mostly mean that someone is offline. Should those before Tor is ready be left out, or the reason be kept?
9. **How is "nobody else online" told from "no network"?** And does an always-on member count as somebody?
10. **Should the UI's own settings be sent to Rust,** or the usage report be put together in the UI?
11. **Is a setting enough, or does use matter?** A setting says "web", not how long it was looked at.
12. **Which times are worth measuring, and as what:** the last, the slowest, or a typical value? And do they need the map's size beside them to mean anything? That puts both in one report.
13. **What does headless report?** It has no characters in most maps, no scans, no jumps and no views, but is open all the time. Mixed in, it would shift the times open and the peers connected.
