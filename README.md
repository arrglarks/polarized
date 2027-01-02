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
- Tauri's system dependencies for your platform ([details](https://v2.tauri.app/start/prerequisites/)), and on Linux ALSA's (`libasound2-dev`):
  - **Linux (Debian/Ubuntu):**
    ```sh
    sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev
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
- Polarized asks GitHub shortly after it starts, and then once a day, whether a new version is out, and shows a message with a link to it. It doesn't download anything. The request goes straight to GitHub, not over Tor, so GitHub sees your IP address and the version you run, and nothing about your maps or characters. To switch it off, untick **Check for new versions** under **Polarized** in Settings.
- Polarized shows the recent kills on your maps' systems, from [zKillboard](https://zkillboard.com). Members of a map pass them on to each other. When no other member of one of your maps is reading zKillboard's public feed of kills, Polarized reads the feed itself, starting with the last 3 hours. It doesn't for a gated map while you have no character switched on for it. It holds the kills in memory only. The requests go straight to zKillboard, not over Tor, so zKillboard sees your IP address and the version you run. They are the same whatever is on your maps, so they say nothing about your maps or characters. To switch it off, set **From zKillboard** to **Off** under **Kills** in Settings: Polarized then never contacts zKillboard and shows no kills, but still passes on the ones other members send.
- Polarized reads the jumps of your characters from the chat logs that EVE writes on this computer, so that a jump into J-space is on the map within about a second. [EVE's logs](#eves-logs) says what it reads, what leaves your computer and how to switch it off.
- A kill near one of your online characters gives a warning: a notice on the map, a short sound and, while you are in another window, a desktop notification. macOS asks whether Polarized may send notifications when it has the first one; if you refuse, the notice and the sound still work. To switch off the sound or the notification, untick it under **Kills** in Settings. On Linux the sound goes through ALSA, so with PipeWire or PulseAudio their ALSA plugin has to be installed (`pipewire-alsa` or `libasound2-plugins` on Debian and Ubuntu), as it is on most desktops.
- To use your own EVE developer application instead of Polarized's registered one, set `POLARIZED_SSO_CLIENT_ID` when you build or run the app. The application needs the callback URL above, the location scopes and `publicData`.

### EVE's logs

The EVE client writes each chat channel to a file, and in the one for Local it notes every system your character arrives in. Polarized takes your characters' jumps from there. A jump into known space or Thera still waits for EVE's servers, for up to 30 seconds, as the log doesn't tell it from a pod death or a clone jump. Without a log it can use, such as when EVE runs on another computer or doesn't log chat, it takes them from EVE's servers, which are a few seconds slower. The **Characters** menu shows which it is for each online character, and why.

**What is read.** About twice a second Polarized looks for something new in the Local chat log of each character logged in to it.

- It uses only the lines whose sender is the EVE client itself and that say where the character arrived. Players' messages are in the same file, so they are read too, but they are dropped at once: Polarized never shows, stores or sends them, and never puts them in an error message or its own log.
- It finds that file by listing the names in EVE's `Chatlogs` folder. The names are translated, so they don't tell which file is Local's. Polarized therefore also opens the logs of those characters' other channels, private ones included, and reads the first 512 bytes, which name the channel and end before the first message. It starts with the newest file and stops at the first one that is Local's; after that it looks only at newer ones.
- It never opens the logs of characters that aren't logged in to it, files that OneDrive or iCloud keeps online only, or the combat and other logs in `Gamelogs`.
- Settings shows the folder, under **EVE's logs**. On Windows it is `EVE\logs` in your Documents. On Linux it is `EVE/logs` in the Documents of Steam's, Lutris's or Wine's own prefix, or in your own Documents; to find Steam's, Polarized reads Steam's list of library folders. If yours is elsewhere, click **Choose folder…**, and only that folder is read.

**What leaves your computer.** Only the jump, with its time, and the system your character is in. They go to the members of the maps the character is switched on for, just as when they come from EVE's servers. After a jump Polarized also asks EVE's servers sooner than usual where the character is, and that request says nothing about the log. Polarized itself stores the jump in the map and, in its settings, your choices about the logs, such as the folder's path, and which notices about them you have seen.

**What CCP says.** CCP approves no third-party tool, Polarized included, so you use it at your own risk. It has no published rule for or against reading chat logs, but it openly tolerates tools that do: its developer site lists one that follows them live ([#527](https://github.com/arrglarks/polarized/issues/527) has the sources).

**Switching it on or off.** Untick **Map jumps from EVE's logs** under **EVE's logs** in Settings, and Polarized opens none of these files or folders any more. On Windows and Linux it is on by default. On a Mac it is off, and Polarized looks for no logs until you tick it, which asks you for EVE's `logs` folder, normally `Documents/EVE/logs`.

**Languages.** Polarized knows how the client words an arrival in each of its eight languages. For French, Spanish, Japanese and Korean that hasn't been confirmed by a real log yet. If you play in one of them, please [open an issue](https://github.com/arrglarks/polarized/issues/new) with the line that your client writes to Local when you change systems. Send only that line: the rest of the file has other players' messages in it.

## Running an always-on member

A member who opens Polarized while nobody else in the map is online gets nothing new. An **always-on member** closes that gap: `polarized-headless`, an installation with no UI on a machine that stays on (a VPS, a Raspberry Pi, a home server), which keeps every map it belongs to running over Tor. It is an ordinary member, not a relay or a server ([ADR 0001](docs/adr/0001-always-on-member-not-relay.md)): it can read the map like any member, and nothing in an invite marks it. It never tracks characters, records jumps, creates maps, signs ACLs or managers lists, or starts a re-base. On a gated map it runs a gate character you log in on the box (see [Gated maps](#gated-maps)); on an ungated map it switches no character on. It runs on Linux (x86_64 and aarch64).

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

The log shows Tor's bootstrap progress, each peer's state changes, syncs, and peers that refuse to sync, with the reason. On gated maps it also shows each gate token sent to peers, peers refused or dropped with why, and the box's own character switched off when a new ACL, or a re-check of the access policy, takes it off a map. On SIGTERM (`systemctl stop`) it compacts every map and says goodbye to its peers within about 5 seconds.

It also asks GitHub once a day whether a new version is out, and logs a warning with a link when there is one. As in the app, the request doesn't go over Tor, so GitHub sees the box's IP address and the version it runs. To switch it off, add `--no-update-check` to `run` in the unit's `ExecStart=`.

It shares kills like any other member. When no other member of one of its maps is reading [zKillboard](https://zkillboard.com)'s public feed of kills, it reads the feed itself, starting with the last 3 hours. It holds the recent kills in memory only and passes them on, so members who come online later get them at once. It never warns about a kill. The requests go straight to zKillboard, not over Tor, so zKillboard sees the box's IP address and the version it runs. They are the same whatever is on the maps, so they say nothing about the maps or characters. To switch it off, add `--no-kill-feed` to `run` in the unit's `ExecStart=`: the box then never contacts zKillboard, but still passes on the kills other members send.

### Join maps and make invites

Every subcommand takes `--data-dir <path>`. Without it the data directory is `$STATE_DIRECTORY` (set by the unit's `StateDirectory=`), else `$XDG_DATA_HOME/polarized-headless`, else `~/.local/share/polarized-headless`. That is never the desktop app's directory, so one machine can run both, as two separate members. For the unit above, run the subcommands as its user:

```sh
alias pzh='sudo -u polarized polarized-headless --data-dir /var/lib/polarized'
pzh join '<invite>'        # an invite to an ungated map, from any of its members
pzh list                   # each map's ID, name, epoch, peers with their state, and last sync
pzh invite 'Home chain'    # an invite listing this box's onion address first
pzh leave 'Home chain'
```

A map is named by its ID or, when no other map has it, its name. `join` of an invite to a gated map needs `--character` (see below).

If the box can't reach anyone on a map, get a new invite to it from a member who is online and `join` with that: it adds the invite's addresses to those the box knows and changes nothing else. The app does the same.

Hand out invites made by the box with `invite`, or have members paste one into the app: each lists the box's onion address first, so a new member reaches the box even when nobody else is online.

**While the service runs**, the subcommands go to it over a Unix socket in the data directory (`control.sock`, readable only by its user and root), and take effect at once: no restart is needed. **When it doesn't run**, they open the data directory themselves (with Tor off) and close it again; `list` then can't show peers' states or syncs, which are only known while it runs.

### Gated maps

A gated map only syncs with members that show a gate character passing its access policy, and its ACL if it has one (ADR 0014, ADR 0018). The box needs one too: a character logged in on it with a **gate login**, an EVE login that asks for no scopes, so it grants no access to the character's data. The box never makes a tracking login. Gate refresh tokens are kept in `gate-logins.json` in the data directory, readable only by its user (mode 0600); `polarized-headless` refuses to use the file if another user owns it or can read or write it.

Log a character in with `login`. It prints the EVE SSO URL: open it in a browser on your own machine and log in the character. EVE SSO then sends the browser to `http://localhost:52746/callback`, which only the box listens on. Complete the login either way:

