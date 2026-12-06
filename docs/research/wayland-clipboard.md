# Reading the clipboard on GNOME Wayland in M1

Research for [#13](https://github.com/arrglarks/polarized/issues/13). Scope: how the M1 app picks up probe-scanner pastes on Linux, especially GNOME Wayland, and whether to recommend XWayland. Overlay behaviour (M4) is out of scope.

Checked on 2026-12-06 against these versions:

| Source | Version checked |
|---|---|
| `arboard` | 3.7.0 (2026-10-15), crate source |
| `wl-clipboard-rs` (arboard's Wayland backend) | 0.9.3 pinned by arboard 3.7.0, crate source (latest 0.9.5) |
| `tauri-plugin-clipboard-manager` | 2.5.0 (2026-10-14), crate source |
| `tauri-plugin-global-shortcut` | 2.4.1 (2026-10-14), crate source; depends on `global-hotkey` 0.8 |
| `global-hotkey` | 0.11.0 (2026-12-03), crate source |
| Mutter | `main`, `src/x11/meta-x11-selection.c` (last changed 2026-08-11); wayland.app lists Mutter 51 |
| xdg-desktop-portal-gnome | 51.0 (2026-09-13), NEWS |
| wayland.app protocol registry | as served on 2026-12-06 |

## Short answer

- **GNOME still has no data-control.** wayland.app lists Mutter 51 as supporting neither `ext-data-control-v1` nor `wlr-data-control-unstable-v1`. The upstream request ([mutter#3941](https://gitlab.gnome.org/GNOME/mutter/-/issues/3941), "Support ext-data-control") was opened and closed on 2025-02-28, and no merge request adds it. The handoff's premise holds.
- **But background watching on GNOME probably still works, with no `GDK_BACKEND=x11`.** `arboard`, with the `wayland-data-control` feature the Tauri clipboard plugin turns on, tries data-control first and **falls back to its X11 backend automatically** when that fails. The X11 backend opens its own connection to `$DISPLAY`, which on GNOME Wayland is Xwayland. Mutter claims the X11 `CLIPBOARD` selection whenever any Wayland client copies, and it serves X11 requests without checking focus. So polling from a background thread should see every copy. This is read from source and has **not been tested on a real GNOME session yet**.
- **`GDK_BACKEND=x11` gains nothing for the clipboard.** The clipboard and hotkey crates talk to X11 directly, whatever GTK backend the window uses. Running the whole window under XWayland only adds costs.
- **Global hotkeys:** the Tauri global-shortcut plugin is X11-only (passive `XGrabKey` on the Xwayland root). On any Wayland session it only fires while an **X11 window has keyboard focus**. That probably includes the EVE client under Proton/Wine, but this is inferred, not tested. GNOME 48+ (and KDE, and Hyprland) implement the GlobalShortcuts portal, but neither Tauri nor `global-hotkey` uses it yet. The PRs for it are open, not merged.
- **Ctrl+V inside the app and reading the clipboard on focus** work everywhere.

## Support matrix

"Plugin" means `tauri-plugin-clipboard-manager` 2.5 (that is, `arboard` 3.7 with `wayland-data-control`) or `tauri-plugin-global-shortcut` 2.4.

| Session | Background watching (poll from Rust) | Read on window focus | Global hotkey | Ctrl+V inside app |
|---|---|---|---|---|
| **GNOME Wayland** (Mutter 48–51) | **Yes, via XWayland fallback** (no data-control; arboard falls back to X11 automatically). Needs Xwayland, which GNOME starts on demand. Not yet tested on hardware. | Yes (same path, or the webview's clipboard API) | Plugin: only while an X11/Xwayland window is focused. Portal: yes on GNOME 48+, but Tauri doesn't use it | Yes |
| **KDE Plasma Wayland** (KWin 6.7) | Yes, native `ext-data-control-v1` (KWin 6.7 dropped `wlr-data-control`; `wl-clipboard-rs` 0.9 speaks both) | Yes | Plugin: same Xwayland-focus limit. Portal: yes (`xdg-desktop-portal-kde`) | Yes |
| **wlroots: Sway 1.11, Hyprland 0.57** | Yes, native data-control (both ext and wlr) | Yes | Plugin: same Xwayland-focus limit. Portal: Hyprland yes (`xdg-desktop-portal-hyprland`); Sway no (`xdg-desktop-portal-wlr` has no GlobalShortcuts). On Sway, a `bindsym` running a CLI or IPC trigger is the workaround | Yes |
| **X11 session** | Yes | Yes | Yes (`XGrabKey`) | Yes |

## Findings and sources

### 1. arboard on Linux: data-control first, X11 fallback

- **The feature is opt-in.** In `arboard` 3.7.0's `Cargo.toml`, `default = ["image-data"]` and `wayland-data-control = ["wl-clipboard-rs"]`. The README says the Wayland backend "relies on the data-control protocol extension(s), which _are not_ supported by all Wayland compositors". It goes on: "If you or a user's desktop doesn't support these protocols, `arboard` won't function in a pure Wayland environment. It is recommended to enable `XWayland` for these cases." ([README](https://github.com/1Password/arboard/blob/master/README.md), "GNU/Linux → Backend Support")
- **How the backend is chosen** (`src/platform/linux/mod.rs`, `Clipboard::new`): if `WAYLAND_DISPLAY` is set, it tries `wayland::Clipboard::new()`. On error it logs *"Tried to initialize the wayland data control protocol clipboard, but failed. Falling back to the X11 clipboard protocol"* and returns `Self::X11(x11::Clipboard::new()?)`.
- **When the Wayland init fails** (`src/platform/linux/wayland.rs`): `new()` calls `wl_clipboard_rs::utils::is_primary_selection_supported()`. That returns `MissingProtocol` when the compositor advertises neither data-control global, which is the case on Mutter, so the fallback runs.
- **The X11 backend** (`src/platform/linux/x11.rs`) calls `RustConnection::connect(None)`, which uses `$DISPLAY`. It doesn't depend on GTK or the window's backend.
- **`wl-clipboard-rs` 0.9.3** binds both `ext_data_control_manager_v1` and `zwlr_data_control_manager_v1` (`src/common.rs`, `src/data_control.rs`). Its README says "the compositor must support any version of either protocol". So KWin 6.7, which only offers ext, is covered.

### 2. The Tauri clipboard plugin is a thin layer over arboard

- In `tauri-plugin-clipboard-manager` 2.5.0's `Cargo.toml`, the `arboard` dependency (`version = "3.6"`, `features = ["wayland-data-control"]`) applies to all desktop targets including Linux. Its behaviour on Linux is therefore exactly arboard's, as above.
- It exposes `read_text`, `write_text`, `read_image`, `write_image`, `write_html`, `clear` and `write_secret`. It has **no change-notification or watch API**, so background watching means polling `read_text` ourselves.
- `src/desktop.rs` warns that reads "should not be used on the main thread! Otherwise the underlying libraries may deadlock on Linux". Poll from a dedicated thread.

### 3. Data-control protocol support by compositor

From the wayland.app registry, fetched 2026-12-06:

- [`ext-data-control-v1`](https://wayland.app/protocols/ext-data-control-v1) (staging): **supported** by KWin 6.7, Sway 1.11, Hyprland 0.57.2, COSMIC 1.11, niri 26.04, Labwc, river, Mir and others. **Not supported** by Mutter (GNOME) 51, Muffin, Weston or Wayfire.
- [`wlr-data-control-unstable-v1`](https://wayland.app/protocols/wlr-data-control-unstable-v1), now marked deprecated ("use the ext-data-control-v1 protocol"): Sway, Hyprland and Wayfire support it. **Mutter 51 and KWin 6.7 do not.** KWin ported from wlr to ext in [kwin!6606](https://invent.kde.org/plasma/kwin/-/merge_requests/6606).
- **GNOME:** [mutter#3941](https://gitlab.gnome.org/GNOME/mutter/-/issues/3941) "Support ext-data-control" was created 2025-02-28 04:34 UTC and closed 2025-02-28 13:01 UTC (GitLab API). Searching Mutter merge requests for "data-control" finds nothing. **There is no sign GNOME has added or plans to add it.**

### 4. Mutter bridges the Wayland clipboard to X11 without a focus check

Mutter `src/x11/meta-x11-selection.c` (`main`, last commit 2026-08-11):

- `meta_x11_selection_init` connects `notify_selection_owner` to the display selection's `owner-changed` signal. When the new owner is not an X11 client, Mutter calls `XSetSelectionOwner(..., x11_display->selection.xwindow, ...)`, with the comment *"If the owner is non-X11, claim the selection on our selection window, so X11 apps can interface with it."*
- The `SelectionRequest` handler answers `TARGETS` and data targets by streaming from `meta_selection_transfer_async`. **No keyboard-focus condition appears anywhere in the file.** An X11 client that isn't focused, such as a background polling thread, can therefore read the clipboard. XFixes selection-owner notifications are also delivered, so an event-driven watcher would be possible later.
- If EVE runs under Proton/Wine with the default X11 driver, the scanner paste is copied by an **X11** client. Our X11 read then never leaves Xwayland, and the bridge isn't involved at all. This is an inference about Proton defaults and is untested.
- **Xwayland is still there.** GNOME 50 removed the X11 *session*, but Xwayland stays for X11 apps ([GNOME X11 session removal FAQ](https://blogs.gnome.org/alatiera/2025/06/23/x11-session-removal-faq/); [Fedora: Wayland-only GNOME](https://fedoraproject.org/wiki/Changes/WaylandOnlyGNOME)). GNOME starts it on demand when an X11 client connects.

### 5. Global hotkeys

- **The plugin has no Wayland path.** `tauri-plugin-global-shortcut` 2.4.1 depends on `global-hotkey` 0.8. `global-hotkey` 0.11.0's README and `lib.rs` say "Linux (X11 Only)". Its only Linux backend is `src/platform_impl/x11/mod.rs`, which calls `RustConnection::connect(None)` and then `grab_key(..., root, ..., GrabMode::ASYNC, ...)`, a passive grab on the X root window. The connect error says *"Other window systems on Linux are not supported by `global-hotkey` crate"*. The plugin's own README still shows Linux ✓.
- **Under Xwayland, a root-window grab only sees keys while an Xwayland surface has keyboard focus.** That's because Wayland sends key events only to the focused client ([`wl_keyboard.enter`/`key`](https://wayland.app/protocols/wayland#wl_keyboard)). So the plugin "works" on Wayland only while an X11 window is focused, which may well include EVE under Proton (not tested). Open upstream reports: [plugins-workspace#3267](https://github.com/tauri-apps/plugins-workspace/issues/3267) "callback doesn't work in wayland" (open, 2026-02-08), and [global-hotkey#28](https://github.com/tauri-apps/global-hotkey/issues/28) "Global Shortcut support on Wayland" (open since 2022).
- **The GlobalShortcuts portal** ([`org.freedesktop.portal.GlobalShortcuts`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html), interface version 2) uses `CreateSession`, then `BindShortcuts` (the portal typically shows a dialog for the user to configure the shortcuts), then `Activated`/`Deactivated` signals. Who implements it:
  - **GNOME:** since **GNOME 48** ([GNOME 48 "What's new for developers"](https://release.gnome.org/48/developers/): "This feature is fully supported by GNOME 48"). The xdg-desktop-portal-gnome NEWS has "Add global shortcuts portal backend" in 48.rc, and further fixes in 49 and 51.rc.
  - **KDE:** `kde.portal` lists `org.freedesktop.impl.portal.GlobalShortcuts`.
  - **Hyprland:** `hyprland.portal` lists it.
  - **wlroots generic (Sway):** `wlr.portal` lists only Screenshot and ScreenCast, so no.
- **Using the portal from Rust** means calling it ourselves through [`ashpd`](https://crates.io/crates/ashpd) 0.14.3 (`desktop::global_shortcuts`). Upstream PRs to add it to `global-hotkey`, [#162](https://github.com/tauri-apps/global-hotkey/pull/162) and [#172](https://github.com/tauri-apps/global-hotkey/pull/172) ("Unified Wayland support via XDG GlobalShortcuts portal"), are still open.

### 6. `GDK_BACKEND=x11` (the whole app under XWayland)

- **Clipboard:** nothing gained. arboard's X11 path (§1) and `global-hotkey` (§5) already open their own X11 connections, whatever the GTK backend.
- **Hotkeys:** no real gain. A passive root grab still only fires while some Xwayland window is focused. The only difference is that our own window would now count as one.
- **Costs**, from general Xwayland and GTK behaviour and not tested with this app:
  - Under fractional scaling, the window is rendered at integer scale and upscaled, so it looks blurry. Mutter's experimental `xwayland-native-scaling` setting can avoid this, but it is off by default.
  - It loses native Wayland input and HiDPI handling.
  - It adds a dependency on Xwayland being installed and enabled.
  - Under Flatpak, it needs `--socket=x11`. `fallback-x11` gives no X11 access on a Wayland session.

  None of this is needed for M1. It only matters for M4 overlay positioning, which is out of scope here.

### 7. Read-on-focus and Ctrl+V

- **Read on focus:** call `read_text` when Tauri's window `Focused(true)` event fires, using the same arboard path as above. The webview's own `navigator.clipboard.readText()` also works while focused on every compositor, because Wayland gives the focused client the selection.
- **Ctrl+V:** a `paste` event handler in the Svelte UI reads `event.clipboardData`. This is ordinary focused-client clipboard access, so it works on every session.

## Caveats and open checks

1. **The GNOME XWayland fallback is from source reading only.** Before relying on it, test it in a throwaway prototype on GNOME 48–51. Things to check:
   - polling `read_text` every 400 ms from a background thread while another app has focus;
   - copying from a native Wayland app (gnome-text-editor) and from an X11/Proton app;
   - with Xwayland not yet running, to confirm GNOME starts it on demand.
2. **No Xwayland means no background watching on GNOME.** arboard's X11 connect fails and `read_text` errors. This happens if a user or distro disables Xwayland, or in a Flatpak without `--socket=x11`. Read-on-focus through the webview and Ctrl+V still work.
3. **Reuse the clipboard instance.** Each `wl-clipboard-rs` read opens a fresh Wayland connection, and arboard's X11 backend keeps a worker thread. Keep one clipboard instance and poll at the handoff's 300–500 ms. The cost is small but not zero.
4. **We can't see which backend arboard picked.** arboard doesn't expose it, but it logs the fallback at `warn` level through `log`. Route `log` output into our logs so bug reports show it.

## Recommendation for M1

- **Use one code path on all Linux sessions:** `tauri-plugin-clipboard-manager` (or `arboard` 3.7 directly, with `wayland-data-control`), polled every ~400 ms from a Rust background thread. Only react to text that parses as scanner output (handoff §2.5).
- **Use data-control where it exists.** That covers KDE and wlroots natively.
- **On GNOME, rely on arboard's automatic X11 fallback through Xwayland.** Do **not** set or recommend `GDK_BACKEND=x11`; it buys nothing for the clipboard. "Recommend XWayland officially" reduces to "Xwayland must be installed", which it is by default on GNOME 50.
- **Always ship read-on-focus and a Ctrl+V paste handler as well.** They're cheap, and they cover sessions without Xwayland, Flatpak, and the case where polling breaks.
- **Leave global hotkeys out of M1.** If background watching works, they aren't needed for sig pasting. For M4, plan to call the GlobalShortcuts portal through `ashpd` on Wayland (GNOME 48+, KDE, Hyprland), unless `global-hotkey` merges portal support first. Keep the plugin for X11 and Windows/macOS.
- **Test the GNOME fallback in a short prototype** (caveat 1) before M1 relies on it.
