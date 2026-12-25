# Where the EVE client keeps its logs, and what reading them takes

Research for [#526](https://github.com/arrglarks/polarized/issues/526), part of [#274](https://github.com/arrglarks/polarized/issues/274). Written December 2026 against Polarized 0.10.0.

Each finding is marked:

- **[documented]**: the platform's or library's own documentation or source says so.
- **[tool]**: another EVE tool's source or notes say so. CCP hasn't confirmed it.
- **[measured]**: seen in a small test in a temporary folder, not with the EVE client (see [Measurements](#measurements)).
- **[inferred]**: follows from the above, but nobody states it.
- **[unknown]**: not found.

## Summary

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| **Folder** | `EVE\logs` under the Documents known folder, wherever that points | `~/Documents/EVE/logs` | `Documents/EVE/logs` inside the Wine or Proton prefix |
| **Permission needed** | None to read | Yes: the Documents prompt | None as packaged today |
| **Worst case** | An old log kept online only is downloaded when read | The read blocks until the user answers; after a refusal it fails until they change it in System Settings | The prefix isn't where we looked |
| **Change notifications while the client holds the file open** | May be late | **None from FSEvents** until the file is closed | One per write |
| **Listing shows the live size and time** | No, stale until the file is closed | Yes | Yes |

What this means for Polarized:

1. **Poll the open log; don't rely on notifications.** Checking the size of the few live files works the same on every platform. File change notifications don't.
2. **On macOS, the permission is lost at every update**, because the app is ad-hoc signed. Only a stable signature, such as a Developer ID, fixes that.
3. **Do every read off the main thread**, and treat a read that hasn't returned as "waiting for permission".
4. **Always offer a "choose folder" setting.** Every platform has layouts that a search misses.

CCP documents where the *launcher's* logs are, but no CCP page was found that says where the client's chat logs and gamelogs are. All folder paths below rest on other tools and players.

## Windows

### The folder

- The logs are in `EVE\logs\Chatlogs` and `EVE\logs\Gamelogs` under Documents. **[tool]** ([multi-box][multibox], [EVE University][uniwiki])
- Ask Windows for the folder (`FOLDERID_Documents`) instead of building it from the home folder. The `dirs` crate's `document_dir()` does. **[documented]** ([dirs][dirs])
- OneDrive's folder backup (Known Folder Move) redirects Documents into OneDrive and moves its files there. **[documented]** ([Microsoft][kfm]) The known folder follows it "on most setups". **[tool]** ([multi-box][multibox])
- The path under OneDrive varies. Work accounts use `OneDrive - <organization>`. **[documented]** ([Microsoft][cfa]) The Documents folder itself can have a localised name, such as `OneDrive\文档`. **[tool]** ([eve-spai][spai]) So a fixed `OneDrive\Documents` guess is only a fallback. eve-spai looks in every folder whose name starts with `OneDrive`.
- The location can change between runs. Open files can't be moved, so the move fails while the client is running. **[documented]** ([Microsoft][backup]) Looking the folder up at each start is enough. **[inferred]**

### OneDrive

- **Online-only files**: a file's content is downloaded when it is opened, and can't be opened without a connection. Storage Sense can turn unused files into online-only ones. **[documented]** ([Microsoft][fod])
- That can only hit old logs: the one being written is local. **[inferred]** Never open an old log just to read its header. The name already holds the date and character ID.
- To be safe, skip files with `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`. It marks a file whose content isn't all on the machine, and it can be read without a download. **[documented]** ([Microsoft][attrs])
- **Locked files**: a file can't be synced while an app has it open. **[documented]** ([Microsoft][inuse]) So the live log should mostly be left alone while the client runs. **[inferred]** multi-box still reports files "locked mid-sync", and skips that poll when it happens. **[tool]** ([multi-box][multibox])

### Reading and sharing

- Rust's `File::open` shares reading, writing and deleting by default, so our open file doesn't stop the client writing or deleting it. **[documented]** ([Rust][sharemode])
- "EVE writes can briefly hold an exclusive lock", which fails the read. **[tool]** ([EVE-MultiPreview][mp]) Retry at the next poll and don't treat it as an error.
- Defender's controlled folder access, off by default, protects Documents only against changes and deletion. Reading isn't affected. **[documented]** ([Microsoft][cfa]) It can stop the **client** from writing logs at all. **[tool]** ([a player's report][cfaforum], 2018) That is one reason for a folder with no new logs.

## macOS

### The folder

- The native client writes to `~/Documents/EVE/logs`. **[tool]** Current Mac tools read only that path: [ImpactBar][impact] (a native Mac app), [haruspex][haruspex] and [mimir][mimir].
- `~/Library/Application Support/EVE Online/p_drive/User/My Documents/EVE/logs` belongs to the old Wine-based client. EVE University lists it for macOS 10.9.5, and `~/Documents/EVE/logs` from about 10.13. **[tool]** ([EVE University][uniwiki]) The native client replaced the Wine one in [October 2021][native]. wormholesystems and eve-spai still try the old path second. **[tool]** ([wormholesystems][wh], [eve-spai][spai])
- No CCP statement was found on the native client's path. **[unknown]**

### The permission

Everything here applies to an app outside the App Sandbox, which Polarized is.

- **What is guarded**: Desktop, Documents, Downloads, iCloud Drive, network volumes and removable volumes. **[documented]** ([Apple][filesec]) `~/Library/Application Support` isn't on that list, so the old path shouldn't prompt. **[inferred]** Apple says the exact list of protected places isn't documented and can change. **[documented]** ([Apple DTS][dts])
- **When it asks**: the first time the app reads something in Documents that it didn't create and the user didn't pick. **[documented]** ([Apple][plist])
- **What the read does meanwhile**: "the calling thread is actually blocked, waiting for the user to approve or deny". **[documented]** ([WWDC 2019, session 701][wwdc]) There is no timeout in that description, and no public API to ask for the state first: TCC, the system behind the prompt, "has no API surface". **[documented]** ([Apple DTS][dts])
- **After a refusal**: the prompt is shown only once, and the same answer is returned from then on. The read fails with `EPERM` ("Operation not permitted"), not `EACCES`. **[documented]** ([Apple DTS][dts]) In Rust, both are `ErrorKind::PermissionDenied`; `raw_os_error()` tells them apart.
- **Undoing a refusal**: System Settings > Privacy & Security > Files & Folders. **[documented]** ([Apple][filesettings]) Or `tccutil reset SystemPolicyDocumentsFolder io.github.arrglarks.polarized`, after which macOS asks again. **[documented]** ([Apple][plist])
- **No window session**: without a GUI login, nothing is shown and the read is denied. **[documented]** ([Apple DTS][dts])
- **Usage description**: `NSDocumentsFolderUsageDescription` is "optional, but highly recommended". **[documented]** ([Apple][plist]) Without it, the prompt has no reason in it. No entitlement is involved outside the sandbox. **[inferred]**
- **Picking the folder**: a file chosen in an open panel is granted with no prompt, "right away and any time in the future". **[documented]** ([Apple][plist]) Whether choosing the `logs` *folder* covers files the client makes in it later, and whether that grant survives an update of an ad-hoc signed app, is **[unknown]**. It needs a test before we rely on it.

### The signature

- macOS recognises an app across updates by its **designated requirement**. An ad-hoc signed app has one, but "it's tied to that specific version of the code", so macOS "can't track this authorization across versions of your app". **[documented]** ([TN3127][tn3127]) Apple's support engineer says the same of this prompt: with ad-hoc signing "you'll encounter excessive prompts". **[documented]** ([Apple DTS][dts])
- Polarized is ad-hoc signed: `"signingIdentity": "-"` in [`tauri.conf.json`](../../crates/app/tauri.conf.json). The README already warns of the same effect on the keychain.
- So **every update asks for Documents again**, and someone who allowed it before may see the logs stop until they answer. **[inferred]** ImpactBar, also ad-hoc signed, tells users to allow Documents "if prompted". **[tool]** ([ImpactBar][impact])
- A **Developer ID** signature fixes it: `codesign`'s default requirement for one keeps permissions when the app is updated. **[documented]** ([TN3127][tn3127]) It needs a paid Apple Developer Program membership.
- A fixed self-signed certificate might also keep the permission, without fixing the first-launch warning. Untested. **[unknown]**
- What System Settings shows for the previous version's entry after an update is **[unknown]**.

### The hang seen while charting

Listing the folder from a terminal hung twice. That matches a prompt that nobody saw or answered: the thread blocks. macOS attributes the request to the app responsible for the process, here the terminal, so the prompt carries that app's name. **[inferred]**, not confirmed.

A second candidate is iCloud Drive's "Desktop & Documents". Files there can be **dataless** (content only in the cloud), and even listing a folder can wait for the network. Apple's advice is to check `SF_DATALESS` in `st_flags` and to stay off the main thread. **[documented]** ([TN3150][tn3150]) For our reader, both causes look the same: a call that doesn't return.

## Linux

EVE has no native Linux client, so the logs are in the Documents folder *inside* a Wine prefix.

| Setup | Documents folder | |
| --- | --- | --- |
| Steam (Proton) | `<library>/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents` | **[documented]** for the prefix ([Proton FAQ][protonfaq]), **[tool]** for EVE's app ID 8500 ([eve-nexum][nexum]) |
| Steam's own library | `<library>` = `~/.local/share/Steam`, also reached by `~/.steam/steam` | **[tool]** ([eve-nexum][nexum]) |
| Steam library elsewhere | `<library>` = each `"path"` in `steamapps/libraryfolders.vdf` | **[tool]** ([eve-nexum][nexum]) |
| Flatpak Steam | `<library>` = `~/.var/app/com.valvesoftware.Steam/.local/share/Steam` | **[documented]** ([Flathub][flathub]) |
| Snap Steam | `<library>` = `~/snap/steam/common/.local/share/Steam` | **[inferred]** from the snap setting `HOME` to its common folder ([steam-snap][snap]). None of the tools read here look there |
| Lutris | `~/Games/eve-online/drive_c/users/<name>/Documents` | **[tool]** ([intelpy][intelpy], [eve-nexum][nexum]). The user can choose another folder |
| Plain Wine | `~/.wine/drive_c/users/<name>/Documents` | **[tool]** ([eve-nexum][nexum]) |
| Faugus, Bottles and others | Varies, for example `~/Faugus/eve-online/drive_c/…` | **[tool]** ([anjin-intel][anjin]) |

- **`My Documents` or `Documents`**: in a Proton prefix, `My Documents` is a link to `Documents`, so both work. **[documented]** ([Proton][proton])
- **Plain Wine may write to the real `~/Documents`**: Wine links the prefix's Documents to the user's own (`XDG_DOCUMENTS_DIR`). **[documented]** ([Wine][wine]) Proton 10's version of that file has no such link, so there the folder is in the prefix. **[documented]** ([Proton's Wine][protonwine]) So `document_dir()` is worth trying on Linux too. It returns nothing when that setting is missing. **[documented]** ([dirs][dirs])
- **The Windows user name** is `steamuser` in Proton, and usually the Linux user name elsewhere. List `drive_c/users/*` instead of guessing.
- **More than one install** is possible. Prefer the folder with the newest log. anjin-intel does this after walking the home folder 12 levels deep. **[tool]** ([anjin-intel][anjin])
- **Permissions**: the AppImage, `.deb` and `.rpm` aren't sandboxed, so they can read all of these as the same user. **[inferred]** That would change if Polarized were ever shipped as a Flatpak or Snap.

## Following a log

### Does the client hold or buffer the file?

- The client keeps a session's log open while it runs. **[tool]** ([EVE-MultiPreview][mp], [eve-nexum][nexum], both on Windows) Nothing was found about this for the Mac client. **[unknown]**
- Nobody reports the client holding lines back. The tools describe the Local line as written "the moment" the character lands. **[tool]** ([wormholesystems][wh], [eve-nexum][nexum]) How soon it can really be read isn't measured by any of them, so it belongs in the recorded play session.
- A read can end mid-line, or in the middle of a UTF-16 character. The tools read here keep the remainder for the next read. **[tool]**

### Notifications

| Backend in `notify` 8.2.2 | A write to a file that stays open |
| --- | --- |
| **FSEvents** (macOS, default) | Nothing. One event when the file is *closed*. **[measured]**, and in the kernel source the "content modified" event is raised in `vn_close`. **[documented]** ([xnu][xnu]) |
| **kqueue** (macOS, the `macos_kqueue` feature), watching the file itself | An event per write. **[measured]** |
| **ReadDirectoryChangesW** (Windows) | Size and time changes are detected "only when the file is written to the disk", and with caching "only when the cache is sufficiently flushed". **[documented]** ([Microsoft][rdcw]) |
| **inotify** (Linux) | An event per write. **[measured]** |

- A **new** file does raise an event at once with FSEvents. **[measured]** So a watcher can spot a new session on macOS, but not a jump.
- **OneDrive**: multi-box found notifications "unreliable" there and only polls. **[tool]** ([multi-box][multibox]) Microsoft says nothing either way. **[unknown]**
- **Proton**: Wine turns the client's writes into ordinary `write` and `pwrite` calls, so inotify outside the prefix sees them. **[inferred]** ([Proton's Wine][winefile], [inotify][inotify]) inotify sees no changes made remotely on a network drive. **[documented]** ([inotify][inotify])
- `notify` itself lists FSEvents trouble with files "that do not belong to you", large folders and network drives, and points to its polling backend. **[documented]** ([notify][notify])
- EVE-MultiPreview uses a watcher only to wake up early, and polls every 50 to 250 ms anyway. **[tool]** wormholesystems, eve-nexum and ImpactBar only poll. **[tool]** mimir waits for `notify` and rescans every 2 seconds in case an event was missed. **[tool]** ([mimir][mimirshell])

`notify` is already in our dependency tree, but only through `tor-config`, so using it directly would be new.

### Polling

Two separate costs: listing the folder to find new logs, and checking the live ones.

**Checking a live log is cheap**: one size check per logged-in character. On Windows, ask the file, not the listing:

- "When writing to a file, the last write time is not fully updated until all handles that are used for writing are closed." **[documented]** ([Microsoft][filetimes])
- Rust's `DirEntry::metadata()` on Windows returns what the listing said, with no further call. **[documented]** ([Rust][direntry]) Tools saw sizes lag "by minutes" or until the client closed the log. **[tool]** ([eve-spai][spai], [eve-nexum][nexum])
- eve-nexum uses `std::fs::metadata(path)`. eve-spai opens the file and seeks to its end. Both work. **[tool]**
- This also means a "modified in the last 24 hours" filter on the listing can miss the log of a client that has been running for longer. EVE-MultiPreview asks the file itself if it was created or listed as written in the last 7 days. **[tool]** ([EVE-MultiPreview][mp])

**Listing a big folder** costs:

- **Windows**: 75 to 300 ms of processor time for tens of thousands of old logs. Doing it every second cost the game its frame rate, so EVE-MultiPreview now lists every 5 seconds. Asking each of 10,000 files separately "cost most of a processor core". **[tool]** ([EVE-MultiPreview][mp])
- **macOS and Linux**: for 30,000 files, 13 ms and 4 ms for the names alone, and 58 ms and 22 ms with every file's size and time. **[measured]**

The name holds the date, time and character ID (`Local_<date>_<time>_<character ID>.txt`), so it's enough to read names, keep those of characters logged in to Polarized, and look only at the newest of each. Old logs then cost nothing more than their names. The prefix may be localised: eve-spai's tests have `本地_…` for a Chinese client. **[tool]** ([eve-spai][spai]) EVE-MultiPreview, which supports Chinese clients, looks only for `Local_`. **[tool]** Settling that needs real logs.

## Checked against today's packaging

| Platform | Today | Effect on reading logs |
| --- | --- | --- |
| **Windows** | NSIS installer, unsigned | None. Reading Documents needs no permission |
| **macOS** | `.dmg`, ad-hoc signed, not notarized, no `Info.plist` of our own, no in-app updater | The prompt has no reason text, and comes back after every update |
| **Linux** | AppImage, `.deb`, `.rpm` | None. Not sandboxed |

Small changes that would help:

- Add `crates/app/Info.plist` with `NSDocumentsFolderUsageDescription`. Tauri merges it into the bundle. **[documented]** ([Tauri][tauriplist])
- Ask only after the user switches log reading on, so the prompt follows from something they did.

## A design these findings support

1. The user switches it on. Then a thread that nothing else waits for looks for the folder: the one chosen in Settings, else the platform's candidates, else none.
2. List names every few seconds, and at once when a folder watcher reports a new file. Keep the newest Local log of each character logged in to Polarized.
3. Check those files' real size a few times a second, and read what was added.
4. A read that fails is retried at the next poll. A call that doesn't return for some seconds, or `EPERM`, is shown as a state with the way to fix it, and ESI carries on as now.

## Still open

- Does the Mac client keep its log open, and how soon after a jump can the line be read on each platform? (For the recorded play session.)
- Does choosing the `logs` folder in an open panel give lasting access on macOS, including across ad-hoc signed updates?
- Is a Developer ID worth paying for? It would fix this prompt, the keychain one and the first-launch warning (with notarization).
- Where the client's logs go under Snap Steam: worked out above, not seen.
- Do notifications arrive under OneDrive? Polling makes this moot.

## Measurements

A throwaway Rust program with `notify` 8.2.2, in a new folder in the temporary directory:

- **Held-open file**: open a file, watch its folder, append a line each second for 5 seconds, `sync_all`, then close. FSEvents on macOS 26 reported nothing until the close, not even after `sync_all`, while `metadata().len()` was right after every write. kqueue (watching the file) and inotify (Ubuntu container, watching the folder) reported each write within a few milliseconds.
- **New file**: with the folder watched, FSEvents reported a new file about 15 ms after it was made, then nothing for later writes until the close.
- **Listing**: 30,000 files of 2 KB, listed three times, names only and then with `DirEntry::metadata()`. The files were new, so everything was in the disk cache. A first listing after a restart will be slower.

Windows wasn't measured, and neither was the EVE client itself.

## Read but not used

- CCP's own [article on launcher logs][launcherlogs] covers only the launcher: `%APPDATA%\EVE Online\` and `~/Library/Logs/EVE Online`. The page refuses automated readers, so this comes from a search engine's extract of it.
- An ISD volunteer said in 2022 that the client's log folder [can't be changed][isd].

