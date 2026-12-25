# Whether CCP allows reading the EVE client's logs

Research for "Research: whether CCP allows reading the client's logs" (issue 527), feeding the map in
issue 274. Gathered 2026-12-25. Throwaway branch, not merged.

This is a reading of what CCP has published. It is not legal advice, and CCP can change its mind.

## Short answer

- **No CCP rule in force mentions the client's chat logs or gamelogs.** The EULA, Terms of Service,
  Third Party Policies and Developer License Agreement neither allow nor forbid reading them.
- **CCP approves no third-party tool.** It "may, in our discretion, tolerate" tools that keep the game
  fair, at the user's own risk.
- **In practice CCP tolerates live log readers openly.** Its developer site lists a tool that "monitors
  the EVE chat log directory and parses new lines as they are written", added in October 2026 by a pull
  request that a CCP developer merged.
- **No staff statement found covers chat logs or gamelogs by name.** The nearest is from 2008, about a
  different log (LogServer): "technically not" a breach, but "we frown upon" it.
- **Sharing with other players has no rule specific to logs.** Read literally, EULA 9.C forbids passing
  on any information from the game. CCP nevertheless lists tools that share maps. The firm limit is
  Developer License Agreement 2.3(c): no tracking of a player without their knowledge and consent.

## Which versions are in force

"CCP" below includes Fenris Creations: the website now carries that name, while the legal documents still
say CCP.

