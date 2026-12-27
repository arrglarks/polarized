# Handoff: P2P Wormhole Mapper for EVE Online

This document captures the background, the decisions made so far and why, and the open questions for a new project. Nothing has been implemented yet. Start from here.

## 1. Goal

A wormhole mapper for EVE Online, similar in purpose to Tripwire, Pathfinder or Nexum, but:

- **Desktop client only.** No web app and no central server that holds map state.
- **Every connected client syncs with every other one.** Each client keeps a full copy of the map.
- **Peer-to-peer from day one,** with **no player's IP address ever exposed to other players.**
- Runs on **Windows, macOS and Linux.**
- Supports **in-game overlays** and **reading the clipboard** (probe-scanner paste).

## 2. Decisions and reasoning

### 2.1 Networking: P2P over Tor onion services (via Arti)

How we got here:

1. **First idea: an MQTT broker** (Mosquitto/EMQX) with retained messages acting as a key-value store, one topic per entity. Simple, and it solves the "nobody else online" problem because the broker keeps state. Rejected because the user wants P2P without depending on a server.
2. **Plain P2P** (libp2p, WebRTC, iroh, Hypercore) was considered. Its benefits: no server to run or pay for, nothing breaks when the host quits, and no operator sees the traffic. The **main problem is that peers learn each other's IPs.** In EVE, spies inside corps are common and DDoSing an FC mid-fight has happened, so this is a hard blocker.
3. **Ways to hide IPs that were considered:**
   - **Tor onion services: chosen.**
   - Relay-only mode (TURN, iroh relays with direct paths disabled): hides IPs, but it's effectively a server again.
   - Friend-to-friend topology: IPs only exposed to trusted members.
   - Nostr-style relays: hide IPs and solve offline sync, but aren't really P2P.
   - Asking users to run a VPN: too weak.

