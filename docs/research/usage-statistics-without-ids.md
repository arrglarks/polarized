# Counting installations and collecting usage data without IDs

Research for "Research: how others count installations and collect usage data without IDs" (issue 770),
feeding the map in issue 769. Gathered 2027-01-01. Throwaway branch, not merged. Facts only, no
recommendation.

Every claim links its source. **Calculated** marks a number worked out here, and **read from the code** or
**follows from** a conclusion the source doesn't state itself.

## Short answer

- **Counting without an ID works.** Fedora's client marks one request a week with `countme=1` to `4`, a
  coarse age. It counts marks, not people, so reinstalls count twice, and failed requests and rarely used
  machines are missed.
- **Plain coarse reports add no error of their own.** What remains is who agreed to report. If the reporters
  were a random sample, a true 40% would read as 12–77% with 5 reports, 28–54% with 50 and 36–44% with 500.
- **Randomised answers need far more people.** At the privacy level RAPPOR's paper uses, they add about
  ±76 points to a yes/no question with 5 reports, ±24 with 50 and ±8 with 500.
- **Split aggregation is exact at any size, but needs two operators who don't collude,** and its total still
  gives people away when few report. DAP sets no minimum and says a batch that is too small is unsafe.
- **Published minimums run from 3 to 5,000.** None of the sources found claims that coarse ranges plus
  unlinked reports protect a handful of people.
- **Linking by time is usually broken by someone in between,** who drops the time and shuffles a day's
  reports. Clients add random delays as well.
- **Published shares of users who agree run from about 2% to 67%.** The prompt explains part of that: the
  highest is a question everyone sees at first login.

## 1. Counting without an ID

### Fedora's `countme`

**What is sent.** One ordinary request a week per enabled repository gets `countme=N` added to its URL. It is
[not an extra request][DNF-CONF]. `N` is the system's age: [1 for the first week, 2 for weeks 2–4, 3 for weeks
5–24, 4 for more][DNF-CONF].

- The receiver also sees the [repository, architecture, OS name, version and variant, the time and the IP
  address][MC-README]. Fedora keeps the raw data private for that reason and [publishes weekly totals without
  times or addresses][MC-README].
