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
