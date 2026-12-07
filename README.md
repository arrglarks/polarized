# Polarized

Polarized is a desktop wormhole mapper for EVE Online. Every member keeps a full copy of a shared map as an Automerge document and syncs it with other members peer-to-peer, only over Tor, so there is no server and peers never learn each other's IP addresses. Terms are defined in [GLOSSARY.md](GLOSSARY.md) and decisions are recorded in [docs/adr/](docs/adr/).

## Crate layout

The code is a Cargo workspace under `crates/`. Each crate is added when its milestone starts; only `core` exists so far.

| Crate | Milestone | Owns | Depends on |
|---|---|---|---|
| `core` | M0 | Data model, CRDT map document, signature parser, wormhole rules. No I/O, UI or network code; never depends on Tauri, Arti or tokio networking. | — |
| `sde` | M1 | Bundled static data and the import tool; implements `core`'s static-data traits. | `core` |
| `store` | M1 | Plain-file storage under a data directory (ADR 0005). | `core` |
| `runtime` | M1 | An `Installation` with one `Member` actor per map (ADR 0007). | `core`, `store`, `net` |
| `esi` | M1 | SSO, tokens, location polling. | — |
| `app` | M1 | Tauri 2 shell and Svelte UI. Never uses `core` storage or `net` directly. | `runtime`, `esi`, `sde` |
| `net` | M2 | Framing, membership handshake, sync sessions, transport trait, Arti transport. | `core` |

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