**Decision: each client runs its own Tor onion service through Arti** (the Tor Project's Rust implementation, an embedded library) and connects to other members' `.onion` addresses.

- No peer ever sees another peer's IP.
- No NAT traversal or hole punching is needed, because onion services never require open ports.
- There's no server to host.
- Accepted costs:
  - Tor bootstrap takes a few to ~30 seconds when the app starts.
  - Each message takes a few hundred milliseconds to a couple of seconds, which is fine for a mapper.
  - Tor is blocked in some countries and on some networks.
  - The "nobody online" problem remains (see open questions).

Arti facts, checked December 2026 (re-verify when starting):

- `arti-client` 0.49 has stable features `onion-service-service` and `onion-service-client`.
- "Restricted discovery" (client authorization, meaning only invited members can even reach a service) and onion-service proof-of-work DoS protection (`hs-pow-full`) are still **experimental**. Both are very attractive for this project, so revisit them.
- Prefer the `rustls` and `static-sqlite` features over `native-tls`, to avoid OpenSSL and system-SQLite problems on distribution.

### 2.2 Data sync: CRDT (Automerge preferred)

- Peers edit while offline and sync in any order, so **a CRDT is required.** Last-writer-wins on separate keys is not enough for P2P.
- **Automerge** is preferred because its core is written in Rust and it has a built-in sync protocol that works over any transport. Yjs (with the Rust port `yrs`) is the alternative.
- One CRDT document per map, for example per corp chain.
- **Keep the CRDT layer independent of the transport.** The network layer should only move opaque sync messages. That keeps the option open to add other transports later (an optional relay, LAN, MQTT) without touching the data model.
- Design hint: give connections a **deterministic ID based on the two systems and independent of direction**, so two pilots auto-mapping the same jump at once merge into one connection instead of creating duplicates.
- **Presence** (which character is where, in which ship, online or not) is ephemeral and should **not** go in the CRDT document. Send it as separate messages and let it expire locally.

### 2.3 Membership, authentication, revocation

- Joining works through an **invite string** containing the map ID, a shared map secret, and onion addresses of members likely to be online. Invites must be shared privately.
- The Tor channel is already encrypted. On top of that, peers **prove map membership** with a challenge-response using the map secret, without ever sending the secret itself.
- **Revocation (kicking a member)** means creating a new map ID and secret, re-inviting the remaining members, and having their clients carry the document over into the new map. Peers holding the old secret then fail the handshake. Restricted discovery in Arti would improve this further once it's stable.
- Discovery: peers share lists of other members' onion addresses with each other.

### 2.4 App framework: Tauri 2 (Rust backend + webview UI)

Chosen because:

- The Rust backend runs Arti, Automerge, ESI and static data natively. Tauri and Arti both run on tokio.
- Wormhole maps are graph UIs, and the web has the best libraries for them: **Svelte Flow / React Flow / Cytoscape.js.**
- It covers all three operating systems with small installers, and has tray, global hotkeys, multiple windows, notifications and auto-update.
- Front end: **Svelte** (small and fast, which helps WebKitGTK on Linux).
- Version note (Dec 2026): Tauri **2.x is the stable line (2.13)**; 3.0 is in alpha. Use 2.x unless 3 is stable when you start.

Alternatives considered:

- **egui/eframe:** pure Rust with no webview, but the graph editor would have to be built mostly by hand. The fallback if webview problems become serious.
- **Slint, Iced:** too little graph tooling.
- **Dioxus desktop:** also webview-based, with a smaller ecosystem.
- **Electron:** too heavy.

### 2.5 Overlay and clipboard approach

- **Overlay:** a second window that's transparent, has no frame, stays on top and doesn't appear in the taskbar. It's click-through (ignores the mouse), with a global hotkey to switch click-through off so you can interact with it.
- **Clipboard:** a Rust clipboard library (`arboard` or the Tauri clipboard plugin). Watch for scanner pastes by polling every 300–500 ms or with an event-based watcher. Only react when the text matches the scanner format.

## 3. Platform pitfalls (known up front)

**Windows**
- Overlays can't draw over exclusive fullscreen. EVE must run windowed or fixed-window (borderless), which most players already do.

**macOS**
- For the overlay to appear over a fullscreen EVE, the window has to join all spaces and allow fullscreen auxiliary display. This may need a little native code beyond Tauri's "visible on all workspaces" option.
- Transparent windows need Tauri's macOS private API option.
- Recent macOS versions may show clipboard privacy prompts.

**Linux (hardest)**
- EVE runs via Proton/Steam there.
- **X11:** overlays, always-on-top, click-through and clipboard watching all work.
- **Wayland:**
  - The compositor decides window position and always-on-top; GNOME largely ignores app requests, while KDE and wlroots-based compositors are better.
  - **Background clipboard watching needs the `data-control` protocol, which GNOME doesn't support.** Fallbacks: read the clipboard when the window gains focus, on a hotkey, or on Ctrl+V inside the app.
  - Workaround: run the app under XWayland.
- Tauri uses WebKitGTK on Linux, which is slower and has transparency quirks, especially on Nvidia with Wayland. **Test the overlay there early.**

## 4. EVE integration (planned features)

- **SSO:** EVE SSO v2, OAuth2 Authorization Code with **PKCE** (no client secret), loopback redirect to `http://localhost:<port>/callback`. Scopes: `esi-location.read_location.v1`, `esi-location.read_ship_type.v1`, `esi-location.read_online.v1`, and `publicData` (ADR 0014). Store refresh tokens in the OS keychain. Verify JWTs against CCP's JWKS.
- **ESI versioning:** since 2025, ESI uses routes without version numbers plus an `X-Compatibility-Date: YYYY-MM-DD` header. Pin a date and bump it deliberately. Respect cache expiry, error limits and rate limits (420/429 responses with Retry-After). Poll only online characters, and back off when they're docked or offline. Set a proper User-Agent with contact information.
- **ESI and SSO traffic go over the normal internet, not Tor.** That's fine, because CCP already knows the player's IP; the rule is only that **peers** must never learn it.
- **Auto-mapping:** watch each character's location. When the system changes and either end is J-space, or the two systems aren't gate neighbours, add the system and the connection. J-space system IDs are in the 31,000,000 range; Thera is 31000005.
- **Signature paste:** the scanner copy format is tab-separated: ID, scan group, group, name, signal %, distance. Group and name can be empty. **Strings are localised** in non-English clients, and decimal separators can be commas. Merge the paste with existing sigs and *offer* to delete missing ones rather than deleting automatically.
- **Static data:** systems, regions, gate graph, wormhole classes and hole types (mass, lifetime, target class) come from CCP's SDE. Per-system statics and effects are not fully in the SDE; community datasets fill that gap (check their licences). Ship the static data with the app.
- **Timers:** hole expiry comes from the estimated spawn time ("first seen", which users can override) plus the hole type's lifetime, with end-of-life meaning 4 hours or less remaining. (Superseded: end of life starts at fixed times the game sets, so it isn't configurable; see #130 and `GLOSSARY.md`.)
- **Extras for later:** EVE-Scout API for Thera and Turnur connections, zKillboard activity per system, routes to trade hubs, tray notifications (new sig in home, hole about to expire).
- **Rules:** CCP's developer licence applies. Reading the clipboard and showing overlays are fine. **Never send input into the EVE client.**

## 5. Suggested structure

A Cargo workspace with the UI kept separate from everything else, so the core logic can be tested without Tauri or a network:

- **core:** data model, CRDT document, signature parser, wormhole rules. No UI and no network code.
- **net:** framing, membership handshake, CRDT sync sessions, peer manager, Tor transport (Arti).
- **esi:** SSO, token handling, location and ship polling.
- **sde:** loading the bundled static data, plus an import tool that generates it.
- **app:** the Tauri shell (commands and events, main window, overlay window, tray, hotkeys, clipboard watcher) and the Svelte UI (full map view and a compact overlay view).

Test sync without Tor by running sessions over in-memory streams. The Tor transport should be just one implementation behind a transport abstraction.

## 6. Security invariants (do not break)

1. **Peer-to-peer traffic only ever goes over Tor.** No direct TCP, QUIC or WebRTC paths, no mDNS or LAN discovery, no DHT announcements, and no silent "upgrade to a direct connection" fallbacks. Refuse to dial anything that isn't a `.onion` address. Check with Wireshark.
2. The map secret never goes over the wire; only membership proofs do.
3. Tracking refresh tokens are stored in the OS keychain only, never in plain files. On an always-on member (ADR 0001), gate refresh tokens are kept in a file in its data directory with mode 0600; it has no tracking logins.
4. Keep the Tor state directory in the app's data directory so the onion address (the peer's identity) stays the same across restarts.
5. Treat every incoming frame as untrusted: limit frame sizes, rate-limit per connection, and reject unexpected message types.

