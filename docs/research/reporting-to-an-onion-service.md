# Sending to an onion service, and running one

Answers [#771](https://github.com/arrglarks/polarized/issues/771). Facts only, no recommendation.

- **Checked:** 2027-01-01.
- **Arti:** `Cargo.lock` pins `arti-client` and every `tor-*` crate at **0.49.0**, which is Arti **2.9.0** (1 December 2026) and still [the newest release](https://docs.rs/crate/arti-client/latest). Every Arti fact below holds for that version unless it says otherwise. Source links go to the tag `arti-v2.9.0`.
- **C Tor:** source and manual at **0.4.9.18**, the version in [Tor's own Debian repository](https://deb.torproject.org/torproject.org/dists/trixie/main/binary-arm64/Packages).
- **Measured** marks my own numbers; [how they were taken](#measurements) is at the end. They come from one fast connection and small samples.
- **Inference** marks a conclusion I drew from the sources that no source states.

## In short

| Question | Answer |
| --- | --- |
| Can the app's one Arti client dial an address outside any map, isolated? | Yes, Arti can. `Transport::dial` in this repo asks for a map ID, though. |
| Cost of one report on a circuit of its own | Measured: about 2.5 s and 45 KB. One dial in six failed and needed a retry. |
| Does each report need its own circuit? | Yes: streams on one circuit are visibly from one client. |
| What the receiver sees | The circuit, the time, the rendezvous point the client picked, and what the report says. No IP address. |
| What the guard sees | The IP address, when, and how much. It can probably tell that an onion service was used, not which. |
| Running it | C Tor is packaged for Debian on ARM. Arti has to be compiled, and the Tor Project's pages disagree about how ready it is. |
| Key | One file is the address. A copy of it restores the address; without it the address is gone for good. |
| Limits | Per circuit, or for everybody at once. Never per sender. |
| Proof of work | Stable in C Tor, experimental in Arti. The app as built can't solve it. |
| Receiver down | Measured: an error after 7 to 18 s. |

## Sending

### Dialing an address that belongs to no map

- `TorClient::connect_with_prefs` takes any address. A new `IsolationToken`, or [`StreamPrefs::new_isolation_group`][client-iso], keeps the connection off every other circuit.
- Arti keys its onion service connections by address, client keys and isolation, and treats different values as [completely independent][state-services]. "State and effort" that isn't shared includes the downloaded descriptor and the circuits used to fetch it.
- In this repo, `Transport::dial(map: MapId, to: &OnionAddr)` needs a map ID (`crates/net/src/transport.rs:44`). `ArtiTransport` keeps one token per map ID until `forget` is called (`crates/net-arti/src/lib.rs:302-304`, `:325`) and always dials port 80 (`:45`, `:310`). Nothing there checks that the address is a member of the map. There is no call for "a new token each time".
- Both the app and `polarized-headless` start Tor at launch (`crates/app/src/lib.rs:370`, `crates/headless/src/main.rs:166`), so a report needs no extra Tor client.

### What one connection costs

With a new isolation token, Arti has to ([`connect.rs`][connect]):

1. fetch the service's descriptor from a directory relay, over one circuit;
2. set up a rendezvous point, over a second circuit;
3. introduce itself at one of the service's introduction points, over a third circuit;
4. wait for the service to come to the rendezvous point.

Arti keeps a few half-built circuits ready ([3 + 1 by default][pool]), and uses each one once. Many reports in a row empty that pool.

**Time**

| | |
| --- | --- |
| Measured, new circuit | 41 successful dials: median 2.5 s, half of them between 1.7 and 3.5 s. Seven took longer than 5 s, two of those 42 s. |
| Measured, same circuit again | 0.2 to 0.3 s |
| Tor's own measurements (December 2026) | Median 0.9 to 2.6 s to download 50 KB from an onion service, depending on the location ([data][torperf]). I didn't check how much of the setup that includes |

**Traffic.** Measured, per report with a 300-byte body on a new circuit: median 29 KB in and 14 KB out (22 to 39 KB in, 6 to 25 KB out). That includes circuits Arti rebuilt for its pool meanwhile. On an existing circuit: about 2.5 KB in and 2 KB out.

**Failures.** Measured: with the service up, 8 of 49 dials on a new circuit failed, all within 3 s. In the runs where I logged the reason, the descriptor download had timed out. Arti [learns its timeouts from past circuits][timeouts]: it starts at 60 s, and here had come down to a few tenths of a second. It makes [up to 6 tries][attempts] and then gives up on the whole connection. A later dial usually worked.

### Does each report need its own circuit?

To be unlinkable, yes:

- Streams with the same isolation share a circuit. Arti keeps using an onion service circuit until [10 minutes after its last use][retain], and each use starts that time again.
- The service sees which circuit a stream came in on. In Arti, every [`StreamRequest`][req] belongs to one accepted rendezvous request. C Tor can pass a circuit number to the program behind it with [`HiddenServiceExportCircuitID`][man].
- So two reports on one circuit are known to be from one client, and two on separate circuits aren't linked by the circuit.

Separate circuits don't hide time. Five reports that arrive within seconds of each other, from a service that gets few, are linked by that alone (inference).

## What others can see

### The receiver

| It sees | Can it link two reports? |
| --- | --- |
| The circuit | Only reports on the same circuit |
| The rendezvous point: a relay the client picked, named in the [introduction message][intro] | Not by itself. Arti picks it at random for each circuit |
| The rendezvous cookie and the client's handshake key | No, both are [new for each attempt][rend] |
| When each report arrives | Yes, if few arrive, or if they come in a burst or at a regular hour |
| How long an answer takes to come back | I found no source that measures this for onion services. It includes the client's own connection, so it isn't meaningless |
| The size and content of the report | Whatever is in it |
| A proof of work, if used | It carries the effort the client spent, and no identity |

It never sees an IP address: the client's circuit ends at the rendezvous point.

If the receiver's operator is also in a map with the sender, they can see when that member comes online and when a report arrives, and compare the two (inference). That is the same kind of leftover risk ADR 0003 accepts for two maps.

### The sender's guard, and anyone watching the line

- The guard is the first relay. It sees the client's IP address, and the time and volume of its traffic, and never the address of the service. Tor clients keep the same guards for [months][param]. Today's [network settings][consensus] let a client use two at a time (`guard-n-primary-guards-to-use=2`). Reports use the same guards as the maps.
- Tor's own list of known leaks says the handshake of an onion service client is recognisable from timing and volume "[with near-zero false negatives and near-zero false positive rates][prop344]". So a guard can tell that an onion service is being used, but not which.
- C Tor [hides part of this pattern][circpad] with padding, for the first 10 cells only. In Arti, circuit padding is [experimental][arti-circpad], and the app doesn't compile it in.
- Polarized connects to onion services anyway, so a report adds no new kind of traffic, except for an installation without any maps (inference).
- Someone who watches both the sender's line and the receiver's can match the timing. Tor [doesn't defend against that][correlation].

### The directory relays

A few relays hold the service's descriptor. They don't see who asks, but one of them that knows the address can count the downloads. An address built into a public app is known to everybody, and each report on a new circuit downloads the descriptor once. So a stranger can estimate how many reports are sent (inference, from how [descriptors are stored][hsdesc]).

### Vanguards

Vanguards protect the guard from being discovered by someone who makes a client or service build many circuits. The specification says the light form "[MUST be the default for all onion service and onion client activity][vanguards]". In `arti-client` that is the Cargo feature `vanguards`. **The app doesn't enable it** (`crates/net-arti/Cargo.toml`; `cargo tree` confirms it), so its onion circuits [run without][vg-off]. This concerns the maps as they are today, not only reports. The `arti` program has it [on by default][arti-toml].

## Running the service

### Arti or C Tor

| | C Tor 0.4.9.18 | Arti 2.9.0 |
| --- | --- | --- |
| What the Tor Project says | It will be maintained [until Arti can replace it, "several more years, at the least"][arti-faq] | Mixed, see below |
| Install on Debian or a 64-bit Raspberry Pi | A package, from [Debian](https://packages.debian.org/trixie/tor) or [Tor](https://deb.torproject.org/torproject.org/dists/trixie/Release) (`amd64`, `arm64`) | [No official binaries yet][arti-readme], and not in Debian. Built with Cargo, with `onion-service-service` switched on: it isn't in the [default features][arti-toml] |
| 32-bit Raspberry Pi | Debian has `armhf`; Tor's repository doesn't | [Maintained, but not tested][arti-support]. 64-bit ARM is a "target", also without automated tests |
| Part of our own program | No, a separate process that forwards to a local port | Yes, as `crates/net-arti` does now |
| Finding out how it is doing | [`MetricsPort`][man], logs | `status_events()` in the library; the program's metrics are ["quite limited, and not stable"][arti-example] |
| One-hop service, faster but without hiding the server | [Experimental][man] | [Not supported](https://gitlab.torproject.org/tpo/core/arti/-/issues/727) |

What the Tor Project writes about onion services in Arti doesn't agree:

- [Website][arti-intro]: "proxy and onion service support are ready for use".
- [README][arti-readme]: "It can run and connect to onion services."
- [`doc/OnionService.md`][arti-os]: "suitable for testing and experimentation only". The Tor Project [updated that page on 3 December 2026][arti-os-commit] and **kept the sentence**, while removing its claims that vanguards, client authorization and rate limits are missing. Our earlier research, on `research/arti-onion-services`, called the page stale. That no longer holds for the warning.

What `OnionService.md` still counts against Arti is mostly about hiding where the service runs: no circuit padding, and little tooling for cleaning up state.

The [changelog][changelog] shows the code is still settling: 2.7.0, 2.8.0 and 2.9.0 each fixed a bug in proof of work, and 2.7.0 one that let an attacker crash a service in a debug build.

**Resources.** Measured: an Arti process with one idle service used 57 MB of memory (debug build, macOS). I have no numbers for a Raspberry Pi or for C Tor.

**Starting.** Measured: a first start downloads about 2 MB and takes 3 to 5 s, a later one 1.6 s. The service reported itself running 7 to 12 s after a start, and 2 minutes after the very first one (it called itself reachable, with some problems, after 5 s).

### The key and its backup

- The address is the public key, [encoded][onion-enc]. Whoever has the secret key is the service, and nobody can change the key behind an address.
- **C Tor:** the folder set as `HiddenServiceDir`, with [`hs_ed25519_secret_key`, `hs_ed25519_public_key` and `hostname`][ctor-keys].
- **Arti:** `<state_dir>/keystore/hss/<nickname>/ks_hs_id.ed25519_expanded_private`. The other files beside it are short-lived keys that Arti makes itself.
- Tor's [setup page][setup] advises a backup copy, but calls the file `private_key`, the name from the old version 2 services.
- The specification allows keeping the main key offline, so that a break-in only costs the address for a while. Neither supports it: [C Tor][ctor-offline], [Arti](https://gitlab.torproject.org/tpo/core/arti/-/issues/1194).
- A stolen key can't be revoked. I found no mechanism for it in the specification.

### Moving to another machine

- **Arti, measured:** I copied only `ks_hs_id.ed25519_expanded_private` into an empty state folder. The new process had the same address and reported itself running after 8 s. The first dial failed, the next three worked.
- **C Tor:** copying the key folder should do the same. I found no current official instructions and didn't test it.
- **Between the two:** Arti can [read C Tor's key folder][hss]. The command that converts the key is experimental. I found nothing for the other direction.
- **Both machines at once:** they overwrite each other's descriptor, and clients reach whichever published last. The specification [describes this][rev-counter] and points to Onionbalance instead.

### Changing the address

- Tor has no redirect from one address to another, and no way to say that an address has moved; I found none in the specification. An address built into the app changes only with a new version of the app, or if the old address still runs and tells clients the new one.
- Old versions keep dialing the old address for as long as they are in use.
- [Onionbalance][onionbalance] puts one public address in front of several machines. The public key stays on one host, and each machine behind it has a key of its own. It needs C Tor's `HiddenServiceOnionBalanceInstance` on those machines. I didn't check whether Arti can be one of them.

## Abuse

The service can't tell senders apart, so every limit in Tor applies to one circuit or to everybody together. An abuser can open a new circuit for every report.

| Limit | C Tor 0.4.9.18 ([manual][man]) | Arti 2.9.0 ([options][arti-example]) |
| --- | --- | --- |
| New clients per second, enforced by the introduction points | `HiddenServiceEnableIntroDoSDefense`, off by default; 25 per second and bursts of 200 once on | `rate_limit_at_intro`, off by default |
| Streams at once on one circuit | `HiddenServiceMaxStreams`, unlimited by default | `max_concurrent_streams_per_circuit`, 65,535 by default |
| What happens above that | Ignored, or the circuit is closed (`HiddenServiceMaxStreamsCloseCircuit`) | The circuit is closed |
| Proof of work | `HiddenServicePoWDefensesEnabled`, off by default | `enable_pow`, needs the experimental feature `hs-pow-full` |
| Requests waiting | Bounded by a queue when proof of work is on | [32][queue], further ones are dropped; 8,192 with proof of work |

- The limit per second holds for each introduction point, and a service has three by default. So 25 means up to 75 per second. I found no setting for "per hour" or "per day"; the lowest is 1 per second per introduction point.
- **Honest clients are hit too.** An introduction point over its limit answers with [the same code as for an unknown service][ctor-dos]. The client can't tell "too busy" from "down".
- The stream limit counts streams open at the same time, not in total. A client that sends one report after another on a circuit never reaches it.
- The network's default for the introduction limit is off; today's [network settings][consensus] don't change it.
- A program that uses Arti as a library can [refuse a request, or close its circuit][req], for reasons of its own. With C Tor, the program behind it can only close the connection, or close the circuit through the control port.

**Proof of work**

- It [isn't on all the time][pow]. It starts when requests pile up, puts requests in order of the effort spent, and takes requests without any last. It protects the service from overload and doesn't stop a patient sender of fake reports (inference).
- Debian builds C Tor [with the licence option it needs][debian-gpl].
- The app compiles Arti without `hs-pow-full`, so it [never solves a puzzle][pow-stub] and connects with zero effort. Under attack, its reports would be served last. Switching it on means an experimental feature, which a test in this repo forbids in general (`crates/net-arti/tests/it/boundaries.rs:28-33`, though that list doesn't name this one).

## Downtime

What a client running Arti 0.49.0 gets, measured with the service up and then stopped:

| State of the service | What the client gets | After |
| --- | --- | --- |
| Process killed, descriptor still out | `OnionServiceConnectionFailed`, sometimes `TorNetworkTimeout` | 7 to 9 s |
| Frozen: still connected, doesn't answer | `RemoteNetworkTimeout` | 15 to 18 s on a new circuit, 10 s on an open one |
| No descriptor anywhere (an address that never existed) | `OnionServiceNotFound` or `TorNetworkTimeout` | about 2 s |
| Up, but the descriptor download failed | `TorNetworkTimeout` or `OnionServiceNotFound` | about 2 to 3 s |

- **One failure doesn't prove that the service is down.** The last two rows look the same.
- `ArtiTransport::dial` turns every error into `ConnectionRefused` and keeps the original inside it (`crates/net-arti/src/lib.rs:312`).
- Timeouts depend on what Arti has learned. Right after a first start they can be much longer: it begins at 60 s per step and makes up to 6 tries.
- A descriptor is valid for [3 hours][ipt-life] and replaced every [1 to 2 hours][reupload] (the same times in [C Tor][ctor-upload]). After a shutdown, clients move from the first row to the third within about 3 hours. I didn't wait to see that.
- Measured: back within about 10 to 20 s of a restart.
- Nobody tells the client when the service is back. It has to try again. Nothing is stored on the way: a report that isn't delivered is lost unless the sender keeps it.
- A connection that was accepted doesn't mean the report was stored. Only an answer from the receiver shows that.

## What I couldn't find or verify

- Whether a receiver can link two circuits by response time. No source found.
- Memory and processor use on a Raspberry Pi, and anything about C Tor by measurement.
- An official statement recommending Arti or C Tor for running an onion service in production.
- Current official instructions for moving a version 3 service to another machine.
- How often dials fail on ordinary home connections. My failure rate comes from one fast line and many dials in a row.

## Questions this raises for later tickets

**How reports are split and timed ([#774](https://github.com/arrglarks/polarized/issues/774))**

1. Each report on a circuit of its own costs about 45 KB and a few seconds. How many per week is that worth?
2. Separate circuits don't hide timing. How far apart do one installation's reports have to be, and can sending wait for hours or days when the app is often closed?
3. About one dial in six failed here. What is kept on disk until a report gets through, and how often is it tried?
4. If the answer gets lost after the receiver stored the report, the client sends it again. Is counting it twice acceptable, or does a report carry a random number, used once, to spot that?
5. The maintainer may be in a map with the sender. Do reports have to avoid the moments when a member comes online?

**How the receiver runs ([#775](https://github.com/arrglarks/polarized/issues/775))**

6. Arti inside a program of our own, or C Tor in front of one? The first needs no second process, the second has packages and proof of work.
7. Tor can only cap everybody together, so a flood also shuts out honest reports. Is losing them acceptable, and is the cap in Tor, in the receiver, or both?
8. Where is the key backed up, and who has it? Losing it means a new app version for everybody.
9. Does the app get one address, or a second one in reserve? Can the old address announce a new one?
10. Anyone can estimate the number of reports from descriptor downloads. Does that matter, when the totals are public anyway?

**Outside these tickets**

11. The app runs its maps' onion services without vanguards, against the specification. Should `crates/net-arti` switch the feature on?

## Measurements

A throwaway program, not in this repo, with `arti-client` 0.49.0 and the same Cargo features as `crates/net-arti`. One process ran an onion service, another dialed it with a new `IsolationToken` each time, sent 300 bytes and waited for an answer. I also dialed one of the Tor Project's public onion sites. Both ran on one Mac on a fast connection on 2027-01-01, as debug builds.

- **Bytes** are the process's total from `nettop`, from just before the dial until 3 s after the answer, so they include Arti's background traffic. The figures come from 12 dials.
- The failure rate covers all dials on a new circuit while the service was up and hadn't been frozen or moved.
- **Killed** means `SIGKILL`. **Frozen** means `SIGSTOP`, which leaves the connections open, as a hung machine would. I didn't test a power cut.
- I left out the dials made in the minutes after a first freeze of about 3 minutes: 8 of 12 failed. I don't know whether the service hadn't recovered yet or the client's timeouts were too short.

[client-iso]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/arti-client/src/client.rs#L865-877
[state-services]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsclient/src/state.rs#L126-148
[retain]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsclient/src/state.rs#L80-104
[connect]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsclient/src/connect.rs#L450-516
[pool]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-circmgr/src/hspool/pool.rs#L35-40
[timeouts]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-circmgr/src/timeouts/pareto.rs#L375-398
[attempts]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-circmgr/src/config.rs#L286-291
[req]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsservice/src/req.rs#L210-292
[queue]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsservice/src/pow.rs#L30-42
[pow-stub]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsclient/src/pow/v1_stub.rs
[vg-off]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-circmgr/src/hspool.rs#L951-964
[ipt-life]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsservice/src/ipt_mgr.rs#L21-29
[reupload]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-hsservice/src/publish/reactor.rs#L879-887
[arti-circpad]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/tor-proto/Cargo.toml#L73
[arti-toml]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/arti/Cargo.toml#L20
[arti-example]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/crates/arti/src/arti-example-config.toml#L706-740
[arti-readme]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/README.md#L61-79
[arti-support]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/doc/SupportPolicy.md#cpu-architectures
[arti-faq]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/web/docs/FAQs.md#L24-28
[arti-intro]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/web/docs/intro.md#L17-20
[arti-os]: https://gitlab.torproject.org/tpo/core/arti/-/blob/main/doc/OnionService.md
[arti-os-commit]: https://gitlab.torproject.org/tpo/core/arti/-/commit/54c40e97e
[changelog]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/CHANGELOG.md
[hss]: https://gitlab.torproject.org/tpo/core/arti/-/blob/arti-v2.9.0/doc/hss.md
[man]: https://gitlab.torproject.org/tpo/core/tor/-/blob/tor-0.4.9.18/doc/man/tor.1.txt#L3201
[ctor-keys]: https://gitlab.torproject.org/tpo/core/tor/-/blob/tor-0.4.9.18/src/feature/hs/hs_service.c#L101-103
[ctor-offline]: https://gitlab.torproject.org/tpo/core/tor/-/blob/tor-0.4.9.18/src/feature/hs/hs_service.c#L1985
[ctor-upload]: https://gitlab.torproject.org/tpo/core/tor/-/blob/tor-0.4.9.18/src/feature/hs/hs_service.h#L34-36
[ctor-dos]: https://gitlab.torproject.org/tpo/core/tor/-/blob/tor-0.4.9.18/src/feature/hs/hs_intropoint.c#L726-737
[debian-gpl]: https://sources.debian.org/src/tor/0.4.9.15-0%2Bdeb13u1/debian/rules/#L43
[torperf]: https://metrics.torproject.org/torperf.csv?start=2026-12-01&end=2026-12-30&server=onion&filesize=50kb
[consensus]: https://collector.torproject.org/recent/relay-descriptors/consensuses/
[param]: https://spec.torproject.org/param-spec.html
[intro]: https://spec.torproject.org/rend-spec/introduction-protocol.html
[rend]: https://spec.torproject.org/rend-spec/rendezvous-protocol.html
[hsdesc]: https://spec.torproject.org/rend-spec/hsdesc.html
[onion-enc]: https://spec.torproject.org/rend-spec/encoding-onion-addresses.html
[rev-counter]: https://spec.torproject.org/rend-spec/revision-counter-mgt.html
[circpad]: https://spec.torproject.org/padding-spec/circuit-level-padding.html#hiding-circ-setup
[vanguards]: https://spec.torproject.org/vanguards-spec/index.html
[pow]: https://spec.torproject.org/hspow-spec/common-protocol.html
[prop344]: https://spec.torproject.org/proposals/344-protocol-info-leaks.html
[correlation]: https://support.torproject.org/about-tor/security/attacks-on-onion-routing/
[setup]: https://community.torproject.org/onion-services/setup/
[onionbalance]: https://onionservices.torproject.org/apps/base/onionbalance/tutorial/