- **Through an SSH tunnel.** Open the tunnel before opening the URL, and the redirect reaches the box by itself:

  ```sh
  ssh -L 52746:localhost:52746 you@box     # on your machine, and leave it open
  pzh login                                # on the box, in that SSH session
  ```

- **By pasting the redirect.** Without a tunnel the browser fails to load the page. Copy the whole address from its address bar (it starts with `http://localhost:52746/callback?code=`), paste it into `login` and press Enter.

Either way the login checks it is the redirect from this login (its `state`), and a URL from another one is refused. The port must be free on the box while `login` runs.

```sh
pzh login                                          # prints the URL; waits for the redirect or a paste
pzh join '<invite>' --character 'Box Keeper'       # a gated map, with this character switched on for it
pzh characters                                     # each character, its gate login, and the maps it is on in
pzh switch 'Night Ops' 'Box Keeper' off            # or on
pzh logout 'Box Keeper'                            # deletes its gate login and switches it off everywhere
```

A character is named by its ID or its name. `join` of a gated invite needs `--character`, naming a character with a gate login on the box that passes the invite's access policy, and is refused without writing anything otherwise, in the same words as `switch` (including when ESI can't be reached to check it). The map's ACL can't be checked at `join`: it only arrives with the map, after the first sync, so the map's peers check it, and the box switches the character off and logs why if the ACL doesn't list it. `--character` is refused for an ungated invite. The character is switched on for that map only. `switch` refuses as the app does: a character not on the map's ACL, one outside its access policy (or that ESI can't check right now), or one without a gate login on the box. It refuses any character on an ungated map. Switching off the last character on a gated map disconnects the box from it until one is switched on again. `join` with a second invite to a gated map the box is in needs no `--character`, and never switches one on or off: use `switch`.

