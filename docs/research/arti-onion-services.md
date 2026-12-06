# Arti onion-service features in the current release

Answers ticket #14. Re-verifies the Arti facts in `docs/handoff.md` §2.1 and the state-directory rule in §6.4.

- **Checked:** 2026-12-06
- **Version checked:** `arti-client` **0.49.0** (published to crates.io 2026-12-01; the latest non-yanked version), which ships with Arti **2.9.0** (released 1 December 2026). All `tor-*` sub-crates read here are also 0.49.0.
- **Sources:** the published crate tarballs from crates.io (`Cargo.toml`, `README.md` and `src/`), the Arti `CHANGELOG.md` and `doc/` folder on `main` at gitlab.torproject.org (tpo/core/arti). Each claim below names the file it comes from.

## Summary

| Question | Answer in 0.49.0 | Changed since handoff? |
| --- | --- | --- |
| `onion-service-client`, `onion-service-service` | Stable Cargo features (part of `full`) | No |
| Restricted discovery | Experimental (`restricted-discovery`) | No |
| Proof-of-work (`hs-pow-full`) | Experimental | No |
| `rustls` | Works, but it isn't the default; also needs `default-features = false` and a rustls `CryptoProvider` installed by the app | Adds caveats |
| `static-sqlite` | Bundles SQLite via `rusqlite/bundled` and doesn't pull in OpenSSL | No |
| Stable onion address | Keys live in `<state_dir>/keystore`, keyed by the service **nickname** | n/a |
| Bootstrap progress | `TorClient::bootstrap_events()` stream of `BootstrapStatus` (`as_frac()`, `ready_for_traffic()`, `blocked()`, `Display`) | n/a |

## 1. Running and connecting to onion services: stable

`arti-client-0.49.0/Cargo.toml.orig`, `[features]`:

- `onion-service-client = ["tor-hsclient", "tor-hscrypto"]`
- `onion-service-service = ["tor-hsservice", "tor-hscrypto", "tor-persist/state-dir", "keymgr"]`
- Both are listed in `full`, and the comment above `full` says it turns on every feature *except* experimental, testing-only and non-additive ones. Neither depends on `__is_experimental`.
- The crate README lists both under "Additive features", not under "Experimental and unstable features".
- `vanguards` is also in `full`, so it's stable too. It matters for running a service (see §7).

API: `TorClient::launch_onion_service(OnionServiceConfig)` (gated only on `onion-service-service`) returns `(Arc<RunningOnionService>, impl Stream<Item = RendRequest>)`. `tor_hsservice::handle_rend_requests` turns those into `StreamRequest`s (`arti-client-0.49.0/src/client.rs`, around line 1989).

**Caveat on "stable":** the Cargo feature is stable, but Arti's own docs still warn about using it:

- `doc/OnionService.md` (on `main`) says onion service support is "**suitable for testing and experimentation only**". That page is clearly out of date, though. It is dated "February 2024" and claims there is no client authorization, no vanguards and no proof-of-work, and all three now exist in 0.49.0. Treat it as stale, not as the current status.
- `web/docs/guides/capability-limitations.md` says "Full security features are not yet supported" and links to the "Onion Services: Improved Security" issue label.
- The 2.9.0 changelog has a **breaking change** for us: "In `tor-cell`, the API for the `Begin` cell type has changed somewhat. This will affect `arti-client` users who implement onion services via `TorClient`." ([!4421]) Expect small API churn between monthly releases, even in stable features. Pin an exact version.

## 2. Restricted discovery (client authorization): still experimental

- Service side: `arti-client` has `restricted-discovery = ["onion-service-service", "tor-hsservice/restricted-discovery", "__is_experimental"]`, and it is listed in `experimental`, not `full`. (Inside `tor-hsservice` the feature itself is plain, but the `arti-client` feature that exposes it is marked experimental.)
- Config lives in `OnionServiceConfig.restricted_discovery` (`static_keys` or `key_dirs`) and is reloaded live if `watch_configuration` is true (`tor-hsservice-0.49.0/src/config/restricted_discovery.rs`).
- **Hard limit:** `MAX_RESTRICTED_DISCOVERY_CLIENTS = 160`. The module docs say it only suits services with "a known set of no more than" that many users. That's enough for a corp map, but each peer's service would need every other member's key, so it caps map size at about 160 peers.
- Client side: when connecting, `TorClient` automatically looks up a `HsClientDescEncKeypair` for the target `HsId` in its keystore, using only the stable `onion-service-client` and `keymgr` code paths (`client.rs`, around line 1656). But the helpers that **create** or manage those keys (`generate_service_discovery_key`, `rotate_…`, `insert_…`, `get_…`) all need `experimental-api`.
- `doc/hsc.md`: the `arti hsc` CLI for these keys is also "an experimental subcommand".

