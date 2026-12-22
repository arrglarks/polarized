# Polarized

Polarized is a desktop wormhole mapper for EVE Online. Every member keeps a full copy of a shared map as an Automerge document and syncs it with other members peer-to-peer, only over Tor, so there is no server and peers never learn each other's IP addresses. Terms are defined in [GLOSSARY.md](GLOSSARY.md) and decisions are recorded in [docs/adr/](docs/adr/).

## Installation

Polarized runs on Linux, macOS and Windows. The [Releases page](https://github.com/arrglarks/polarized/releases) has prebuilt downloads for x86_64 Linux, Apple Silicon Macs and x86_64 Windows; on anything else, including Intel Macs, [build it from source](#build-from-source).

### Linux (x86_64): download the AppImage

Download `Polarized_<version>_amd64.AppImage` from the latest release, then make it executable and run it:

```sh
chmod +x Polarized_*_amd64.AppImage
./Polarized_*_amd64.AppImage
```

The AppImage needs nothing installed apart from a running Secret Service provider for logins (see [Running](#running)). If it won't start because FUSE is missing, install `libfuse2` (on Ubuntu 24.04 and newer, `libfuse2t64`), or run it with `--appimage-extract-and-run`. The release also has a `.deb` for Debian and Ubuntu and an `.rpm` for Fedora and openSUSE, which you can install with your package manager instead.

### macOS (Apple Silicon): download the .dmg

Download `Polarized_<version>_aarch64.dmg` from the latest release, open it and drag Polarized to Applications.

The app isn't notarized by Apple, so macOS blocks the first launch. To allow it, try to open Polarized once, then go to System Settings > Privacy & Security and click **Open Anyway**. Or remove the download's quarantine flag in a terminal:

```sh
xattr -d com.apple.quarantine /Applications/Polarized.app
```

After an update, macOS may ask again whether Polarized can use the keychain, where it keeps your logins: the app's signature is different in each build.

### Windows (x86_64): download the installer

Download `Polarized_<version>_x64-setup.exe` from the latest release and run it. The installer isn't signed, so SmartScreen may warn about it; choose **More info** > **Run anyway**.

### Build from source

#### Prerequisites

- [Rust](https://rustup.rs/) 1.92 or newer.
- [Node.js](https://nodejs.org/) with npm (CI uses Node 24).
- Tauri's system dependencies for your platform ([details](https://v2.tauri.app/start/prerequisites/)):
  - **Linux (Debian/Ubuntu):**
    ```sh
    sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
    ```
  - **macOS:** the Xcode Command Line Tools (`xcode-select --install`).
  - **Windows:** the Microsoft C++ Build Tools ("Desktop development with C++") and WebView2, which Windows 10 (1803 and later) and Windows 11 already include.

#### Build and install

```sh
git clone https://github.com/arrglarks/polarized.git
cd polarized
npm ci --prefix crates/app/ui
cd crates/app
npm --prefix ui exec -- tauri build
```

The build creates installers for your platform under `target/release/bundle/`: `.deb`, `.rpm` and `.AppImage` on Linux, `.app` and `.dmg` on macOS, and `.msi` and `.exe` (NSIS) on Windows. Install one of them the usual way, or run the binary `target/release/polarized` (`polarized.exe` on Windows) directly.

### Running

- Polarized keeps its data in the OS's app data directory under `io.github.arrglarks.polarized`. On Linux that's `~/.local/share/io.github.arrglarks.polarized`, on macOS `~/Library/Application Support/io.github.arrglarks.polarized`, and on Windows `%APPDATA%\io.github.arrglarks.polarized`.
- Logging in a character opens EVE SSO in your default browser, which then redirects to `http://localhost:52746/callback`. No other program can be using port 52746 during a login.
- On Linux, logins are kept in the Secret Service, so a provider such as GNOME Keyring, KWallet, or KeePassXC (with Secret Service integration enabled) has to be running and unlocked. Desktops like GNOME and KDE start one; tiling window managers such as Hyprland, Sway and i3 usually don't. To check for one, run `busctl --user list | grep org.freedesktop.secrets`. If nothing is listed, logging in fails and the character isn't logged in. Start a provider, then log in again; you don't need to restart Polarized.
- To use your own EVE developer application instead of Polarized's registered one, set `POLARIZED_SSO_CLIENT_ID` when you build or run the app. The application needs the callback URL above and the location scopes.

## Running an always-on member

A member who opens Polarized while nobody else in the map is online gets nothing new. An **always-on member** closes that gap: `polarized-headless`, an installation with no UI on a machine that stays on (a VPS, a Raspberry Pi, a home server), which keeps every map it belongs to running over Tor. It is an ordinary member, not a relay or a server ([ADR 0001](docs/adr/0001-always-on-member-not-relay.md)): it can read the map like any member, and nothing in an invite marks it. It never tracks characters, records jumps, creates maps or starts a re-base. It runs on Linux (x86_64 and aarch64) and serves ungated maps only for now.

### Install

Download `polarized-headless-<version>-linux-x86_64.tar.gz` or `-linux-aarch64.tar.gz` (a Raspberry Pi with a 64-bit OS) from the [latest release](https://github.com/arrglarks/polarized/releases/latest). It needs glibc 2.35 or newer: Ubuntu 22.04+, Debian 12+ or Raspberry Pi OS Bookworm. The tarball holds the binary, the example unit below, this section of the README and the license notices:

```sh
tar -xzf polarized-headless-*-linux-*.tar.gz
cd polarized-headless-*/
sudo install polarized-headless /usr/local/bin/
```

Or build it on the box (no Tauri, Node or webview libraries needed, only Rust 1.92 or newer and a C compiler):

```sh
git clone https://github.com/arrglarks/polarized.git
cd polarized
cargo build --release -p polarized-headless
sudo install target/release/polarized-headless /usr/local/bin/
```

### Run it as a service

[`crates/headless/systemd/polarized-headless.service`](crates/headless/systemd/polarized-headless.service) is an example unit. It runs as a dedicated `polarized` user with its data in `/var/lib/polarized`:

```sh
sudo useradd --system --home-dir /var/lib/polarized --shell /usr/sbin/nologin polarized
sudo cp crates/headless/systemd/polarized-headless.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now polarized-headless
journalctl -u polarized-headless -f
```

The log shows Tor's bootstrap progress, each peer's state changes, syncs, and peers that refuse to sync, with the reason. On SIGTERM (`systemctl stop`) it compacts every map and says goodbye to its peers within about 5 seconds.

### Join maps and make invites

Every subcommand takes `--data-dir <path>`. Without it the data directory is `$STATE_DIRECTORY` (set by the unit's `StateDirectory=`), else `$XDG_DATA_HOME/polarized-headless`, else `~/.local/share/polarized-headless`. That is never the desktop app's directory, so one machine can run both, as two separate members. For the unit above, run the subcommands as its user:

```sh
alias pzh='sudo -u polarized polarized-headless --data-dir /var/lib/polarized'
pzh join '<invite>'        # an invite to an ungated map, from any of its members
pzh list                   # each map's ID, name, epoch, peers with their state, and last sync
pzh invite 'Home chain'    # an invite listing this box's onion address first
pzh leave 'Home chain'
```

A map is named by its ID or, when no other map has it, its name. `join` refuses an invite to a gated map without writing anything.

Hand out invites made by the box with `invite`, or have members paste one into the app: each lists the box's onion address first, so a new member reaches the box even when nobody else is online.

**While the service runs**, `join`, `leave`, `list` and `invite` go to it over a Unix socket in the data directory (`control.sock`, readable only by its user and root), and take effect at once: no restart is needed. **When it doesn't run**, they open the data directory themselves (with Tor off) and close it again; `list` then can't show peers' states or syncs, which are only known while it runs.

## Crate layout

The code is a Cargo workspace under `crates/`. Each crate is added when its milestone starts; `core`, `sde`, `sde-import`, `store`, `runtime`, `net`, `net-arti`, `esi`, `eve-scout`, `app` and `headless` exist so far.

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
| `headless` | M3 | `polarized-headless`: the always-on member, with no UI (ADR 0001). | `runtime`, `net-arti` |

## License

Polarized's own code is under the [MIT License](LICENSE). The license covers that code only: CCP's data and images stay under CCP's [Developer License Agreement](https://developers.eveonline.com/license-agreement), which allows non-commercial use only. The other third-party data and images Polarized includes are under their own terms, in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES).

## Static data

`sde` bundles static game data generated from CCP's Static Data Export and Wanderer's wormhole statics and spawn classes (MIT). Their notices are in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES). Polarized is non-commercial and must stay free, as CCP's Developer License Agreement requires.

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

End-to-end tests in `e2e/` drive the real app on Linux (on a Mac, see `scripts/e2e-linux.sh` below). They need Xvfb, `webkitgtk-webdriver` (older releases: `webkit2gtk-driver`) and `cargo install tauri-driver --version 2.1.0 --locked`; then `npm ci --prefix e2e && npm --prefix e2e run e2e` builds the app with the test-only `e2e` feature and runs them, saving screenshots to `e2e/screenshots/` (or `$E2E_SCREENSHOTS`).

`scripts/ci.sh` runs both Linux CI jobs locally, in CI's order, end-to-end tests included (`--no-e2e` skips them).

On a Mac, run them in a Linux container instead: with [OrbStack](https://orbstack.dev) installed and running, `scripts/e2e-linux.sh` builds an image with CI's end-to-end toolchain (`e2e/Dockerfile`), builds the app in it and runs the tests, saving screenshots to `e2e/screenshots/`. `scripts/e2e-linux.sh --ci` runs `scripts/ci.sh` there instead. The checkout is copied into a Docker volume, so the Mac's `target/` and `node_modules` are left alone; Rust builds, the cargo registry and the npm cache persist in volumes between runs. The image is native arm64 on Apple silicon, while CI builds x86_64. `scripts/e2e-linux.sh --clean` deletes the checkout's build volume, and those of checkouts that no longer exist.

The UI's TypeScript bindings, `crates/app/ui/src/lib/bindings.ts`, are generated from the Rust commands and events and committed. After changing any of them, regenerate the file with `POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test bindings`; CI fails while it is out of date.