| Document | Version | How it was read |
| --- | --- | --- |
| [EULA][EULA] | Updated 2026-11-26 | [Capture of 2026-12-22][EULA-A] |
| [Terms of Service][TOS] (the EULA's "Rules of Conduct") | Updated 2023-04-25 | [Capture of 2026-12-23][TOS-A] |
| [Third Party Policies][TPP] | Updated 2024-07-15 | [Capture of 2026-04-04][TPP-A], the latest found |
| [Developer License Agreement][DLA] | Undated; last announced change [2017-10-19][DLA-2017] | Live, 2026-12-25 |
| [Botting][BOT] support article | Updated 2023-04-26 | [Capture of 2026-12-18][BOT-A] |

- `support.eveonline.com` refuses automated reading, so those pages were read from the Internet Archive.
- **Not confirmed:** that the Third Party Policies haven't changed since April 2026. CCP's
  [Content Creation Terms][CCT] (updated 2026-06-10) still send app developers to them. The Botting article
  repeats their "may, at our discretion, tolerate" wording.
- The November 2026 EULA update changed nothing relevant. Compared with the version of 2025-08-18, only
  the privacy policy links differ.
- The EULA overrides staff posts: "No distributor, agent or employee of CCP is authorized to make any
  modifications or additions to the EULA." (EULA 17)

## 1. Reading the logs

### What the rules say

**Third Party Policies** (2024-07-15), the page meant to answer this kind of question:

> We will not authorize or otherwise sanction the use of any third party software.

> We do not endorse or condone the use of player-made software or any other third party applications or
> software that confers an unfair benefit to players. We may, in our discretion, tolerate the use of
> applications or other software that simply enhance player enjoyment in a way that maintains fair
> gameplay. However, if any third party application or other software is used to gain any unfair
> advantage, or is used for purposes beyond its intended use, or if the application or other software
> violates other parts of the EULA, we may fully enforce our rights to prohibit such use, including
> player bans. Please use player-made or other third party software at your own risk.

The page covers client modification, cache scraping, botting and real money trading. **It is silent on
log files.**

**The cache is a different thing, and is forbidden.** The same page: "Our EULA does not permit the scraping
of the EVE Online cache, as per EULA Paragraph 9.C". That paragraph forbids attempts to "reverse engineer,
disassemble or decompile, or attempt to reverse engineer or derive source code from" the software or
information from the system. Chat logs and gamelogs are plain text the client writes for the player, so
this reasoning doesn't obviously reach them. That is our inference; CCP hasn't said it.

**EULA 9.C** (2026-11-26) also has a broad clause:

> You may not intercept for any purpose other than playing EVE in accordance with the EULA any information
> accessible through the System. You may not access the System or upload, download or use information
> accessible through the System, other than as permitted by the EULA.

**Terms of Service 21** (2023-04-25), read literally, bans every tool, ESI apps included:

> You will not attempt to decipher, hack into or interfere with any transmissions to or from the EVE Online
> servers, nor will you try to create or use any third party add-ons, extras or tools for the game.

CCP doesn't apply it that way: it runs ESI, licenses developers and gives an award for third-party apps.

**EULA 7.D** lets CCP "remotely monitor your Game hardware solely for the purpose of establishing whether
[...] you are using unauthorized software".

**The Developer License Agreement** is silent too. It licenses "Game Data" that CCP "makes available for
Developer", and names ESI and SSO as "CCP Tools". Log files aren't mentioned. Its limits on what an
Application may do (2.3) still bind Polarized as a whole, because Polarized uses ESI.

### What CCP does

- **It lists live log readers.** The [community tools page][COMMUNITY] on `developers.eveonline.com`
  describes Telescope as a "desktop app that watches your EVE Online chat logs and shows intel alerts on
  interactive maps". [Its own page there][TELESCOPE] says it "monitors the EVE chat log directory and
  parses new lines as they are written", and that its characters "are followed through ESI". The entry was
  written by the tool's author and [merged on 2026-10-11][TELESCOPE-PR] by `steven-noorbergen`, whom CCP's
  [contributors page][CONTRIB] names as CCP Stroopwafel.
  - The page has a disclaimer: the projects are "not officially supported by CCP Games", and "we do not
    endorse or guarantee the items listed below".
  - It requires that a listed service "adheres to the EVE Online Developer License Agreement".
- **It gave an intel tool its award.** RIFT Intel Fusion Tool was [Third Party App of the Year][FANFEST]
  at Fanfest 2026 (post of 2026-05-17). RIFT's [entry][RIFT] says it monitors intel chat channels. The
  entry doesn't say how it reads them, so this is weaker evidence than Telescope.
- **It maintains the line Polarized wants.** The [patch notes][PATCH-2018] for release 1.17 of 2018-04-17
  say: "Chat logs for local channels contain notifications about system changes again."
- **It writes chat logs live on purpose.** [Release notes of 2004-07-06][PATCH-2004]: "The chat logfile is
  now written on the fly. All chat messages are written to the file immediately."

The patch notes show that the logs are a kept feature. They don't grant permission to tools.

## 2. Acting on the logs live

No rule in force separates reading a log later from following it live. Three limits matter:

- **No automated play.** EULA 6.A.3 forbids "third-party software, macros or other stored rapid keystrokes
  or other patterns of play that facilitate acquisition of items, currency, objects, character attributes,
  rank or status at an accelerated rate". EULA 6.A.2 forbids software that would "modify any content
  appearing within the Game environment or change how the Game is played". Drawing a jump on an outside map
  sends nothing to the client.
- **No unfair advantage.** This is CCP's own judgement, and it is the real uncertainty. Polarized already
  gets the same fact, a character's own location, from ESI. A log only delivers it sooner.
- **Several clients at once.** The dev blog [Overlays, ISK Buyer Amnesty and Account Security][OVERLAYS]
  (Team Security, 2016-02-24) calls overlays showing parts of other EVE clients unfair, since they "allow a
  player to get real time intel from all those other game instances without having to switch to the other
  windows". That is about overlays of client windows, not logs. It does show what CCP dislikes: live intel
  from many clients gathered in one view.

The same blog says how CCP enforces: "If you get banned, then this is because the results of what you did
and how you potentially gained from it manifested in our server-side logs."

[Client modification, the EULA and you][CLIENTMOD] (CCP Stillman, 2013-04-18) says of detection: "We only
care about what is going on in the EVE process at the time of execution at this stage." It doesn't mention
log files.

## 3. Sharing what was read with other players

**No rule or staff statement found is about sharing what a chat log or gamelog says.** The general rules:

- **EULA 9.C**, read literally, is very wide:

  > You may not copy, distribute, rent, lease, loan, modify or create derivative works of, adapt,
  > translate, perform, display, sublicense or transfer any information accessible through the System,
  > including without limitation, any part of the Game Content or User Content [...]

  "User Content" includes chat messages (EULA 10.C). CCP doesn't enforce this against sharing maps:
  its community tools page lists Wanderer and another tool described as "Live, collaborative wormhole
  mapping for EVE Online".
- **Developer License Agreement 2.3(c)**: no Application shall be used "as a means of tracking Player
  information or Player activity without the express knowledge and consent of such Player". This covers
  sharing a member's position, whether it came from ESI or a log. It is also a reason never to record or
  pass on other pilots seen in a log.
- **Developer License Agreement 9.5**: the developer must comply "with applicable privacy and data
  protection laws".
- **Terms of Service 19**: "You may not communicate, post or publicize any subscriber's personal
  information within the EVE Online game world or website." It names only the game and website, and a
  character's system isn't obviously personal information.
- **EULA 7.A** says players have "no expectation of privacy regarding communications you make in the Game".
  That protects CCP's own monitoring. It isn't permission for tools to republish chat.

**One precedent points the other way.** In April 2008 the log-reading tool BACON could send what it read to
its authors' server. Its author [relaunched it][BACON] on 2008-04-20 without that: "At CCP's request, this
functionality has been removed from 1.0.0.2." This is the author's account;
[Engadget reported the same][ENGADGET] on 2008-04-21. No CCP post giving the request or its reason was
found. BACON reported who entered and left a system, not the user's own jumps.

## 4. What CCP staff have said

The 2008 threads survive on EVE Search, a third-party mirror of CCP's old forum that marks staff posts.
The 2013 thread was read from Internet Archive captures of CCP's own forum archive.

### 2008: LogServer files

LogServer was CCP's diagnostic tool. **Its files are not the chat logs or gamelogs.**

- **CCP Lingorm**, QA, [2008-04-14][BACON-Q]: "My initial reaction is that there is nothing 'wrong' with
  this per say. As long as you are only reading the logserver logfiles not the raw log server output. [...]
  Please do not take this as CCP approval".
- **GM Grimmi**, Lead Game Master, [2008-04-18][BACON-Q]: "There does not appear to be any violation of our
  EULA or TOS here so we believe this should be ok. Please be advised that we will thoroughly investigate
  any reports that would point to the contrary and reserve the right to change our minds if deemed
  appropriate."
- **GM Grimmi**, four days later, [2008-04-22][BACON-610]: "The LogServer output is solely intended by CCP
  as information for developers to help identify and fix bugs. While BACON, and the many similar tools
  currently used by a large number of players, may technically not be in violation of our EULA/TOS, we frown
  upon the use of this information for any other purpose and we are currently working on changes to prevent
  this sort of unintended use of information provided by the LogServer."

In the first thread a player asked whether "the chats and gamelogs are free reign even if the logserver
output is a no-no?" No staff member answered.

### 2013: asked directly, not answered

In CCP's [thread for the client modification blog][THREAD-2013], a player asked on 2013-04-18: "is tailing
chat logfiles (e.g. what eve-live.com does) considered acceptable?" The same player wrote later that they
were "Still awaiting confirmation that chatlog scraping tools are permitted." In the thread's 40 pages, no
staff post mentions log files.

Two staff posts there explain why a clear yes is unlikely, and how CCP treats harmless breaches:

- **CCP Stillman** (page 13): "We can't green-list third party tools. For one thing, doing so could make us
  legally liable for the actions done by third parties."
- **CCP Peligro**, Team Security ([page 16][PELIGRO]), on the cache: "CCP confirms that we will only impose
  penalties on cache scraping if used in connection with other illegal activities in the game (i.e.,
  botting)."

**Staff statements don't last.** In [March 2008][LINGORM-CACHE] CCP Lingorm wrote of the cache: "As long as
you do not modify the cache files then you are free to read them and write tools for them." In 2013 CCP said
that this had always been against the EULA.

### Since 2017

Searches of the current forum for posts by CCP and GM accounts found none about reading chat logs or
gamelogs. The search was by account name and keyword, so it could have missed one. Discord and Reddit
weren't covered.

### Players' views, not evidence of policy

- [2019][P-2019] and [2025][P-2025A]: players say that log readers are allowed, citing no CCP source.
- [2025-12-12][P-2025B]: a player reports asking support about intel tools that read logs, and that the GM
  "couldn't give a yes/no answer — they can't sanction or prohibit specific third-party tools". Second-hand,
  but in line with CCP Stillman's post.
- [2025][P-2025A] and [2026][P-2026]: players ask CCP to delay the logs or write them only when the client
  closes. No CCP reply. If CCP did this, live mapping from logs would stop working.

## 5. Where CCP is silent

- Whether tools may read chat logs or gamelogs at all.
- Whether following them live differs from reading them afterwards.
- Whether what was read may be sent to other players, or to a server.
- Whether a map fed by several clients' logs on one machine is unfair.
- Why it asked for BACON's remote logging to be removed.

## What this means for the map in issue 274

- **Nothing published rules the plan out.** It rests on CCP's tolerance, as every EVE tool does.
- **The map's limits fit the rules**, and matter more than they may seem: only read, use only the client's
  own system lines, handle only characters logged in to Polarized, share only the jump and presence, and
  send nothing to the client.
- **Keep it apart from the cache and from LogServer.** CCP has objected to tools using either.
- **Members' consent covers log-based presence too.** DLA 2.3(c) applies whatever the source. A member
  should know that their position is shared.
- **Keep ESI as a full fallback.** CCP can change the log format or delay the logs without notice.
- **Don't write that CCP approves of it.** "CCP doesn't approve third-party tools; use at your own risk"
  is accurate.

[EULA]: https://support.eveonline.com/hc/en-us/articles/8413329735580-EVE-Online-End-User-License-Agreement
[EULA-A]: https://web.archive.org/web/20261222013410/https://support.eveonline.com/hc/en-us/articles/8413329735580-EVE-Online-End-User-License-Agreement
[TOS]: https://support.eveonline.com/hc/en-us/articles/8414770561948-EVE-Online-Terms-of-Service
[TOS-A]: https://web.archive.org/web/20261223181928/https://support.eveonline.com/hc/en-us/articles/8414770561948-EVE-Online-Terms-of-Service
[TPP]: https://support.eveonline.com/hc/en-us/articles/8564030965660-Third-Party-Policies
[TPP-A]: https://web.archive.org/web/20260404221143/https://support.eveonline.com/hc/en-us/articles/8564030965660-Third-Party-Policies
[DLA]: https://developers.eveonline.com/license-agreement
[DLA-2017]: https://developers.eveonline.com/blog/updates-to-the-developer-license-agreement-2017-10
[BOT]: https://support.eveonline.com/hc/en-us/articles/7370802950172-Botting
[BOT-A]: https://web.archive.org/web/20261218235827/https://support.eveonline.com/hc/en-us/articles/7370802950172-Botting
[CCT]: https://web.archive.org/web/20261111093736/https://support.eveonline.com/hc/en-us/articles/8563917741084-EVE-Online-Content-Creation-Terms-of-Use
[COMMUNITY]: https://developers.eveonline.com/docs/community/
[TELESCOPE]: https://github.com/esi/esi-docs/blob/main/docs/community/telescope/index.md
[TELESCOPE-PR]: https://github.com/esi/esi-docs/pull/332
[CONTRIB]: https://developers.eveonline.com/docs/contributors/
[RIFT]: https://github.com/esi/esi-docs/blob/main/docs/community/rift-intel-fusion-tool/index.md
[FANFEST]: https://www.eveonline.com/news/view/eve-fanfest-wrapped
[PATCH-2018]: https://www.eveonline.com/news/view/patch-notes-for-march-2018-release
[PATCH-2004]: https://www.eveonline.com/news/view/improvements-and-bug-fixes-41
[OVERLAYS]: https://www.eveonline.com/news/view/overlays-isk-buyer-amnesty-and-account-security
[CLIENTMOD]: https://www.eveonline.com/news/view/client-modification-the-eula-and-you
[BACON]: https://eve-search.com/thread/753528-0/page/1
[BACON-610]: https://eve-search.com/thread/753528-0/page/21
[BACON-Q]: https://eve-search.com/thread/747704-0
[ENGADGET]: https://www.engadget.com/2008-04-21-proximity-alerts-controversial-in-eve-online.html
[THREAD-2013]: https://web.archive.org/web/20251012022406/https://forums-archive.eveonline.com/topic/226648/
[PELIGRO]: https://web.archive.org/web/20160201210348/https://forums.eveonline.com/default.aspx?g=posts&m=2900665
[LINGORM-CACHE]: https://eve-search.com/thread/734561-0
[P-2019]: https://forums.eveonline.com/t/chat-logs-reading/141233
[P-2025A]: https://forums.eveonline.com/t/the-way-chatlogs-are-generated-should-be-changed-to-improve-fairness/494697
[P-2025B]: https://forums.eveonline.com/t/afk-intel-tools-are-becoming-a-problem-we-need-clarification-from-ccp-the-csm/502893
[P-2026]: https://forums.eveonline.com/t/logs-should-not-allow-real-time-intel-tools/509689