Use a character in a corporation or alliance the map allows, and ask a manager to add it to the map's ACL if it has one. If the character leaves the policy or the ACL, the box switches it off for that map and logs why.

## Crate layout

The code is a Cargo workspace under `crates/`. Each crate is added when its milestone starts; `core`, `sde`, `sde-import`, `store`, `runtime`, `net`, `net-arti`, `esi`, `gate`, `eve-logs`, `eve-scout`, `zkillboard`, `releases`, `app` and `headless` exist so far.

| Crate | Milestone | Owns | Depends on |
|---|---|---|---|
| `core` | M0 | Data model, CRDT map document, signature parser, wormhole rules. No I/O, UI or network code; never depends on Tauri, Arti or tokio networking. | — |
| `sde` | M1 | Bundled static data; implements `core`'s static-data traits. | `core` |
| `sde-import` | M1 | Developer tool that regenerates `sde`'s bundled data. Not shipped. | `sde` |
| `store` | M1 | Plain-file storage under a data directory (ADR 0005). | `core` |
| `runtime` | M1 | An `Installation` with one `Member` actor per map (ADR 0007). | `core`, `store`, `net` |
| `esi` | M1 | SSO, tokens, location polling. | `core` |
| `gate` | M3 | The runtime's gate services over ESI and EVE SSO (ADR 0014), shared by `app` and `headless`. | `runtime`, `esi` |
| `app` | M1 | Tauri 2 shell and Svelte UI. Never uses `core` storage or `net` directly. | `runtime`, `esi`, `gate`, `eve-logs`, `zkillboard`, `releases`, `sde` |
| `net` | M2 | Framing, membership handshake, sync sessions, transport trait, Arti transport. | `core` |
| `headless` | M3 | `polarized-headless`: the always-on member, with no UI (ADR 0001). | `runtime`, `net-arti`, `gate`, `zkillboard`, `releases`, `esi` |
| `eve-logs` | M3 | Reads characters' Local chat logs, and decides from them and ESI which changes of system are jumps. Used by `app` only. | `core`, `esi`, `sde` |
| `zkillboard` | M3 | Reading the kills in zKillboard's feed, within its limits, shared by `app` and `headless`. | `core`, `esi`, `runtime` |
| `releases` | M3 | The check for new versions on GitHub, shared by `app` and `headless`. | `esi` |

## License

Polarized's own code is under the [MIT License](LICENSE). The license covers that code only: CCP's data and images stay under CCP's [Developer License Agreement](https://developers.eveonline.com/license-agreement), which allows non-commercial use only. The other third-party data and images Polarized includes are under their own terms, in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES).

## Static data

`sde` bundles static game data generated from CCP's Static Data Export and Wanderer's wormhole statics and spawn classes (MIT). Their notices are in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES). Polarized is non-commercial and must stay free, as CCP's Developer License Agreement requires.

To regenerate `crates/sde/data/static.tsv`, run `cargo run --release -p polarized-sde-import` and follow its usage message.

## Development

