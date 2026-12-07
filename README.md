# Polarized

Polarized is a desktop wormhole mapper for EVE Online. Every member keeps a full copy of a shared map as an Automerge document and syncs it with other members peer-to-peer, only over Tor, so there is no server and peers never learn each other's IP addresses. Terms are defined in [GLOSSARY.md](GLOSSARY.md) and decisions are recorded in [docs/adr/](docs/adr/).

## Crate layout

The code is a Cargo workspace under `crates/`. Each crate is added when its milestone starts; `core`, `sde`, `sde-import`, `store`, `runtime` and `app` exist so far.

| Crate | Milestone | Owns | Depends on |
|---|---|---|---|
| `core` | M0 | Data model, CRDT map document, signature parser, wormhole rules. No I/O, UI or network code; never depends on Tauri, Arti or tokio networking. | — |
| `sde` | M1 | Bundled static data; implements `core`'s static-data traits. | `core` |
| `sde-import` | M1 | Developer tool that regenerates `sde`'s bundled data. Not shipped. | `sde` |
| `store` | M1 | Plain-file storage under a data directory (ADR 0005). | `core` |
| `runtime` | M1 | An `Installation` with one `Member` actor per map (ADR 0007). | `core`, `store`, `net` |
| `esi` | M1 | SSO, tokens, location polling. | — |
| `app` | M1 | Tauri 2 shell and Svelte UI. Never uses `core` storage or `net` directly. | `runtime`, `esi`, `sde` |
| `net` | M2 | Framing, membership handshake, sync sessions, transport trait, Arti transport. | `core` |

## Static data and licences

`sde` bundles static game data generated from CCP's Static Data Export and Wanderer's wormhole statics (MIT). Their notices are in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES). Polarized is non-commercial and must stay free, as CCP's Developer License Agreement requires.

To regenerate `crates/sde/data/static.tsv`, run `cargo run --release -p polarized-sde-import` and follow its usage message.

## Development

On Linux, install [Tauri's system libraries](https://v2.tauri.app/start/prerequisites/#linux) first (`libwebkit2gtk-4.1-dev` and friends). The UI needs Node and npm.

```sh
npm ci --prefix crates/app/ui
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm --prefix crates/app/ui run check
npm --prefix crates/app/ui test
```

Run the app with hot reload from `crates/app`:

```sh
cd crates/app
npm --prefix ui exec -- tauri dev
```

End-to-end tests in `crates/app/e2e/` drive the real app (Linux only). They need Xvfb, `webkit2gtk-driver` and `cargo install tauri-driver --version 2.1.0 --locked`; then `npm ci --prefix crates/app/e2e && npm --prefix crates/app/e2e run e2e` builds the app with the test-only `e2e` feature and runs them, saving screenshots to `crates/app/e2e/screenshots/` (or `$E2E_SCREENSHOTS`).

The UI's TypeScript bindings, `crates/app/ui/src/lib/bindings.ts`, are generated from the Rust commands and events and committed. After changing any of them, regenerate the file with `POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test bindings`; CI fails while it is out of date.
