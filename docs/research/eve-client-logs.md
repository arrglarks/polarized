# What the EVE client's logs record when a character changes system

Research for [#525](https://github.com/arrglarks/polarized/issues/525) (parent map [#274](https://github.com/arrglarks/polarized/issues/274)). Researched 2026-12-25, against client build 3857798.

## Evidence

Each finding is marked:

- **(log)**: seen in a real log that is public. **(report)**: a player pasted or described their own log on the forums or in an issue.
- **(client)**: text shipped in the current client. It proves the wording exists, not that the line is written to a log.
- **(parser)**: what another tool's code or docs say. Hand-written test lines are not counted.
- **(inference)**: my reading. **(unknown)**: nothing public settles it.

| | Source | What it is |
|---|---|---|
| **M** | [apettey/multi-box `samples/`](https://github.com/apettey/multi-box/tree/ce2f2667874df2cf0b020cd11959c44f045db915/samples) | Two Local logs (2026-08-27, 2 h 20 min, wormhole residents) and three gamelogs (2026-08-28, about 2 h). The gamelogs and Local logs are from **different days**, so they can't be lined up. |
| **E** | [wolfthefallen/EVEDashboard test data](https://github.com/wolfthefallen/EVEDashboard/tree/19f3abbe627d0aa380e97079b93573d76d251ef3/tests/EveDashboard.Mining.Tests/testdata/Gamelogs) | Eight gamelogs from April 2026, five of them about 2 h 30 min long. |
| **Z** | [zeekus/python example gamelog](https://github.com/zeekus/python/blob/9609071e1f18181f60b60b4c9dc5ef9ee9e5b7e6/examples/example_game_log.txt) | One gamelog from 2022, character name replaced. |
| **C** | CCP's localisation tables, from the client's public download servers ([build pointer](https://binaries.eveonline.com/eveclient_TQ.json), `res:/localizationfsd/localization_fsd_*.pickle`) | All client text in eight languages. Quoted below by message ID. |
| **S** | CCP's [static data export](https://developers.eveonline.com/static-data), build 3857798 | System names in eight languages. |

Parsers are linked where used. No public log was found that pairs a character's Local log with their gamelog for the same session. That is the main gap, and why most timing questions stay open.

## Short answers

| Point | Answer |
|---|---|
| Can a respawn be told from a wormhole jump by logs alone? | **Clone jump: probably yes**, by a gamelog line. **Pod death: no**, as far as anything public shows. |
| Clone jump | The gamelog gets `(notify) Starting clone jumping` and `(notify) Disembarking from ship` **(log)**, nine times in public logs. |
| Wormhole jump | The Local log records it **(log)**. No gamelog line for it was found, and one is probably never written **(inference)**. |
| Stargate jump | Both logs: Local change, and `(None) Jumping from A to B` in the gamelog **(log)**. |
| No `Jumping from` line | **Doesn't mean a respawn.** Wormholes, Ansiblex gates or bridges, filaments and clone jumps all lack it. |
| Line timing | On arrival, say parsers. Nobody has published a measurement of the delay. |
| New files | One per login, not per system change. Docking and clone jumps don't start one **(log, gamelog)**. The first line restates the current system **(log)**. |
| Failures | Local lines have gone missing, stuck, and flapped between two or more systems several times a second **(report)**. |
| Languages | All wording is translated. System names differ in Chinese, Japanese and Korean; J-codes don't. |

## 1. Which changes are recorded

Local line: `[ 2026.08.27 21:26:10 ] EVE System > Channel changed to Local : J154735`

| Change | Local chat log | Gamelog |
|---|---|---|
| **Wormhole jump** | Line written, J-space included **(log, M)**: one file goes J134414 → J154735 → J140308 → J221855 → J211908 and back. | No line known. See below. |
| **Stargate jump** | Line written **(report, many)** | `(None) Jumping from Sakkikainen to Ishisomo` **(log, E, Z)** |
| **Clone jump** | **Unknown.** No public Local log is known to hold one. Presumably the usual line. | `(notify) Starting clone jumping`, then `(notify) Disembarking from ship` 0 to 5 s later **(log, M, E)** |
| **Pod death** | **Unknown**, presumably the usual line | **No line known (unknown)** |
| **Self-destruct** | **Unknown**, presumably the usual line | Possibly, see below |
| **Login, or relog in the same system** | New file whose first line names the current system **(log, M)**. For a relog in the same system that is **(inference)**. | New file **(log, E)**. Nothing in it names the system. |
| **Docking** | No line **(parser, EveConsole, see §2)** | No "docked" line. `(notify) Your docking request has been accepted. Your ship will be towed into station.` **(log, Z)** says it is about to happen. |
| **Undocking** | No line **(parser, EveConsole)** | `(None) Undocking from <station> to Jita solar system.` **(log, Z)**. Not for player structures, says [EveConsole](https://github.com/kernoeve/EveConsole/blob/d0b257bbeaf53256e65194dfea454ecb841aaea3/src/EveConsole.Core/Monitoring/GameLogRules.cs#L33-L38) **(parser)**. |
| **Abyssal filament** | `Channel changed to Local : Unknown` going in, and the old system again coming out **(log, M; inference)** | Not known |

### Wormhole jumps in the gamelog

Probably never recorded. No line proves it, but everything points that way:

- The client has one gamelog text for jumps, `Jumping from {gate} to {system}`, labelled `LoggerJumpingToGateInSystem` **(client, C 239314)**. The wormhole texts beside it have no such label: `Jumping through wormhole` (239317) and `You are sucked through the wormhole into a system in {wormholeClass}` (239318). Neither turned up in the logs and parsers read here.
- **M**'s three gamelogs hold no `Jumping from` line at all in two hours. Yet one says `(notify) Can't navigate while jumping` at 17:20:54, right after `Session change already in progress.` So a jump happened and wasn't recorded **(log)**. A stargate jump would have been logged, and these pilots live in a wormhole, so a wormhole is the likely reading **(inference)**.
- [RIFT's list of known gamelog messages](https://github.com/AlexanderJohnston/RIFT/blob/c8c953fe45b33e73661a70438d4b08b30660dd63/src/main/kotlin/dev/nohus/rift/gamelogs/GameLogMessageParser.kt#L124-L128) has the gate jump and the clone jump, and nothing for wormholes **(parser)**.

One hint exists. Entering a system with a wormhole effect seems to write `(notify) Local spatial phenomena may cause strange effects on your ship systems.` All three **M** pilots got it within 2 s of each other, about 6 s after `Session change already in progress.` **(log)**. It only covers effect systems, and a pilot who clone jumps into one and undocks may well get it too, so it proves little.

### Other moves with no gamelog line

In **E**, two characters jump to 4M-QXK by stargate, and about 70 s later their next line reads `Jumping from O-9G5Y to TK-DLH` **(log)**. ESI lists only one stargate in 4M-QXK, and it leads back to C-J6MT. So they changed system without a line, probably by an Ansiblex gate or a bridge **(inference)**.

Fleet conduit jumps do have texts naming the destination (C 583382, 583383) **(client)**, which [eve-maj-preview](https://github.com/mrmjstc/eve-maj-preview/blob/a3f8aafc9e1408276748625549d1ce5629bacc4e/src/chatlog/log_strings.zig) reads from `(notify)` lines **(parser)**. **Z** also has one `(None) Jumping to <name>.` where the name is not a system **(log)**, perhaps a jump to a fleet member's cyno **(inference)**.

### `Unknown` is not a system

Both **M** Local logs show J134414 → `Unknown` → J134414 four times, for 13 to 19 minutes each **(log)**. That fits an abyssal run and its 20-minute limit **(inference)**. The client has its own chat text for it, `UI/Chat/Unknown` (C 536417), translated in every language **(client)**. Without a guard this would map two false jumps per run.

## 2. Telling a respawn from a jump

The Local line can't do it. It names only the new system. [EveConsole](https://github.com/kernoeve/EveConsole/blob/d0b257bbeaf53256e65194dfea454ecb841aaea3/src/EveConsole.Core/Monitoring/ChatLogRules.cs#L27-L30) checked 150 Local files and found only two kinds of line from the client: channel changes and chat server status **(parser)**. So there is no docking, death or clone line in Local, and everything depends on the gamelog.

| Gamelog around the Local change | Reading | Confidence |
|---|---|---|
| `Jumping from A to B`, and Local now says B | Stargate jump | High **(log)** |
| `Starting clone jumping` | Clone jump | High that a clone jump began **(log)**. The link to the Local line, and its delay, is **unknown**. |
| Neither | Wormhole, Ansiblex, bridge, filament **or pod death** | Can't be told apart |

**Clone jumps.** Nine are visible in the public logs, by seven characters in two unrelated repos, each with both lines. Four cautions:

- They are only visible *because of* those lines. A clone jump that wrote nothing would not show, so "always written" is not proven.
- The line says a clone jump *started*. The client also has `Clone jumping cancelled` (C 636275) **(client)**, which nobody has reported from a log.
- The system may not change. In **M**, two characters clone jump twice within 10 minutes **(log)**. A jump between clones in one station would explain that, as those stay in the same system **(inference)**. So the line should only qualify the next Local change to a *different* system, for a limited time.
- It is in another file. Whether it always reaches the disk before the Local line is **unknown**.

**Pod deaths.** No line for one was found in the logs and parsers read here. EveConsole, checked against about 5,900 real lines, says there are no lines for destroyed ships **(parser)**. Being shot at in the gamelog isn't proof either, since pilots also flee through wormholes under fire.

**Self-destructs.** These have candidate texts, none seen in a real log:

- `Your {what} will self-destruct in {time}` (C 257708), which eve-maj-preview reads as a gamelog line **(parser)**. It starts a 2-minute timer that can be cancelled.
- `Your {ship} self-destructs.` (C 258829) **(client)**.
- `(question) Would you like to self-destruct your capsule and transfer to a new clone at {station}?` (C 504448), which is in [RIFT's list](https://github.com/AlexanderJohnston/RIFT/blob/c8c953fe45b33e73661a70438d4b08b30660dd63/src/main/kotlin/dev/nohus/rift/gamelogs/GameLogMessageParser.kt#L265) **(parser)**. It is written when asked, not when answered.

**So**: with gamelogs available, a clone jump can probably be ruled out before mapping. A pod death can't, so ESI's rule (docked and in a capsule on arrival, [`poll.rs`](https://github.com/arrglarks/polarized/blob/2dc6351/crates/esi/src/poll.rs#L42-L59)) stays the only check for it. A gamelog that is missing or in an unread language removes the clone jump check too.

## 3. Timing

- **Local line**: written when Local loads, on arrival, according to [wormholesystems](https://github.com/wormholesystems/wormholesystems/blob/cfea7c1dc7d4cbb3e0016efbd55c1bebf58f8796/desktop/src/chatlog.rs#L1-L7) and [EVE-MultiPreview](https://github.com/CJKondur/EVE-MultiPreview/blob/c97a7a3a3720e3c44ac134cf9f7c5912a0bfea6e/Services/LogMonitorService.cs#L82-L95) **(parser)**. The exact moment relative to landing is **unknown**.
- **Gamelog gate line**: written when the jump starts. Under time dilation it can be minutes early **(parser, EVE-MultiPreview)**. Its users [asked for the Local line instead](https://github.com/CJKondur/EVE-MultiPreview/issues/98) for that reason **(report)**.
- **Reaching the disk**: **unknown.** Tools poll every 250 ms to 1 s and call it live, so it isn't held back until the client closes. The only stated target, "should be under a second", is on [minmatar.org's list of things still to verify](https://github.com/minmatarfleet/minmatar.org/blob/4080a0b499ef3254a9db6b8358cfdbb29f164929/docs/desktop/overlay-technology.md#L128-L135).
- **Against ESI**: [eve-nexum](https://github.com/GQuantrill/eve-nexum/blob/b0866087510ce3e40bb29ac6cc080c438640e795/desktop/src-tauri/src/eve_logs.rs#L1-L11) says "seconds ahead" **(parser)**, unmeasured. ESI's answer is cached for 5 s (`poll.rs`), so its worst case is at least that.
- **Timestamps** are EVE time (UTC) in whole seconds **(log)**.
- **Noticing a change on Windows**: folder listings and change notifications can lag for a file the client holds open. Ask the open file for its size instead **(parser: eve-nexum, [minmatar.org](https://github.com/minmatarfleet/minmatar.org/blob/4080a0b499ef3254a9db6b8358cfdbb29f164929/desktop/src/main/eve_logs/tail.js#L3-L9))**.

## 4. Files

| | Local chat log | Gamelog |
|---|---|---|
| Name | `Local_<date>_<time>_<character ID>.txt` **(log)** | `<date>_<time>_<character ID>.txt` **(log)** |
| Encoding | UTF-16LE **(log)** | UTF-8 **(parser)**; the samples are plain ASCII **(log)** |
| Byte order marks | One at the start of the file **and one at the start of every message line** (18 of 18 in each **M** file) **(log)** | None **(log)** |
| Header | `Channel ID: local`, `Channel Name: Local`, `Listener: <character>`, `Session started: <time>` | `Gamelog`, `Listener: <character>`, `Session Started: <time>` |

- **The character ID** ends the filename. Older files lack it **(parser)**. A gamelog opened at character select has no ID and no `Listener` line **(log, E; parser)**.
- **The `Channel ID`** was once `(('solarsystemid2', 30002595),)` with the system's ID in it ([2017 sample](https://github.com/thebravyone/eve-chatlog/blob/ea81d8b0fe51ed45241aa786c7fccded5a32e02f/README.md)). It is now just `local` **(log)**, so the header no longer names the system.
- **First line**: names the current system 1 to 2 s after `Session started` in both **M** files **(log)**, and 9 s after in [one forum post](https://forums.eveonline.com/t/372248) **(report)**. It must set the location without mapping a jump.
- **A new file is not started** by system changes (**M**'s Local files hold 17 Local lines each), by clone jumps (six gamelogs run on after one), by docking (**M**), or at midnight UTC (**E**) **(log, gamelogs)**. [multi-box's `LOG-FORMATS.md`](https://github.com/apettey/multi-box/blob/ce2f2667874df2cf0b020cd11959c44f045db915/docs/LOG-FORMATS.md#2-file-naming) says docking, undocking and clone jumps do start one. **Its own sample gamelogs show otherwise.** For the Local log the clone jump and docking cases are not directly shown **(inference)**.
- **Other channels** write the same sentence. `Channel changed to Corp : <corporation>` appears in the corporation channel **([report](https://forums.eveonline.com/t/259675/53))**, so match the Local file and the word Local.

## 5. Failures

- **Chat logging off**: the switch is "Log Chat to File" in the chat settings (C 220650). It is **on by default**, say the [EVE University wiki](https://wiki.eveuniversity.org/EVE_logs) and wormholesystems. No CCP source was found. No switch for the gamelog was found either.
- **Lines missing altogether**: in April 2018 a patch dropped every `EVE System` line from Local logs. They were back by 27 April ([forum](https://forums.eveonline.com/t/68769), [IMP #55](https://github.com/3vi1/IMP/issues/55)) **(report)**. The gamelog's gate lines kept working. One developer says CCP told them the removal was intentional, so it could happen again.
- **Local stuck**: Local stayed on one system for 8 jumps in [October 2021](https://forums.eveonline.com/t/334023/84), and for four jumps out and back after downtime in [November 2023](https://forums.eveonline.com/t/427738/79) **(report)**. When the line does come back, the jump it implies spans several systems.
- **Local flapping**: the old and new system alternated, at worst several times a second, in [November](https://forums.eveonline.com/t/120261) and [December 2018](https://forums.eveonline.com/t/80331/20). In [August 2019](https://forums.eveonline.com/t/179852/106) it cycled through five systems **(report)**. Read naively, this maps connections that don't exist.
- **Chat server drops**: `EVE System > Connection to chat server lost` and `EVE System > Reconnected to chat server` appear in Local, [as late as December 2025](https://forums.eveonline.com/t/503176) **(report)**. There, no Local line followed the reconnection while the pilot stayed put. A usable warning that Local can't be trusted for the moment.
- **Trailing `*`**: the client can mark translated names with an asterisk, by the setting "Highlight important names" (C 277285, 505341) **(client)**. German and Chinese Local lines have shown it, as in `JEIV-E*` **(parser: [ProvIMP](https://github.com/adracea/ProvIMP/blob/9511ffaedf099052ef9cc2d90ad3a369e8e9ca99/src/parser.cpp#L313-L316), eve-maj-preview)**. Strip one trailing `*`.
- **Markup**: names in translated *gamelogs* come as `<localized hint="Jita">吉他*</localized>`, sometimes without the closing tag. Which side is English depends on a setting ([EVE-MultiPreview](https://github.com/CJKondur/EVE-MultiPreview/blob/c97a7a3a3720e3c44ac134cf9f7c5912a0bfea6e/Services/LogMonitorService.cs#L2953-L3035), says from captured samples) **(parser)**. Local lines are only known with the bare name.
- **Forged lines**: a player can type the whole sentence into Local. The sender field is written by the client, so match the sender exactly, never the text alone. A prefix match on `EVE` isn't safe, as player names can start with it **(parser: [homebound](https://github.com/luto2/homebound/blob/be757e9be6d13b3df40a48b4a6abfba0c8dda981/docs/plans/done/plan-system-sender.md))**.

## 6. Languages

The sender, the sentence and the word "Local" are all translated. From the client's tables **(client)**, with real lines noted:

| Language | Sender (239090) | Sentence (247444) | Local (78468) | Clone jump (636240) | Gate jump (239314) |
|---|---|---|---|---|---|
| English | `EVE System` | `Channel changed to {channel}` | `Local` | `Starting clone jumping` | `Jumping from {A} to {B}` |
| German | `EVE-System` | `Chatkanal geändert zu {channel}` | `Lokal` | `Starte Klonsprung` | `Springe von {A} nach {B}` |
| French | `Système EVE` | `Canal changé en {channel}` | `Local` | `Initiation du saut de clone` | `Saute de {A} à {B}` |
| Spanish | `Sistema EVE` | `El canal ha cambiado a {channel}.` | `Local` | `Comenzar salto de clon` | `Saltando de {A} a {B}` |
| Russian | `Система EVE` | `Канал изменен на {channel}` | `Локальный` | `Начинается перемещение в джамп-клона` | `Осуществляется прыжок из {A} в {B}` |
| Chinese | `EVE系统` | `频道更换为{channel}` | `本地` | `开始远距克隆传送` | `从{A}跳到{B}` |
| Japanese | `EVE システム` | `チャンネル名が {channel} に変更されました` | `ローカル` | `クローンジャンプを開始中` | `{A}から{B}へジャンプ中` |
| Korean | `이브 시스템` | `{channel} 채널로 변경` | `지역` | `클론 점프 개시` | `점프 중 - {A} 출발, {B} 도착` |

- **Reported real lines**: `频道更换为本地：吉他` in Chinese, with a full-width colon and no space ([EVE-MultiPreview #86](https://github.com/CJKondur/EVE-MultiPreview/issues/86)) **(report)**. Also `EVE-System > Chatkanal geändert zu Lokal: Jita*` (2017) and `Система EVE > Канал изменен на Локальный: 0-GZX9` (2016), which [eve-maj-preview](https://github.com/mrmjstc/eve-maj-preview/blob/a3f8aafc9e1408276748625549d1ce5629bacc4e/src/chatlog/lines.zig#L389-L393) says were copied from real logs **(parser)**. Those two have no space before the colon, unlike English. No French, Spanish, Japanese or Korean line was found.
- **A second sentence** exists, a bare prefix such as `Channel changed to` (246577). In Japanese and Korean it differs from the first: `変更後のチャンネル名 :` and `채널 이름 변경됨`. Which one the log gets is **unknown**.
- **Punctuation varies**: a full stop after the name in Spanish, words after it in Japanese and Korean, and full-width colons.
- **The Russian clone jump text** holds a no-break space (`в` U+00A0 `джамп-клона`).
- **The header stays English** in chat logs **(parser, eve-maj-preview)**. The gamelog's `Listener` is translated (59426) **(client)**.
- **System names** **(S)**: about 1,980 of 8,490 differ in each of Chinese, Japanese and Korean (Jita is `吉他`, `ジタ`, `지타`). A handful differ in German, Spanish and French (Thera is `Théra` in French), and none in Russian. **J-codes are the same everywhere**, apart from one of 2,597 in Japanese. The export holds every translated name, so names can be looked up without the client. A setting can also show names in English in any language (C 277054) **(client)**.

## 7. What #528 must settle

[#528](https://github.com/arrglarks/polarized/issues/528) collects logs from a play session. Items marked **+** are not in its step list yet. Keep the Local log and the gamelog of the same session together, since that pairing is what no public source has.

**Decides how respawns are handled**

1. **Clone jump to another system**: is there a Local line? How many seconds after `Starting clone jumping`, and which line reaches the disk first? Does either log start a new file?
2. **Capsule self-destruct**: every gamelog line from start to waking up, and the Local line. Try it in space, and **+** docked with "Self-Destruct Clone" if that is available.
3. **+ Pod killed by someone else**: any gamelog line at all, and the Local line. Costly to stage, so take it if it happens. Until then, treat pod deaths as invisible.
4. **Wormhole jump, in a ship and in a capsule**: confirm the gamelog has no `Jumping` line, and note any other line it does get, such as "sucked through the wormhole" or "Local spatial phenomena".
5. **+ Clone jump within the same station**, if there is a second clone: the clone line should appear, and the Local line shouldn't.

**Decides whether "within about a second" holds**

6. **+ Delay to disk**: have a small script record each log's size against the clock every 100 ms or so. This can't be read from the finished files.
7. The Local line against landing, and the gamelog's gate line against starting the jump.
8. When ESI's location changed for the same jumps, or when Polarized mapped them.

**Decides how files are followed**

9. **Dock and undock**: no Local line expected. **+** Try a player structure as well as an NPC station.
10. **+ Log off to character select and back in, in the same system**: a new file for both logs, with a first line naming the same system?
11. Whether chat logging was already on without having been switched on, for the default.

**Lower priority**

12. **One jump in another language**: the exact Local and gamelog lines. German or Russian shows the colon spacing. Chinese, Japanese or Korean shows translated names, the `*`, and whether Local lines ever carry `<localized>` tags. A k-space system is needed, as J-codes aren't translated.
13. **+ An abyssal filament**: confirm that `Unknown` is what Local shows inside.

Outages, flapping and a stuck Local can't be staged. The forum lines in §5 are the best fixtures for them.