On Linux, install [Tauri's system libraries](https://v2.tauri.app/start/prerequisites/#linux) first (`libwebkit2gtk-4.1-dev` and friends) and `libasound2-dev`. The UI needs Node and npm.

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

CI checks every PR and push to `main` on Linux, unless only docs changed (`*.md`, `docs/`). It checks macOS and Windows too for release tags and when run by hand: `gh workflow run CI --ref <branch>`.

`scripts/ci.sh` runs CI's Linux checks locally, in CI's order, end-to-end tests included (`--no-e2e` skips them). Only CI's separate `headless` jobs, which build and test `polarized-headless` on its own, are left out.

On a Mac, run them in a Linux container instead: with [OrbStack](https://orbstack.dev) installed and running, `scripts/e2e-linux.sh` builds an image with CI's end-to-end toolchain (`e2e/Dockerfile`), builds the app in it and runs the tests, several files at once on two CPUs each, saving screenshots to `e2e/screenshots/`. `scripts/e2e-linux.sh --ci` runs `scripts/ci.sh` there instead, and `--repeat 20 'part of a test name'` runs matching tests 20 times to find flaky ones, several runs at once. The checkout is copied into a Docker volume, so the Mac's `target/` and `node_modules` are left alone; Rust builds, the cargo registry and the npm cache persist in volumes between runs. The image is native arm64 on Apple silicon, while CI builds x86_64. `scripts/e2e-linux.sh --clean` deletes the checkout's build volume, and those of checkouts that no longer exist.

To find flaky tests, `scripts/repeat-test.sh` runs Rust tests many times under load, and `scripts/flaky-tests.mjs` lists the tests that look flaky in CI's recent runs. [docs/agents/testing.md](docs/agents/testing.md) says how to write tests that don't flake, and what to do with one that does.

To check how Polarized reads EVE's logs against a large number of real ones, replay a whole log folder:

```sh
cargo run --release -p polarized-eve-logs --features replay --bin replay-logs -- ~/Documents/EVE/logs
```

The folder is EVE's `logs` folder, the one with `Chatlogs` in it. The tool runs every session of every character in it through the app's own log reader and jump source, as if ESI had never answered. It changes nothing and prints only numbers, in errors too: no names, systems, messages or paths. On a Mac, the terminal may ask for access to Documents. The app doesn't contain the tool.

- **Local logs replayed:** Local chat logs that name at least one system. Files without a character ID in their name, or with a header from before Local was called `local`, aren't read, here or in the app.
- **Jumps:** every change of system that counts as a jump, through stargates too. Without ESI, a respawn or clone jump can't be told from a jump, so those count as well. The first system of a file isn't a jump, nor is a change with "Unknown" (Abyssal deadspace) in between.
- **Unrecognised client lines:** lines in Local by the client itself that are neither an arrival nor one of the two English messages about the chat server's connection. In other languages those two messages count here.
- **Names that match no system:** arrivals whose system name isn't in the static data, or stands for several systems. The change to such a system isn't among the jumps, nor is the next one, for the same reason as below.
- **Changes less than 5 s apart:** changes of system stamped less than 5 s after the change before them in the same file, which Polarized takes for a flapping log. None of them is among the jumps. Nor is the next change after one, or any that follows less than 30 s after that, as the app leaves jumps to ESI until the log has proved itself again. A new file ends this at once. The first change after a login is never one of these.
- **Files that can't be read:** chat logs of any channel that failed to open, or that OneDrive or iCloud keeps online only. The other numbers leave them out.

CI splits the end-to-end test files over four jobs by how long each takes, as listed in `e2e/durations.json`. When the jobs' times drift apart, `scripts/e2e-shards.mjs update` refreshes that list from CI's recent runs on `main`. `scripts/e2e-linux.sh` goes by the same list to start the longest files first.

The web, one of the map's two layouts (`crates/app/ui/src/lib/web/`), is checked against its rules on eight test maps and 12 random ones. CI's runs for release tags and by hand check 120 random ones, as `VITE_ALL_RANDOM_MAPS=1 npm --prefix crates/app/ui test` does. The files in `web/bench/parts/` share the maps, so that they are checked side by side, and CI splits them over two jobs per system. Where it puts the test maps' cards is saved in `web/bench/places/`; `npm --prefix crates/app/ui run web:save` saves new places and prints the averages for the PR. `npm --prefix crates/app/ui run web:time -- webkit` measures how long it takes on maps of 100 systems, and `-- chromium` does so in Chrome, or in the Chromium that `$CHROMIUM` names. A PR that changes the search notes both, measured while the computer has nothing else to do.

The UI's TypeScript bindings, `crates/app/ui/src/lib/bindings.ts`, are generated from the Rust commands and events and committed. After changing any of them, regenerate the file with `POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test it bindings::`; CI fails while it is out of date.