## 3. Onion-service proof-of-work: still experimental

- `hs-pow-full = ["tor-hsclient?/hs-pow-full", "tor-hsservice?/hs-pow-full", "__is_experimental"]`, listed in `experimental`.
- It's being actively fixed: 2.9.0 fixed a PoW rendezvous-queue eviction bug ([#2746]), and 2.7.0 and 2.8.0 each fixed a low-severity PoW issue (CHANGELOG).
- Service config fields `enable_pow` and `pow_rend_queue_depth` exist in `tor-hsservice` `OnionServiceConfig`. `enable_pow` can't be changed while the service runs (TODO #2082).

## 4. `rustls` and `static-sqlite`: still the right choices, with caveats

From `arti-client-0.49.0/Cargo.toml.orig` and the sub-crates' manifests:

- **Default features are `["tokio", "native-tls", "compression"]`.** Adding `rustls` alone does *not* drop native-tls. To avoid OpenSSL you need `default-features = false` and then add `tokio`, `rustls`, `compression` (optional), `static-sqlite`, `onion-service-client` and `onion-service-service` back yourself.
- `rustls = ["tor-rtcompat/rustls", "__is_nonadditive"]`. It's non-additive, so it's not in `full`. In `tor-rtcompat`, `rustls` pulls `rustls` 0.23 with `default-features = false`, so **no crypto provider is compiled in**.
- **New requirement:** `tor-rtcompat-0.49.0/src/impls/rustls.rs` says "The application is responsible for calling `CryptoProvider::install_default()` before constructing `TlsProvider`. If they do not, rustls will fail, and arti will not run." It recommends **aws-lc-rs** (faster, supports hybrid post-quantum handshakes, and its licence problem was fixed in March 2026). `ring` is the other built-in option. aws-lc-rs builds C/assembly code: it doesn't need OpenSSL, but it does need a C toolchain (and CMake and NASM on some Windows setups). `ring` is the lighter choice if that causes trouble in CI.
- `static-sqlite = ["tor-dirmgr/static", "__is_nonadditive"]`, and `tor-dirmgr`'s `static = ["rusqlite/bundled", …]`. SQLite is compiled from source into the binary on every OS, with no system SQLite needed. Lockfile: `rusqlite` 0.41.1.
- **Avoid `static`** (as opposed to `static-sqlite`). The README warns: "this feature will include a dependency on native-tls, even if you weren't planning to use native-tls". In `tor-rtcompat`, `static` turns on `native-tls-crate?/vendored`, which means vendored OpenSSL.
- `compression` (default) "Requires a C compiler" (README) and pulls xz and zstd in `tor-dirmgr`. That's fine, since we'll need a C toolchain anyway.

Suggested dependency line:

```toml
arti-client = { version = "=0.49.0", default-features = false, features = [
  "tokio", "rustls", "static-sqlite", "compression",
  "onion-service-client", "onion-service-service",
] }
rustls = { version = "0.23", default-features = false, features = ["aws_lc_rs"] } # or "ring"
# at startup, before creating TorClient:
# rustls::crypto::aws_lc_rs::default_provider().install_default()
```

## 5. Keeping the onion address the same across restarts