- The first plan was a UUID. It was replaced because Fedora [didn't want "any UUID at all"][FED-CHANGE]. An
  exact age in weeks was considered too, with a cap, since [only a few systems may be exactly 327 weeks
  old][FED-CHANGE].

**How the client decides.** All of this is [read from the code][LIBDNF] of DNF 4. [DNF 5][DNF5] does the same.

- Weeks are fixed and the same for everyone, starting Monday 00:00 UTC. The code says why: a window starting
  at the last count "could facilitate tracking across multiple such events".
- The client draws a number from 1 to 4 and marks that request, so no particular request stands out.
- A local file holds the week last counted. The age comes from the date of `/etc/machine-id`, not its content.

**How accurate it is.** I found no published error figure. Fedora says only that it is [more accurate than
counting IP addresses][DNF-CONF], which miscount because of shared and changing addresses. What the code and
Fedora's notes show:

| Case | Effect |
| --- | --- |
| Fewer than 4 requests a week | Undercount. **Calculated** from the 1-to-4 draw: 1 request a week is counted in 40% of weeks, 2 in 67%, 3 in 80%, 4 or more in all. |
| Reinstall | The local file and the age are lost, so it counts as a new system, and twice if the old one was already counted that week (follows from the code). |
| Short-lived machines | They [count only as "first week"][FED-QA]. Fedora estimates how many last from how many report as older a week later. |
| Clock set back | Nothing is sent until the clock passes the counted week again (read from the code). |
| Clock set far ahead, then corrected | Nothing is sent until the real date catches up (read from the code). |
| Failed request | DNF saves "counted" [before sending][LIBDNF], and the retry [goes out without the mark][LIBREPO]. So it undercounts, and never counts twice. |
| Day of the week | More marks arrive early in the week, so [daily totals are unreliable and weekly ones are not][MC-README]. |
| Fake marks | Nothing proves a mark is real. Fedora keeps raw data to [recount after "misconfigured/malicious clients"][MC-README]. |

- **The other choice on retries:** rpm-ostree sends its own request and [saves "counted" only after at least
  one succeeds][RPMOSTREE]. Follows from that: if only the answer is lost, it sends again and counts twice.
- **Errors in reading the data:** the published table mixes in [old IP-based counts marked as age
  -1][FED-INFRA]. Some charts had [counted double][FED-DOUBLE] until May 2025.

### Others

| Project | What is sent | What it gives away |
| --- | --- | --- |
| [Endless OS][ENDLESS] | At most one ping a day: image, hardware vendor and model, OS version, and the number of earlier pings | Shows how long systems stay. Follows from that: a rare model whose number rises by one each day can be followed. |
| [Tails][TAILS] | Publishes starts, not users: 767,542 in August 2024, over 24,759 a day | I found no description of how starts are counted. |
| [Tor Browser][TB-METRICS] | Update checks, counted from web logs without addresses, times or browser details | Checks, not installations. A Tails developer [couldn't tell how often it checks][TBB-DEV]. |
| [Tor network][TOR-REPRO] | Nothing extra: directory requests divided by 10, an assumed daily average per client | An estimate. Days with under 10% of relays reporting are skipped. |
| [Go][GO-DESIGN] | No ID, but the last week the system was active | One field gives active users over 4 or 52 weeks without following anyone. |

For contrast, [Debian popcon][POPCON], [Home Assistant][HA] and [Syncthing][ST-CONFIG] do use a random ID.
Popcon sends over Tor if Tor is installed, but the ID still links one machine's reports.

## 2. Collecting numbers anonymously

### What each method needs and gives away

**One unlinked report per topic, in coarse ranges.**

- Brave's P3A [sends one answer to one question at a time][P3A-BLOG], such as "2–5 tabs". Each is meant to be
  "an independent data point".
- Apple [separates records by topic and drops what ties them together][APPLE]. Fedora's dropped plan for
  opt-in metrics [stored each one on its own][FED-METRICS] to prevent fingerprinting.
- **What remains:** the details sent along. Brave adds platform, channel, country and week of installation,
  and [leaves out the country where it has under 6,000 installs a week][P3A-BLOG]. The price is that
  [combined questions can't be answered][P3A-BLOG].

**Randomised answers (local differential privacy).** Each client sometimes lies, and the receiver corrects the
total. It needs no trust in the receiver.

- RAPPOR's authors need [a million reports to detect an answer 1% of people give, and find 10,000 reports "just
  too noisy"][RAPPOR] to show a distribution's shape.
- Google's later Prochlo paper says the noise [grows with the square root of the number of reports "even in the
  theoretical best case"][PROCHLO].
- Fresh noise every week wears off: [after 100 answers the truth is almost certain][RAPPOR]. RAPPOR therefore
  stores one noisy answer and reuses it, which protects fully only if the true value doesn't change.

**Split aggregation (Prio, DAP).** Each report is split between servers, and only the sum can be read.

- It is private only [while at least one server is honest][PRIO]. Follows from that: with one operator it
  protects nobody from that operator.
- Prio [adds no noise][PRIO], so the sum is exact. Each fake client can shift a count by [at most
  one][PRIO], but DAP says it is [open to many fake clients][DAP].
- DAP is [still a draft][DAP-STATUS] (version 21, December 2026, in last call in its working group).

**A minimum crowd.** An answer can be read only once enough people have given it.

- Brave uses [STAR with a threshold of 50][P3A-WIKI]. STAR needs a second server that [doesn't collude with
  the first][STAR].
- Brave's newer Nebula has a [threshold of 20][NEBULA-H], but only [10.5% of clients send a true
  answer][NEBULA-CC].
- Prochlo says shuffling and thresholds ["have limited value for small data sets"][PROCHLO].

**Tor's own statistics.** Each relay blurs its numbers before publishing.

- User counts are [rounded up to a multiple of 8][TOR-DIR]. Tor's own review quotes the weakness: often ["it is
  very likely that only one user is connecting to a guard from a given country"][TOR-MEM].
- Onion service counts are rounded up, then [get random noise (Laplace, scale 8 / 0.3)][TOR-238], because
  rounding alone shows when a count changes step.
- Tor tested such noise on its user counts and found it would make them ["very inaccurate"][TOR-MEM].

### The error to expect with 5, 50 and 500 reports

**Calculated.** `N` is the number of installations that report, not that exist. The question has five ranges,
and 40% of installations are in the one being measured. Each figure is the 95% margin in percentage points.

| Method | Formula for the margin (share of N) | 5 | 50 | 500 |
| --- | --- | --- | --- | --- |
| Coarse ranges, everyone reports | none | 0 | 0 | 0 |
| Coarse ranges, reporters are a random sample of many | 1.96 × √(0.4 × 0.6 / N) | ±43 | ±14 | ±4 |
| Randomised yes/no answer, ε = ln 3 | 1.96 × √(0.75 / N) | ±76 | ±24 | ±8 |
| Randomised range (1 of 5), ε = ln 3 | 1.96 × 1.449 / √N | ±127 | ±40 | ±13 |
| Randomised range (1 of 5), ε = 4 | 1.96 × 0.206 / √N | ±18 | ±6 | ±2 |
| RAPPOR, simplest form, ε = ln 3 | 1.96 × 1.897 / √N | ±166 | ±53 | ±17 |
| Exact sum with noise added by the servers, ε = 1 | ln 20 / N | ±60 | ±6 | ±0.6 |
| Tor's onion service noise, used on one total | (8 / 0.3) × ln 20 / N | ±1598 | ±160 | ±16 |
| Split aggregation without noise | none | 0 | 0 | 0 |
| Minimum crowd of 50 | shows a range only if its share is at least 50 / N | nothing | only if all 50 agree | ranges with 10% or more |

How the numbers come about:

- **Randomised answers** use the variance from [Wang et al., equation 2][WANG]. As a share of N, the margin is
  1.96 × √( (f·p(1−p) + (1−f)·q(1−q)) / (p−q)² / N ). `f` is the true share (0.4), `p` the chance of naming
  the true range and `q` the chance of naming a given wrong one.
  - Yes/no, ε = ln 3: p = 3/4, q = 1/4, so 0.1875 / 0.25 = 0.75. For 50 reports: 1.96 × √(0.75 / 50) = 24%.
  - One of five ranges: p = e^ε / (e^ε + 4), q = 1 / (e^ε + 4). For ε = ln 3, p = 3/7 and q = 1/7. For ε = 4,
    p = 0.932 and q = 0.017: **93% of clients tell the truth**, which is why the error is small.
  - RAPPOR's simplest form sends one noisy bit per range, with the [paper's 0.75 and 0.5][RAPPOR]:
    √( (0.4 × 0.1875 + 0.6 × 0.25) / 0.0625 ) = 1.897.
- **These margins come on top of the sampling error** in the second row.
- **Noise added by the servers** is Laplace noise with scale 1/ε on each count. Its 95% margin is ln 20 / ε =
  3.0 reports, whatever N is. At least one server must be trusted to add it.
- **The ± figures are rough for 5 reports.** Over ±50 means the result says nothing. A better formula for the
  second row (Wilson) gives 12–77%, 28–54% and 36–44%.
- **To get within ±10 points** takes 93 reports for a random sample. Randomised noise alone takes 289 for
  yes/no and 807 for five ranges, both at ε = ln 3.
- **Who agrees matters more than any of this.** The sampling row holds only if agreeing has [nothing to do with
  the answer][GO-OPTIN]. No formula here covers that.
- For scale: Go planned for [16,000 reports a week, 1% error at 99% confidence][GO-DESIGN].
  **Calculated:** (2.576 / 0.02)² = 16,589.

**Which work at all:**

- **5 installations:** only plain ranges and split aggregation give a usable number, and neither hides much
  (section 3).
- **50:** the same two, plus server-added noise. Randomised answers show only very large differences.
- **500:** most give a rough picture. RAPPOR's form and Tor's noise still miss by 16–17 points.

## 3. Small populations

### Published minimums

| Who | Rule |
| --- | --- |
| [UK government guidance][GSS] | Counts of 1 or 2 are unsafe for small areas or populations. Below 1,000 people, always protect them, and check rows that are mostly zeros. |
| [US Medicare data (CMS)][CMS] | No count of 1–10 may be shown or be derivable from other figures, percentages included. Zero is allowed. |
| [UK census office (ONS)][ONS], "10-5 rule" | Hide counts below 10, round the rest to the nearest 5. ONS generally prefers adding noise. |
| [Prochlo][PROCHLO] | "Say, 10" reports, as an example |
| [Brave][P3A-WIKI] | 50 |
| [Mozilla][MOZ-PUB] (archived copy) | 5,000 per group for sensitive data. None may be needed for low-sensitivity technical and usage data. |
| [DAP][DAP] | A minimum is required, but the draft doesn't say how to choose it. |

These rules were written for different data and harms. I found none for voluntary statistics from a small app.

### Do coarse ranges plus one report per topic protect a handful of installations?

They stop topics from being combined. They don't create a crowd. What the sources say:

- **Everyone in one range gives everyone away.** EU regulators: if all are in the same group, it is ["trivial
  to retrieve the value"][WP216]. With five installations, "all five have 1–2 maps" says it of each.
- **Small groups are weak.** The smaller the group, [the better the guesses about each member][WP216].
- **Known answers can be subtracted.** A collector who knows some of the reports can [shrink the crowd by
  taking them out][DAP]. Someone who runs one of five installations faces a crowd of four.
- **Changes over time give people away.** Debian warns that if only one person uses a package, its
  disappearance [may show they are away][POPCON]. UK guidance calls [frequent releases of the same
  figure][GSS] a high risk, because small changes show.
- **Removing names isn't enough.** Shuffled reports can still identify someone [by being unique][PROCHLO].

**Calculated:** the chance that an installation is alone in its range is (1 − s)^(N−1), where `s` is the share
of installations in that range:

| Share in that range | 5 | 50 | 500 |
| --- | --- | --- | --- |
| 20% (five equal ranges) | 41% | under 0.01% | about 0 |
| 2% (a rare range, such as very large maps) | 92% | 37% | under 0.01% |

Being alone shows that *someone* has that value. It names a person only to those who can guess who it is.

## 4. Linking by time

| Project | What it does |
| --- | --- |
| [Prochlo][PROCHLO] | A separate party collects for "a lengthy interval (e.g., one day)", strips times and order, shuffles, then passes reports on. |
| [Apple][APPLE] | The client waits, sends a random selection without times, once a day. The server drops receipt times and shuffles within each topic. |
| [Brave][P3A-BLOG] | Its delivery network, Fastly, removes the address and exact time. The client [picks a waiting report at random][P3A-STORE] and [waits a random time][P3A-SCHED] before the next, [one minute on average][P3A-CONF]. |
| [Fedora][LIBDNF] | Marks a random one of the next four requests. The same weeks apply to everyone. |
| [rpm-ostree][OSTREE-TIMER] | Its own timer, with a random delay of up to a day |
| [Go][GO-DESIGN] | Each installation has its own random start of the week, to spread the load. A week's counters go in one report, so they are linked by design. |
| [DAP][DAP] | Times in reports are rounded, because an exact one helps find the sender. |
| [Oblivious HTTP][OHTTP] | Warns that a shared connection links requests, and that delays add protection but need the client's awareness. |

What follows from these:

- **The one fixed gap found belongs to a project that uses an ID anyway.** Home Assistant sends [15 minutes
  after the start, then every 24 hours][HA].
- **Random gaps alone hide little when few report.** Brave's one-minute gaps rely on Fastly and a large
  crowd. With a handful of installations, a burst of reports in one hour is probably from one of them.
- **A lasting habit is a weak ID.** In Go's design the random weekday stays the same and shows in the published data.
- **The main defence, a separate party that drops the times, needs someone other than the receiver.**
  Otherwise the receiver has to be trusted not to look at when reports arrive.
- I found no measurement of how well any of these delays work with few clients.

## 5. Consent

### What apps ask and show

| App | What it asks and shows |
| --- | --- |
| [Syncthing][ST-DIALOG] | A dialog: "Allow Anonymous Usage Reporting?", with Yes, No, a preview of the exact report and a link to the public results. It asks again if the data changes. The [original plan][ST-PLAN] was to wait some days after installation. |
| [Ubuntu][UBUNTU] | A page at first login, with a preview of the data. Refusing also [sends a message: `{"OptOut": true}`][UB-REPORT]. |
| [Home Assistant][HA] | Four separate choices, during setup or later. The exact data goes to the log. |
| [KDE][KDE-POLICY] | Off by default, "inaction is not good enough", no IDs, details readable offline. In Plasma, users [have to find the setting themselves][KDE-2020]. |
| [Go][GO-DOC] | Off by default. Its editor tool asks, since a blog post alone would reach mostly experienced users. |
| [Fedora's plan for opt-in metrics][FED-METRICS] | A yes/no question with no default. An earlier switch that was on by default drew "by far the most negative feedback". Dropped since. |
| [Audacity][AUDACITY] | Dropped its plan in 2021. It had assumed that opt-in "would allay privacy concerns". |

**Adding data later** is hard. KDE let users agree once and then had [no good way to ask again][KDE-2024], so
little was ever added. Its developer also calls the collected data too narrow and the viewing tool the main
weakness.

### How many agree

| Project | Share | How sure |
| --- | --- | --- |
| [Ubuntu 18.04][UBUNTU] (2018) | 67% | Stated by Canonical. Refusals are sent too, so it could be measured. |
| [Home Assistant][HA-AN] | "less than a fourth" | Its own estimate, method not given. 787,241 installations report. |
| [Syncthing][ST-100K] (2022) | about 20% | **Calculated:** 100,779 reporting / about 511,000 seen by its discovery servers. The two counts differ in what they include. |
| [Firefox][MOZ-OPTIN] (2012 or earlier, archived copy) | about 2% | Stated by Mozilla. It blamed a notice that disappeared or was hidden in another tab. |
| [Go][GO-OPTIN] | unknown | "Happy to get 10% and thrilled to get 20%." The team says it can't measure the share. |
| [KDE Plasma][KDE-2020] | not published | |

- **Opt-out, for comparison:** [about 90% of Endless OS users][ENDLESS] leave it on.
- **Ubuntu's 67% may have been helped by a preselected answer.** A 2022 bug treats ["no option selected by
  default"][UB-BUG] as a fault. I couldn't confirm which option was preselected, or how it was in 2018.
- **The share can only be measured if refusals are sent too,** or from another count.

**Calculated** reports to expect at those shares:

| Installations | 2% agree | 20% agree | 67% agree |
| --- | --- | --- | --- |
| 5 | 0 | 1 | 3 |
| 50 | 1 | 10 | 34 |
| 500 | 10 | 100 | 335 |

## Not found or not confirmed

- A published error figure for `countme`.
- How Tails counts starts.
- Opt-in shares for KDE or any small open-source desktop app. All the shares above are from large projects.
- A project that publishes opt-in statistics collected over Tor without an ID.
- Mozilla's two wiki pages refuse automated reading, so they were read from the Internet Archive.
- Source code was read on its main branch on 2027-01-01 and may change.

## Questions for the later tickets

1. **What does "anonymous towards the receiver" mean with five installations?** Unlinked coarse reports don't
   give it by themselves. Is the promise about what is sent, or about what can be worked out?
2. **How few reports may a published total rest on,** and does the same limit apply to what the maintainer
   sees? Are empty ranges, "everyone in one range" and week-to-week changes covered?
3. **What goes along with every report?** Version, platform and the headless mark each split the crowd. If
   only one or two headless installations report, the mark alone links their topics. Should it be a topic of
   its own?
4. **Does the receiver record arrival times?** If not, who can check that? If reports are spread over days,
   what happens when the app is rarely open?
5. **What counts as one map?** Each member reports the same map, so totals count members' copies, and large
   maps count more often. Without an ID, the receiver can't remove the duplicates.
6. **Count each week once or at least once?** Saving "counted" before sending loses failed reports. Saving it
   after sending counts some twice. How often do sends over Tor fail?
7. **Is coarse age worth sending?** It separates short trials from lasting use, but is one more detail.
8. **Are refusals counted?** Without that the share who agree stays unknown. But it means sending something
   after a "no", which the opt-in rule forbids.
9. **How is the rate capped without an ID?** A cap on the total lets one sender crowd out everyone else.
10. **Is a member asked again when a number is added?** Syncthing asks again. KDE didn't plan for it.
11. **Which numbers stay useful with a wide margin?** With 10 reports, only large differences show.

[APPLE]: https://machinelearning.apple.com/research/learning-with-privacy-at-scale
[AUDACITY]: https://github.com/audacity/audacity/discussions/889
[CMS]: https://resdac.org/articles/cms-cell-size-suppression-policy
[DAP]: https://www.ietf.org/archive/id/draft-ietf-ppm-dap-21.txt
[DAP-STATUS]: https://datatracker.ietf.org/doc/draft-ietf-ppm-dap/
[DNF-CONF]: https://github.com/rpm-software-management/dnf/blob/master/doc/conf_ref.rst
[DNF5]: https://github.com/rpm-software-management/dnf5/blob/main/libdnf5/repo/repo_downloader.cpp
[ENDLESS]: https://blogs.gnome.org/wjjt/2023/07/
[FED-CHANGE]: https://fedoraproject.org/wiki/Changes/DNF_Better_Counting
[FED-DOUBLE]: https://discussion.fedoraproject.org/t/how-many-fedora-silverblue-users-worldwide/153913
[FED-INFRA]: https://pagure.io/fedora-infrastructure/issue/12545
[FED-METRICS]: https://www.fedoraproject.org/wiki/Changes/Metrics
[FED-QA]: https://discussion.fedoraproject.org/t/fyi-on-how-dnf-countme-avoids-counting-fedoras-qa/85891
[GO-DESIGN]: https://research.swtch.com/telemetry-design
[GO-DOC]: https://go.dev/doc/telemetry
[GO-OPTIN]: https://research.swtch.com/telemetry-opt-in
[GSS]: https://analysisfunction.civilservice.gov.uk/policy-store/sdc-for-tables-produced-from-administrative-data/
[HA]: https://www.home-assistant.io/integrations/analytics/
[HA-AN]: https://analytics.home-assistant.io/
[KDE-2020]: https://blog.davidedmundson.co.uk/blog/what-we-can-learn-from-plasma-telemetry/
[KDE-2024]: https://blog.davidedmundson.co.uk/blog/metrics-in-kde/
[KDE-POLICY]: https://community.kde.org/Policies/Telemetry_Policy
[LIBDNF]: https://github.com/rpm-software-management/libdnf/blob/dnf-4-master/libdnf/repo/Repo.cpp
[LIBREPO]: https://github.com/rpm-software-management/librepo/blob/master/librepo/downloader.c
[MC-README]: https://github.com/fedora-infra/mirrors-countme
[MOZ-OPTIN]: https://web.archive.org/web/2023/https://wiki.mozilla.org/Program_Management/Programs/Telemetry/Improve_Opt-in
[MOZ-PUB]: https://web.archive.org/web/2025/https://wiki.mozilla.org/Data_Publishing
[NEBULA-CC]: https://github.com/brave/brave-core/blob/master/components/p3a/constellation_helper.cc
[NEBULA-H]: https://github.com/brave/brave-core/blob/master/components/p3a/constellation_helper.h
[OHTTP]: https://www.rfc-editor.org/rfc/rfc9458.html
[ONS]: https://www.ons.gov.uk/peoplepopulationandcommunity/populationandmigration/populationestimates/methodologies/comparisonofposttabularstatisticaldisclosurecontrolmethods
[OSTREE-TIMER]: https://github.com/coreos/rpm-ostree/blob/main/src/daemon/rpm-ostree-countme.timer
[P3A-BLOG]: https://brave.com/blog/privacy-preserving-product-analytics-p3a/
[P3A-CONF]: https://github.com/brave/brave-core/blob/master/components/p3a/p3a_config.cc
[P3A-SCHED]: https://github.com/brave/brave-core/blob/master/components/p3a/scheduler.cc
[P3A-STORE]: https://github.com/brave/brave-core/blob/master/components/p3a/metric_log_store.cc
[P3A-WIKI]: https://github.com/brave/brave-browser/wiki/P3A
[POPCON]: https://popcon.debian.org/FAQ
[PRIO]: https://crypto.stanford.edu/prio/paper.pdf
[PROCHLO]: https://arxiv.org/pdf/1710.00901
[RAPPOR]: https://arxiv.org/pdf/1407.6981
[RPMOSTREE]: https://github.com/coreos/rpm-ostree/blob/main/rust/src/countme.rs
[ST-100K]: https://forum.syncthing.net/t/100k-devices/18670
[ST-CONFIG]: https://docs.syncthing.net/users/config.html
[ST-DIALOG]: https://github.com/syncthing/syncthing/blob/main/gui/default/syncthing/usagereport/usageReportModalView.html
[ST-PLAN]: https://forum.syncthing.net/t/ok-to-collect-anonymous-usage-data/123
[STAR]: https://arxiv.org/pdf/2109.10074
[TAILS]: https://tails.net/news/report_2024_08/
[TB-METRICS]: https://metrics.torproject.org/webstats-tb.html
[TBB-DEV]: https://lists.torproject.org/pipermail/tbb-dev/2018-March/000822.html
[TOR-238]: https://spec.torproject.org/proposals/238-hs-relay-stats.html
[TOR-DIR]: https://spec.torproject.org/dir-spec/extra-info-document-format.html
[TOR-MEM]: https://research.torproject.org/techreports/privacy-in-memory-2017-04-28.pdf
[TOR-REPRO]: https://metrics.torproject.org/reproducible-metrics.html
[UB-BUG]: https://bugs.launchpad.net/bugs/1993495
[UB-REPORT]: https://github.com/ubuntu/ubuntu-report
[UBUNTU]: https://ubuntu.com/blog/a-first-look-at-desktop-metrics
[WANG]: https://arxiv.org/pdf/1705.04421
[WP216]: https://ec.europa.eu/justice/article-29/documentation/opinion-recommendation/files/2014/wp216_en.pdf