## 7. Proposed milestones

- **M0, local core:** data model, CRDT document, signature-paste parser, wormhole rules, with tests. Prove that two in-memory replicas with concurrent offline edits end up identical.
- **M1, single-player mapper:** Tauri app, SSO, location polling, auto-mapping, sig paste via clipboard, map view, local persistence, static data import.
- **M2, P2P:** Arti bootstrap with progress shown in the UI, own onion service, invites, membership handshake, CRDT sync between two real machines over Tor.
- **M3, mesh:** peer manager (reconnect with backoff, sharing peer lists), presence relayed between peers with a hop limit, multiple simultaneous peers.
- **M4, overlay and polish:** click-through overlay, hotkeys, tray, notifications, timers, chain cleanup.
- **M5, hardening:** revocation flow, restricted discovery and proof-of-work once Arti stabilises them, localisation of sig groups, packaging and signing for all three operating systems, auto-update.

## 8. Open questions

- **"Nobody online" problem:** a pilot who logs in while nobody else is online gets no updates. Options: a volunteer runs an always-on headless peer (still just an onion service), or an optional relay that stores encrypted data later. Decide before M3.
- How often and how to compact or snapshot the CRDT document, and when to prune old systems and connections (chain cleanup) so document history doesn't grow forever.
- Multiple maps per user (corp chain plus personal chain)?
- Roles and permissions inside a map (read-only scouts?). With a shared secret everyone is equal; real roles would need signed operations.
- Which community dataset to use for statics and effects, and its licence.
- Localised scanner strings: collect real pastes from German, French, Russian, Japanese, Chinese, Korean and Spanish clients.
- If Linux Wayland users on GNOME are a big share, decide whether to recommend XWayland officially.