- `TorClientConfigBuilder::from_directories(state_dir, cache_dir)` (`arti-client-0.49.0/src/config.rs`, line 799) sets `storage.state_dir` and `storage.cache_dir`. Point both inside the Tauri app data directory, for example `<app_data>/tor/state` and `<app_data>/tor/cache`.
- With the default (native) keystore, keys are stored at `state_dir.join("keystore")` (`client.rs`, around line 323, `create_keymgr`). On first launch the service generates its identity key (`HsIdKeypair`) there, and on later launches it **loads it from there**. The address is derived from that key.
- Keys are looked up by the service **nickname** (`OnionServiceConfig.nickname`: "The nickname used to look up this service's keys, state, configuration, etc.", `tor-hsservice` `config.rs`). **Use a fixed nickname** (for example `"polarized"`). Changing it means a new identity and so a new onion address.
- `launch_onion_service` also passes the client's `state_directory` to the service (`client.rs`, around line 2031), so replay logs, introduction-point state and similar data persist in the same place.
- Read the address back with `RunningOnionService::onion_address() -> Option<HsId>` (`tor-hsservice-0.49.0/src/lib.rs`, line 418).
- Supplying your own key instead (`launch_onion_service_with_hsid`) needs `experimental-api`. Letting Arti generate and persist the key is the stable route.
- Arti enforces permissions on these directories (`storage.permissions: Mistrust`). It will refuse a state directory that other users can write to. Check this on each OS's app data path.
- There's an `ephemeral-keystore` feature, but it's experimental. Don't use it, because we *want* persistence.
- Removing the identity key from the keystore now properly stops the service publishing under the old identity (fixed in 2.8.0, [#2065]). This matters if we ever "reset identity".

## 6. Bootstrap time and progress events

- **Duration:** none of the sources checked give a figure. The handoff's "a few to ~30 seconds" comes from somewhere else and still needs measuring in M2. Bootstrap mostly means downloading directory information (`BootstrapStatus::as_frac()` weights directory progress at 85% and connection progress at 15%). Directory data is cached in `cache_dir`, so later starts should be faster than the first.
- **Events:** `TorClient::bootstrap_events() -> BootstrapEvents` is a `Stream` of `BootstrapStatus` that updates "whenever the client's status changes". It may skip intermediate values but always gives the latest (`client.rs`, line 2314). `bootstrap_status()` returns a one-off snapshot.
- `BootstrapStatus` (`arti-client-0.49.0/src/status.rs`) has:
  - `as_frac() -> f32` (0.0 to 1.0, for a progress bar)
  - `ready_for_traffic() -> bool`
  - `blocked() -> Option<Blockage>`, with `kind()` and `message()` (to show "stuck: …" in the UI)
  - a `Display` implementation meant for people to read.
- Pattern: `TorClient::builder().config(cfg).create_unbootstrapped()`, subscribe to `bootstrap_events()`, forward each status to the webview as a Tauri event, then call `client.bootstrap().await`.
- The onion service has its own status as well: `RunningOnionService::status_events()` streams `OnionServiceStatus` (`State`: `Shutdown`, `Bootstrapping`, `DegradedReachable`, `DegradedUnreachable`, `Running`, `Recovering`, `Broken`). "Tor bootstrapped" and "our onion address is reachable" are two separate stages to show in the UI.

## 7. Other things worth knowing

- `vanguards` is a stable feature (in `full`). It protects onion services against guard-discovery attacks. Consider enabling it.
- Releases come monthly and lower-level crates break APIs often (see 2.9.0 "Breaking changes in lower-level crates"). Pin `=0.49.0` and upgrade on purpose.
- The `ctor-keystore` feature was removed from `arti-client` in 2.7.0. Its functionality now comes in with `onion-service-service`, so it doesn't affect us.

## Sources

- crates.io API, `https://crates.io/api/v1/crates/arti-client` (max_stable_version 0.49.0, 2026-12-01)
- `arti-client-0.49.0.crate`: `Cargo.toml.orig`, `README.md`, `src/client.rs`, `src/config.rs`, `src/status.rs`
- `tor-rtcompat-0.49.0.crate`: `Cargo.toml.orig`, `src/impls/rustls.rs`
- `tor-dirmgr-0.49.0.crate`: `Cargo.toml.orig`
- `tor-hsservice-0.49.0.crate`: `Cargo.toml.orig`, `src/config.rs`, `src/config/restricted_discovery.rs`, `src/lib.rs`, `src/status.rs`
- `tor-hsclient-0.49.0.crate`: `src/keys.rs`
- gitlab.torproject.org tpo/core/arti `main`: `CHANGELOG.md` (2.9.0, 2.8.0, 2.7.0 sections), `doc/OnionService.md`, `doc/hss.md`, `doc/hsc.md`, `web/docs/guides/capability-limitations.md`
- Rendered API docs: https://docs.rs/arti-client/0.49.0/arti_client/