[anjin]: https://github.com/polarn/anjin-intel/blob/8b0a1be8d068ffb2ea06403c4649c4a8c3fc7134/cmd/anjin-intel/detect_linux.go
[attrs]: https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants
[backup]: https://support.microsoft.com/en-us/office/back-up-your-folders-with-onedrive-d61a7930-a6fb-4b95-b28a-6552e77c3057
[cfa]: https://learn.microsoft.com/en-us/defender-endpoint/controlled-folder-access-overview
[cfaforum]: https://forums.eveonline.com/t/client-can-t-save-create-logs-fits-screenshots-and-overview-settings/67764
[direntry]: https://doc.rust-lang.org/std/fs/struct.DirEntry.html#method.metadata
[dirs]: https://docs.rs/dirs/6.0.0/dirs/fn.document_dir.html
[dts]: https://developer.apple.com/forums/thread/678819
[filesec]: https://support.apple.com/guide/security/controlling-app-access-to-files-secddd1d86a6/web
[filesettings]: https://support.apple.com/guide/mac-help/mchld5a35146/mac
[filetimes]: https://learn.microsoft.com/en-us/windows/win32/sysinfo/file-times
[flathub]: https://github.com/flathub/com.valvesoftware.Steam/wiki
[fod]: https://support.microsoft.com/en-us/office/save-disk-space-with-onedrive-files-on-demand-for-windows-0e6860d3-d9f3-4971-b321-7092438fb38e
[haruspex]: https://github.com/mogglemoss/haruspex/blob/f398b8cda18e8b30045b278b1ba088796907657c/CLAUDE.md
[impact]: https://github.com/Fatal1ty/ImpactBar/tree/3171458646266595025e2a07fd4cb27c144080d3
[inotify]: https://man7.org/linux/man-pages/man7/inotify.7.html
[intelpy]: https://github.com/Riftr/intelpy/blob/a59b156420b48fe0b3c75219ac3b89989b6bef9c/intelpy/core/find_eve_chatlogs_dir.py
[inuse]: https://support.microsoft.com/en-us/office/onedrive-shows-this-file-can-t-be-synced-54f6e0d2-41d3-496a-826e-964e59333d7e
[isd]: https://forums.eveonline.com/t/how-to-prevent-logs-and-captures-from-being-saved-in-windows-user-documents-folder/379369
[kfm]: https://learn.microsoft.com/en-us/sharepoint/redirect-known-folders
[launcherlogs]: https://support.eveonline.com/hc/en-us/articles/5885251968796-Launcher-logs
[mimir]: https://github.com/infiquetra/mimir/blob/ab82b9f593a21af86b68e057f4d1677b75340e5d/src/daemon/fsevents_logs.rs
[mimirshell]: https://github.com/infiquetra/mimir/blob/ab82b9f593a21af86b68e057f4d1677b75340e5d/src/app/shell.rs
[mp]: https://github.com/CJKondur/EVE-MultiPreview/blob/c97a7a3a3720e3c44ac134cf9f7c5912a0bfea6e/Services/LogMonitorService.cs
[multibox]: https://github.com/apettey/multi-box/blob/ce2f2667874df2cf0b020cd11959c44f045db915/docs/LOG-FORMATS.md
[native]: https://www.macrumors.com/2021/10/13/eve-online-now-available-for-macs-apple-silicon/
[nexum]: https://github.com/GQuantrill/eve-nexum/blob/b0866087510ce3e40bb29ac6cc080c438640e795/desktop/src-tauri/src/eve_logs.rs
[notify]: https://docs.rs/notify/8.2.2/notify/#known-problems
[plist]: https://developer.apple.com/documentation/bundleresources/information-property-list/nsdocumentsfolderusagedescription
[proton]: https://github.com/ValveSoftware/Proton/blob/proton_10.0/proton
[protonfaq]: https://github.com/ValveSoftware/Proton/wiki/Proton-FAQ
[protonwine]: https://github.com/ValveSoftware/wine/blob/proton_10.0/dlls/shell32/shellpath.c
[rdcw]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw
[sharemode]: https://doc.rust-lang.org/std/os/windows/fs/trait.OpenOptionsExt.html#tymethod.share_mode
[snap]: https://github.com/canonical/steam-snap/blob/facfccb7550337d480f5f467fa8773f98e4be45a/snap/snapcraft.yaml
[spai]: https://github.com/Amryu/eve-spai/blob/ecd905e287d2a9ec799eeee53c83e50ea10cd600/app/src/logpaths.rs
[tauriplist]: https://v2.tauri.app/distribute/macos-application-bundle/
[tn3127]: https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements
[tn3150]: https://developer.apple.com/documentation/technotes/tn3150-getting-ready-for-data-less-files
[uniwiki]: https://wiki.eveuniversity.org/EVE_logs
[wh]: https://github.com/wormholesystems/wormholesystems/blob/cfea7c1dc7d4cbb3e0016efbd55c1bebf58f8796/desktop/src/chatlog.rs
[wine]: https://github.com/wine-mirror/wine/blob/4b6832c74120862389b8a273a68a00efd1fbc288/dlls/shell32/shellpath.c
[winefile]: https://github.com/ValveSoftware/wine/blob/proton_10.0/dlls/ntdll/unix/file.c
[wwdc]: https://developer.apple.com/videos/play/wwdc2019/701/
[xnu]: https://github.com/apple-oss-distributions/xnu/blob/f6217f891ac0bb64f3d375211650a4c1ff8ca1ea/bsd/vfs/vfs_vnops.c#L887-L893
