# Edit-surface inventory

How every edit surface in the Polarized desktop UI behaves today, as of `main` @ a20ef6b. This is evidence for the decision tickets of [Wayfinder: consistent editing interactions across the UI](https://github.com/arrglarks/polarized/issues/263), resolving [Inventory every edit surface in the UI](https://github.com/arrglarks/polarized/issues/276). It describes, and doesn't recommend.

An **edit surface** is anything that changes the map, a setting or the app's state when you act on it. Controls that only show information, or only move the view (such as CentreButton), are left out. Paths are relative to `crates/app/ui/src/` or `crates/app/ui/src/lib/` as each part says. Rust paths are relative to `crates/app/src/`. The inventory comes from reading the code, and nothing was run, so the few native-browser behaviours that couldn't be settled are marked *unsure*.

There are three parts: **A**, the app shell, menus, dialogs and toasts; **B**, the map canvas and what floats on it; **C**, the side panels. Each has one table per surface, then the surfaces that mix commit models, then the oddities.

## Findings that cut across surfaces

1. **Commit models.** Header dialogs (Join, Leave, Create, Rename) are native modal `<dialog>`s that apply on OK. Menus and the canvas apply at once. The side panels mix at-once controls with Save forms, sometimes inside one `<form>` (ConnectionPanel's per-end form: the Sig select saves at once, Type waits for Save, the type chips save at once). There are fifteen surfaces that mix commit models, listed in A, B and C.
2. **Undo.** Rust has one undo: `undo_removal`/`forget_undo`, behind UndoToast, and only after a cascade removal confirmed in RemovalBar (`shell/undo.rs`). Everything else is reversed, if at all, by doing the opposite action. Switching maps silently drops the pending undo. The buttons labelled "Undo" and "Undo EOL" in the panels clear a report; they aren't undo.
3. **Destructive actions without a confirm:**
   - "Collapsed", "Mass reduced" and "Mass critical"
   - deleting an unclaimed signature (× or the offer's Remove)
   - Keep on a non-founding conflict
   - dismissing a signature prompt
   - "Log out", which removes the keychain login
   - switching off the EVE-Scout import, which retires every import on the map, for everyone
   - the UndoToast ×

   Leave, switching off the last character on a gated map, and cascade removals (through RemovalBar) do ask first. For a signature, whether × deletes at once or goes through RemovalBar depends on Rust's answer, and the UI doesn't say which in advance.
4. **Esc.**
   - The only app-level Esc listener is RemovalBar's `<svelte:window onkeydown>` (`RemovalBar.svelte:70`). It ignores no target, so Esc in any field, search or dialog also cancels a removal preview.
   - Native `<dialog>` handles Esc on its own. Nobody listens for `cancel`, so Esc closes a dialog even while its command runs, and the command still completes.
   - Panels and menus have no Esc at all: it closes nothing and reverts nothing.
5. **Enter.**
   - Enter submits the dialog forms and the panels' Save forms.
   - In SystemSearch, Enter commits the first hit at once, which may still be the previous query's hit.
   - In PolicyPicker, Enter looks up a name, while Enter in the Create dialog's Name field submits.
   - Enter on a focused canvas card only highlights it inside Svelte Flow. It doesn't select the system in Rust or open a panel.
6. **Focus.**
   - Dialogs autofocus their field.
   - Menus, panels, RemovalBar (`role="alertdialog"`), the CharactersMenu confirm boxes and UndoToast never take focus.
   - A closed dialog relies on the browser's own `<dialog>` focus restore (unsure on WebKitGTK and WKWebView). Nothing else returns focus to its opener: closing a panel, menu or bar leaves focus on `body`.
7. **Unsaved edits.**
   - Every draft (panel text fields, the Rename dialog) is seeded once from props and never refreshed from a push. Save then writes the stale draft over a peer's change, with no notice.
   - SystemPanel's Label and Notes are always saved together, so editing one clobbers a peer's change to the other.
   - A panel draft is dropped silently when the panel closes, when the selection changes (a click, or your character's jump moving the Rust selection) and, for signatures, when another row's ✎ or Add is opened or a Save fails.
   - `conflict.ts` is about a signature claimed twice, not about edit collisions.
8. **Paste.** The window paste handler (`MapView.svelte:309`, `paste.ts:65-74`) skips `INPUT`, `TEXTAREA` and contenteditable, but not `SELECT`, `.nokey` or an open dialog. `.nokey` is used nowhere in the app.
9. **Buttons.**
   - `primary` is used on dialog OK buttons and in SignaturePanel, including the offer's destructive "Remove".
   - There's no global `.danger`: four components define their own (LeaveDialog, CharactersMenu, RemovalBar, ConnectionPanel), and they look different: a filled button in LeaveDialog, CharactersMenu and RemovalBar, but red text in ConnectionPanel.
   - The openers of destructive actions ("Leave map…", "Log out") get no danger style.
   - RemovalBar's button says "Remove" even when the preview re-points a signature or resets it to unknown.
   - Busy labels ("Joining…", "Leaving…") and double-submit guards are uneven.


## A. App shell, header menus, dialogs, toasts

Scope: `src/App.svelte` and `src/lib/{MapSwitcher,MapMenu,EveScoutChip,PeersMenu,CharactersMenu,JoinDialog,LeaveDialog,CreateMapDialog,PolicyPicker,MapNameDialog,Notices,UndoToast}.svelte`, with `characters.ts`, `mapName.ts`, `undo.ts`, `sharing.ts`, `gated.ts`, `topic.ts`, `errors.ts`, `eveScout.ts`. Paths below are relative to `crates/app/ui/src/`. The code was read, not run.

Facts that hold for every row unless a row says otherwise:

- **Button classes.** `button.primary` is the only global button class (`app.css:84`). There is no global `.danger`: `LeaveDialog.svelte:78` and `CharactersMenu.svelte:418` each define their own copy.
- **The modal dialogs** (Join, Leave, Create, Rename) are native `<dialog>` elements opened with `showModal()` in an `$effect`. Each one listens only for `close` (`onclose={onClose}`). None listens for `cancel`. So **Esc** is the browser's built-in dialog cancel. It fires in any focused control, text fields included, and nothing stops it, even while a command is running (see Oddities). Cancel calls `dialog.close()`. Clicking the backdrop does nothing, because there is no click-outside handler. Each dialog is mounted by `{#if dialog === …}` in `App.svelte:172-187`, so closing it unmounts it and throws the draft away. Reopening starts fresh.
- **Focus on dialog open.** `showModal()` focuses the field marked `autofocus`.
- **Focus after a dialog closes** comes from the browser's own `<dialog>` focus restore; the code does nothing for it. It returns to the opener only if that element still exists. How WebKitGTK and WKWebView handle this: unsure.
- **Header menus** (Map, Peers, Characters) are plain toggles (`open = !open`) with an absolutely positioned panel. None has an Esc handler, a click-outside handler or any focus management. Only clicking the toggle button again closes one. Several can be open at once. Each component stays mounted while its panel is hidden, so its local state (`pending`, `asking`) lasts while the panel is closed. In `App.svelte:120,133` none of them is keyed on the map, so an open panel stays open when the active map changes and shows the new map.
- **Errors.** Menus send command failures to `Notices`, a persistent red toast (`App.svelte:77-79`). Dialogs show failures inline (`<p class="error" role="alert">`) and stay open.
- **Undo.** The only undo path Rust offers is `undo_removal`/`forget_undo` (`crates/app/src/commands.rs:709,721`), and it covers cascade removals only. No control in this scope has its own undo. Where a row says "reverse by …", that means doing the opposite action by hand.

---

### App shell (`App.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Empty state: "Create a map" (`App.svelte:109`) | opens Create dialog | n/a | n/a | no | activates button | nothing | moves to dialog autofocus field | n/a | `primary` "Create a map" |
| Empty state: "Join a map" (`:112`) | opens Join dialog | n/a | n/a | no | activates | nothing | to dialog textarea | n/a | none, "Join a map" |
| Header: "Join map" (`:143`) | opens Join dialog | n/a | n/a | no | activates | nothing | to dialog textarea; native restore on close (likely back here) | n/a | none, "Join map" |
| Header: "New map" (`:144`) | opens Create dialog | n/a | n/a | no | activates | nothing | to dialog name input; native restore on close | n/a | none, "New map" |

The same two actions are labelled differently in the empty state and the header: "Create a map" / "New map" and "Join a map" / "Join map". In the empty state Create is `primary`; in the header neither button is.

### MapSwitcher (`lib/MapSwitcher.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Active map `<select>` (`:14-22`) calls `set_active_map` (`App.svelte:81-87`) | at once (`onchange`) | none (the native dropdown can be dismissed before choosing) | reverse by picking the old map. **Side effect:** switching closes the UndoToast (`UndoToast.svelte:47-49`) and Rust drops the pending removal undo (`bindings.ts:244-248`), so the undo is lost for good. MapView is `{#key}`-ed on map id (`App.svelte:160`), so drafts in the map view are thrown away too. | no / none (but see the lost undo) | native select behaviour | native (closes the dropdown) | stays on the select | `value={active?.map_id}` is one-way. A failed switch leaves the select showing the chosen map until the next `maps` push (unsure whether one comes). | none |

### Map menu (`lib/MapMenu.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Toggle "Map" (`:50`) | toggles panel | click again | n/a | no | toggles | nothing (no handler) | stays on toggle; nothing moves into the panel | n/a | class `map-button`, "Map" |
| "Rename…" (`:55`) | closes panel, opens Rename dialog (`:32-35`) | n/a | n/a | no | activates | nothing | button is unmounted (panel closes), so focus goes to the dialog input; on close the native restore has nothing to go back to (unsure where it lands, probably `body`) | n/a | class `rename`, "Rename…"; disabled until `map.arrived` |
| Checkbox "Import EVE-Scout connections" (`:57-62`) calls `set_eve_scout_import` | at once (`onchange`) | none | reverse by ticking again; Rust restores the retired imports (`MapMenu.svelte:2-5`) | yes, shared: "Off retires every import on the map at once" for everyone (`bindings.ts:37-40`) / no confirm | none (Space toggles) | nothing | stays | `checked` follows the topic. A peer's push updates it. Disabled while `saving` and until the view arrives (`:60`). On failure the box may show the unapplied state until the next push (unsure). | n/a |

### EveScoutChip (`lib/EveScoutChip.svelte`)

The chip is **not an edit surface**. It is an `<a>` that opens eve-scout.com in the system browser through `open_eve_scout` (`:40`, `eveScout.ts:22-29`) and changes no map, setting or app state. It is listed here only so the gap is accounted for.

### Peers menu (`lib/PeersMenu.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Toggle "Peers: N" (`:78-86`) | toggles panel | click again | n/a | no | toggles | nothing | stays | n/a | class `peers-button` (+`trouble`), "🔒 Peers: …" |
| "Leave map…" (`:140`) | opens LeaveDialog (`App.svelte:137`) | n/a | n/a | opens a destructive confirm | activates | nothing | to the dialog (no autofocus field, so the browser picks the first focusable element, likely Cancel; unsure). The Peers panel **stays open** behind it. | n/a | class `leave` (neither primary nor danger), "Leave map…" |
| "Copy invite" (`:141-148`) calls `copy_invite` | at once (writes the clipboard) | none | n/a | no / none. An info notice warns about sharing (`:66-68`). | activates | nothing | stays | n/a | `primary`, "Copy invite" / "Copying…"; disabled while `copying` or before arrival |

### Characters menu (`lib/CharactersMenu.svelte`, `lib/characters.ts`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Toggle "Characters (n)" (`:200-207`) | toggles panel | click again | n/a | no | toggles | nothing | stays | `asking`/`pending` survive closing the panel | none (+`trouble`), "Characters (n)" + "!" badge |
| "Log out" per character (`:238`) calls `logout_character` | at once | none | none (log in again) | **yes**: removes the login from the OS keychain (`bindings.ts:63`) / **no confirm** | activates | nothing | the row disappears, focus is lost (unsure where it goes) | n/a | none, "Log out"; no busy guard |
| Map switch checkbox per character × map (`:257-268`) calls `set_character_switch` | at once, but Rust may answer by asking first (`NeedsConfirmation`, `NeedsGateLogin`, `NeedsLastOffConfirmation`; `characters.ts:162-191`) | none on the box itself; the follow-up questions have Cancel | reverse by toggling. Off on a gated map's last character disconnects you. | turning off the last character on a gated map: yes / inline confirm box (below). Otherwise no. | none (Space) | nothing | stays | The box is forced back to the topic value right away (`:265`); it shows only what Rust pushes, so there is no draft. Disabled while `checking` or `browser` (`:260`); no guard for an ungated quick double toggle. | n/a |
| Shared-character ask box (`:210-217`), shown at the top of the panel, not by its row | "dialog"-like: an inline `role="alertdialog"`, applies on its button | "Cancel" (`asking = null`) | none from Rust (one-time setting; reverse by switching off) | no / it *is* the confirm | activates the focused button | nothing | **no focus moved** to the box | Lasts after the panel closes. Not cleared by topic pushes. | none, "Cancel"; `primary`, "Switch on" (no busy guard, `:177-188`) |
| Row note "gateLogin" (`:291-304`) | inline confirm, then runs the gate login in the browser, then switches on (`:136-146`) | "Cancel" (`setPending(null)`) | n/a | no / it is the prompt | activates | nothing | not moved | kept in `pending` while the panel is closed | none, "Cancel"; `primary`, "Log in for gating" |
| Row note "browser" waiting (`:282-288`) | n/a | "Cancel" calls `cancel_login` (`:163-166`) | n/a | no | activates | nothing | not moved | — | none, "Cancel" |
| Row note "lastOff" (`:305-318`) calls `switch_off_last_character` | inline confirm | "Cancel" | reverse by switching on again (gate check may apply) | **yes**: disconnects you from the gated map (`characters.ts:188-189`) / inline confirm | activates | nothing | not moved | kept in `pending` while the panel is closed | none, "Cancel"; `danger` (local class), "Switch off" |
| Expired gate login: "Log in for gating" (`:244-252`) calls `gate_login_character` | at once (opens the browser) | while waiting: "Cancel" (`:239-243`) calls `cancel_login` | n/a | no | activates | nothing | not moved | — | `primary`, "Log in for gating"; then none, "Cancel" |
| "Log in a character" (`:326-328`) calls `login_character` | at once (opens the browser) | "Cancel" (`:330`) calls `cancel_login` | log out | no | activates | nothing | stays (the button becomes disabled; unsure whether focus is kept) | — | `primary`, "Log in a character" / "Waiting for the browser…" / "Saving to your keychain…" (`characters.ts:45-57`); disabled while `phase !== null`; none, "Cancel" |

### Join dialog (`lib/JoinDialog.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Invite `<textarea>` (`:66-74`) | dialog. Typing only previews (`preview_invite`, debounced 300 ms, `:26-42`, read-only). | Cancel / Esc | — | — | **inserts a newline**; nothing in the textarea submits by keyboard | native dialog cancel, which closes and unmounts | autofocus on open | thrown away on close. A failure clears on the next submit, not on edit. | — |
| "Join" (`:114`) calls `join_map` | dialog OK | — | none (leave the map afterwards) | no | submit | — | after success the dialog unmounts; native restore to the opener | — | `primary`, "Join" / "Joining…"; disabled if `busy` or blank |
| "Cancel" (`:113`) | closes | — | — | — | — | — | — | draft thrown away | none, "Cancel" |

### Leave dialog (`lib/LeaveDialog.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| "Leave map" (`:43`) calls `leave_map` | dialog OK | Cancel / Esc | **none**: "you need a new invite" (`:35-36`) | **yes** / this is the confirm | activates the focused button. There is no text field, so Enter only does something on a focused button. | native dialog cancel; closes | no autofocus, so the browser picks (likely the first button, Cancel; unsure) | n/a | `danger` (local), "Leave map" / "Leaving…"; disabled while `busy` |
| "Cancel" (`:42`) | closes | — | — | — | — | — | native restore to "Leave map…" in the still-open Peers panel | — | none, "Cancel" |

### Create map dialog (`lib/CreateMapDialog.svelte`) + PolicyPicker (`lib/PolicyPicker.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Name `<input>` (`Create:50-56`) | dialog | Cancel / Esc | — | — | implicit form submit, which does nothing while the Create button is disabled or `!ok` (`:28`) | native dialog cancel | autofocus on open | thrown away on close | — |
| Radio "Anyone with an invite" / "Only characters in these corps and alliances" (`:63-69`) | dialog (local) | — | — | — | implicit submit (unsure for radios in WebKit) | native cancel | — | Switching to "Anyone" unmounts PolicyPicker (`{#if gated}`, `:71`). The parent's `policy` list is kept but not sent (`:33`), and it comes back when you switch to gated again. The picker's own typed `text`, `choices` and `problem` are lost. | — |
| Picker: "Exact corp or alliance name" `<input>` (`Picker:95-101`) | local draft. Calls `resolve_policy_name` (a read-only lookup), then adds to the draft list. | — | — | — | **looks up** (`onkeydown` with preventDefault, so the form is not submitted), even when the field is blank (returns early) | native dialog cancel. **Closes the whole dialog**; the picker cannot be backed out of alone. | — | text cleared after a successful lookup; kept on failure | — |
| Picker: "Add" (`:102-104`) | local draft | — | remove with "×" | no | activates | — | — | — | none (`type=button`), "Add" / "Looking up…"; disabled if busy, blank or full |
| Picker: suggestion "+ Name" (`:87-89`) | local draft | — | "×" | no | activates | — | — | — | none, "+ {name}" |
| Picker: "Which one?" choice (`:110-112`) | local draft | — | "×" | no | activates | — | — | choices cleared by the next lookup | none, "+ corp/alliance {name}"; disabled when full |
| Picker: chip "×" (`:77`) | local draft | — | re-add | no (draft only) / none | activates | — | the chip is removed, focus is lost | — | none, "×" (aria-label "Remove {name}") |
| "Create" (`Create:83`) calls `create_map` or `create_gated_map` | dialog OK | — | none. The gated policy is fixed for the map's life (`:74`). | no | submit | — | unmounts; native restore | — | `primary`, "Create" (**no "Creating…" text** while busy, unlike Join and Leave); disabled while `busy` or `!ok` |
| "Cancel" (`:82`) | closes | — | — | — | — | — | — | name and policy thrown away | none, "Cancel" |

### Rename dialog (`lib/MapNameDialog.svelte`, `lib/mapName.ts`; mounted at `App.svelte:178-186`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Name `<input>` (`:54-60`), pre-filled from `initial` | dialog | Cancel / Esc | — | — | implicit form submit, which runs `rename_map` if the name is valid | native dialog cancel | autofocus (the text is not selected) | `name` is read from `initial` **once** (`:20-21`, `state_referenced_locally`). A peer's rename pushed through `maps` **does not update the draft** and shows no conflict notice. Submitting **overwrites** the peer's name. Thrown away on close. | — |
| "Rename" (`:70-76`) calls `rename_map` | dialog OK | — | none (rename again) | no | submit | — | unmounts; native restore has no opener (the Map panel closed itself) | — | `primary`, `{submitLabel}` = "Rename" (no busy label); disabled while `busy` or invalid |
| "Cancel" (`:69`) | closes | — | — | — | — | — | — | — | none, "Cancel" |

### Notices (`lib/Notices.svelte`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Notice "×" (`:52`), UI state only | at once | — | — | no | activates | nothing | the item is removed, focus is lost | Info notices close themselves after 6 s (`:12,18-21`); problems stay | none, "×" (aria-label "Dismiss") |

### Undo toast (`lib/UndoToast.svelte`, `lib/undo.ts`)

| Surface / control | Commit | Cancel | Undo | Destructive / confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| "Undo" (`:76`) calls `undo_removal` | at once | — | this *is* the Rust undo; nothing undoes the undo | no | activates | **nothing** (no handler) | the toast is **not focused** on open. After a click the toast unmounts and focus is lost. | — | none, "Undo" (not primary) |
| "×" (`:77`) calls `forget_undo` | at once | — | **none**: the undo token stops working | yes (gives up the undo for good) / no confirm | activates | nothing | — | It closes itself after 15 s (`undo.ts:9`), which also calls `forget_undo` (`:45`). The timer pauses **only on mouse hover** (`:72-73`), not on keyboard focus. A newer removal replaces the toast. Switching map closes it through `close()` without `forget_undo`, and Rust drops the token itself (`:47-49`). | class `close`, "×" (aria-label "Dismiss") |

---

### Surfaces that mix commit models

1. **CharactersMenu panel.** Most controls apply at once (`Log out` `:238`, switch checkboxes `:257-268`, `Log in a character` `:326`). Inside the same panel, inline confirm boxes wait for their own button: the shared-character ask (`:210-217`), `gateLogin` (`:291-304`) and `lastOff` (`:305-318`). Whether a checkbox applies at once or asks first depends on Rust's answer (`characters.ts:162-191`).
2. **CreateMapDialog + PolicyPicker.** The modal applies on "Create" (`CreateMapDialog.svelte:83`). The picker's Enter (`PolicyPicker.svelte:100`) and "Add" (`:102`) call Rust right away (`resolve_policy_name`, read-only) and change the draft list at once, while Enter in the Name field submits the form.
3. **JoinDialog.** It applies on "Join", but typing calls Rust in the background (`preview_invite`, `JoinDialog.svelte:26-42`, read-only).
4. **MapMenu.** "Rename…" opens a modal dialog (`MapMenu.svelte:55`), while the EVE-Scout checkbox next to it applies at once (`:57-62`).
5. **PeersMenu.** "Copy invite" acts at once (`PeersMenu.svelte:141`), while "Leave map…" in the same row opens a confirm dialog (`:140`).

### Oddities

- **Esc while a command runs.** Esc, or the Cancel button, closes a dialog even while `busy`. Nothing intercepts `cancel`. The component unmounts but the command still finishes, so a join, leave, create or rename can complete after the user "cancelled" (`JoinDialog.svelte:44-57`, `LeaveDialog.svelte:15-28`, `CreateMapDialog.svelte:26-41`, `MapNameDialog.svelte:32-45`). Cancel is never disabled while busy.
- **Busy labels differ.** Join shows "Joining…" and Leave shows "Leaving…"; Create and Rename have no busy label.
- **`.danger` is not global.** It is redefined locally in `LeaveDialog.svelte:78` and `CharactersMenu.svelte:418`. The openers for destructive actions ("Leave map…", "Log out") get no danger styling, and "Log out" has no confirm although it removes the keychain login.
- **Menus have no keyboard close.** They ignore Esc and outside clicks, focus is never moved into them, and several can be open at once. The CharactersMenu inline confirm boxes (`role="alertdialog"`) get no focus either.
- **Peers panel after Leave.** The panel stays open behind LeaveDialog, and after a successful leave it shows the new active map, because PeersMenu is not keyed on the map (`App.svelte:133`).
- **Dialogs can retarget mid-edit.** Rename's `mapId` (`App.svelte:179`) and Leave's `map` (`:175`) follow `activeMap`. If Rust changed the active map while the dialog was open, the rename or leave would hit the new map. The modal blocks the switcher, so this would need a change from Rust's side. Unsure whether that can happen.
- **Rename has no conflict handling.** The draft is never refreshed from a peer's push and no conflict notice is shown. Submitting the unchanged name is allowed; whether Rust records that as a change is unsure.
- **Errors show in two places.** Dialogs show them inline and keep the dialog open; menus send them to persistent `Notices`; CharactersMenu row failures are inline (`:289-290`); PolicyPicker shows its error in place of the count line (`PolicyPicker.svelte:116-118`). JoinDialog's error stays until the next submit, even after the text is edited.
- **Double-submit guards are uneven.** The dialogs use `busy`, MapMenu uses `saving` and Copy invite uses `copying`. "Switch on" (`CharactersMenu.svelte:215`), "Log out" (`:238`) and the "Log in for gating" buttons in the gateLogin box (`:298-302`) and the expired-login note (`:247-251`) have no guard.
- **Switching maps loses the undo.** It closes the UndoToast and Rust drops the undo token, with no warning (`UndoToast.svelte:47-49`).
- **The undo toast is hard to reach by keyboard.** Its timer pauses on mouse hover only, it never takes focus and it has no Esc handling, so keyboard users get 15 s to Tab to it.
- **A window Esc listener outside this scope.** `RemovalBar.svelte:70` listens for Esc on the window without ignoring text fields. If a removal bar is up when a dialog opens, Esc in the dialog would both close the dialog and cancel the removal preview (unsure whether the two can be up together).
- **A paste can reach the map through a dialog.** `MapView.svelte:309` has a window `paste` handler that skips only text-entry targets (`:281`). Pasting while focus is on a dialog *button* (for example JoinDialog's Cancel) would likely run `paste_scan` on the map behind the modal. Unsure; not tested.

## B. The map canvas and what floats on it

Paths are relative to `crates/app/ui/src/lib/` unless they say otherwise. Rust paths are relative to `crates/app/src/`.

**Not on the canvas at all.** MapView turns off every built-in Svelte Flow editing gesture: `nodesDraggable={false}`, `nodesConnectable={false}`, `deleteKey={null}`, `selectionKey={null}`, `multiSelectionKey={null}` (MapView.svelte:374-379). flow.ts:93 also sets `draggable/connectable/deletable: false` on every node, and edges are `selectable/deletable/focusable: false` (flow.ts:132-169). So there is no drag-to-move, no drag-to-connect, no key deletion, no box select and no context menu (no `oncontextmenu` handler anywhere). Handles are invisible and take no pointer events (SystemNode.svelte:83-90).

**View-only, so excluded.** CentreButton (only pans, CentreButton.svelte:16-23), Svelte Flow `<Controls>` zoom/fit, the pan/zoom memory (viewports.ts, `onmoveend` at MapView.svelte:372), follow.ts, layout.ts, GroupPath.svelte and UnknownPath.svelte (not clickable: `pointer-events:none`, MapView.svelte:626-629, 674-677), PresenceList and the outline on hover.

Column key: **Commit** means at once / Save / dialog. **Undo** means what exists afterwards. **Destr./Confirm** means destructive, and whether it asks first.

---

### 1. Canvas selection and panel opening (MapView.svelte)

These change app state (the Rust-held selected system, which is the paste target, or which panel is open). None of them writes to the map document.

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Click a system card | at once: local `selected` is set first, then `commands.selectSystem` (MapView.svelte:268-277, 381-389) | none | select another one (no undo) | no / no | Svelte Flow node keydown: Enter or Space calls only Svelte Flow's internal `handleNodeSelection` (NodeWrapper.svelte:178-184), **not** `onnodeclick`. So Enter on a focused card does not select it in Rust and opens no panel | Esc on a focused card: Svelte Flow-internal unselect and blur only. Rust's selection stays | Click: Svelte Flow's node wrapper is focusable (`focusable` is not turned off for nodes). The panel gets no focus (unsure: the panel may autofocus, which is the other auditor's area) | Clears `openConnection` and `openUnknown` (268-271), which destroys a ConnectionPanel or UnknownPanel. A different system re-keys SystemPanel (`{#key selectedCard.id}`, 453). Any draft in a closed or re-keyed panel is dropped without a prompt | n/a |
| Click empty canvas (pane) | at once: `select(null)` and `selectSystem(map, null)` (391) | none | none | Closes every panel / no confirm | n/a | n/a | Focus is not moved; the panel unmounts, so focus inside it goes to body (unsure) | **Closes whichever panel is open** (system, connection or unknown) and silently drops its draft | n/a |
| Click a connection line, or its label | at once, local only: `openConnectionPanel` (MapView.svelte:167-170, 392-394; label at ConnectionPath.svelte:83 through openConnection.ts) | none | n/a | no | The edge is `focusable:false` (flow.ts:156), so there is no keyboard path. The label is a plain clickable div with no tabindex (unsure: EdgeLabel may add one) | none | No focus is moved | Closes the UnknownPanel (`openUnknown=null`). It takes the panel slot over SystemPanel (`{#if connectionLine}` comes first, 426), so SystemPanel unmounts and its draft is lost. Rust's selection is unchanged | n/a |
| Click an unknown-system ghost card | at once, local only (384-386) | none | n/a | no | Same as a system card: Enter selects only inside Svelte Flow and does not open the panel | Same as a system card | none | Closes the ConnectionPanel. Rust's selection is unchanged. The SystemPanel unmounts behind it (the unknown panel is second in the `{#if}` chain) | n/a |
| Click a dead-ends group card (GroupCard) | at once, view-local: `unfoldedHubs.unfold` (MapView.svelte:101-104, 382-383; folding.ts:59). Nothing is written to Rust | the Fold button below | Fold button | no | Same focus quirk (focusable node; Enter does not fire `onnodeclick`) | none | none | n/a | n/a |
| "Fold ‹hub›'s N dead ends" button (`.folds`, MapView.svelte:347-355) | at once, view-local (106-109) | n/a | click the group card again | no | native button | none | The button unmounts after the click, so focus is lost | n/a | no class: `Fold {name}'s {n} dead ends` |

**Rust push of the same thing.** `$effect(() => selected = view.selected)` (MapView.svelte:145-147) overwrites the local selection on every push. Rust moves the selection when a switched-on character jumps (paste.rs:7-10), so a jump re-keys SystemPanel and drops its draft. A ConnectionPanel survives a selection push because `openConnection` takes precedence. If the open connection disappears (for example a peer removed it), `connectionLine` becomes null and the panel closes silently, but `openConnection` keeps the stale id (118, never cleared). An Undo that brings the connection back therefore **reopens its panel** (oddity). The UnknownPanel closes when its unknown expires (135-139) or is claimed.

### 2. Panel resize handle (MapView.svelte:405-425)

This is a preference saved to localStorage (`saveWidth`, panelWidth.ts).

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Drag the separator | at once; saved on pointerup or cancel (250-254) | none (no Esc to abort a drag) | drag back, or double-click | no | none | none | tabindex=0; pointer capture | n/a | n/a |
| ArrowLeft / ArrowRight while it has focus | at once, saved on each key (256-262) | none | press the opposite arrow | no | none | none | Focus stays | n/a | n/a |
| Double-click | at once, resets to `DEFAULT_WIDTH` and saves (424) | none | none | no | none | none | n/a | n/a | n/a |

### 3. Toolbar searches: "Add a home" and "Pin a system" (SystemSearch.svelte as used at MapView.svelte:318-331)

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Text field (`type="search"`) | typing only searches (`oninput`, SystemSearch.svelte:26-31) | clear the text | n/a | no | **Enter submits the form and commits `hits[0]` at once** (39-42). If no hits have arrived yet it does nothing. While a newer search is still pending it commits the **previous** query's first hit (hits are only replaced when an answer arrives, 30) | No handler of its own. A native `type=search` field may clear itself on Esc (WebKit; unsure on WebKitGTK), and clearing fires `oninput`, which empties the hits. **RemovalBar's window Esc fires here too** when a removal is shown | Stays in the field after an Enter commit; the query is cleared (34-35) | The query survives blur, and **the hits list stays open after blur** (there is no blur or outside-click close). MapView is re-keyed per map in App.svelte:160, so a map switch resets it | n/a |
| A hit row button | at once: `addHome` (`commands.addHome`, MapView.svelte:292-298) or `pin` (`commands.pinSystem`, 300-306) | none | No UndoToast. The opposite command (`remove_home` or `unpin_system`, shell/edits.rs:31, 57) is reached through SystemPanel, not here | no / no | native button | as above | The clicked button unmounts (`hits=[]`), so focus is lost to body | n/a | no class. Label: `{class} {name} {region} Add home`, or `… Pin` (the `actionLabel` span, 64) |

No arrow-key navigation. `role="listbox"` holds plain buttons, not options (57-60).

### 4. Ctrl+V scan paste (MapView.svelte:279-290, 309)

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| `<svelte:window onpaste>` | at once: `commands.pasteScan(map, selected, text)`. Rust writes added and updated signatures immediately (shell/paste.rs:154-162) | none | **none** (no undo for a paste). Missing sigs are only *offered* (SignaturePanel's offer, then RemovalBar). Updated fields overwrite earlier values | Overwrites updated sigs / no confirm | n/a | n/a | Focus is unchanged. The outcome comes back as a notice | Not applicable to drafts. The offer lasts until the system's signatures change (shell/mod.rs:689-691) | n/a |

**What the paste handler skips.** `isTextEntry` (paste.ts:65-74) skips only `INPUT` (any type, including checkbox, radio and button), `TEXTAREA` and `isContentEditable`. It does **not** skip `SELECT`, `.nokey` (no `.nokey` exists anywhere in `ui/src`), or a focused button or link. It ignores open modal `<dialog>`s: Ctrl+V while a MapNameDialog/JoinDialog/CreateMapDialog/LeaveDialog has focus on a button pastes a scan into the map behind it. It sends the UI's possibly optimistic `selected`. With `null`, Rust uses its own selection (shell/paste.rs:149).

### 5. RemovalBar: cascade-removal confirm bar (RemovalBar.svelte, removal.ts)

It is shown while Rust holds a pending preview (`view.removal`, MapView.svelte:338-346). It is started elsewhere: ConnectionPanel.svelte:293 (`previewConnectionRemoval`) and SignaturePanel.svelte:84, 107 (`removeSignatures` / `removeSignature`, which preview a cascade or delete an unclaimed sig at once, shell/removal.rs:262-272). It is non-modal: `role="alertdialog"`, but it does not trap or take focus.

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Remove (plain preview, which includes the **repoint and "set back to unknown"** previews, removal.ts:36-40) | **Save-like**: the bar is itself the confirm step. `confirmRemoval` (37, 112) | Cancel or Esc, which calls `cancelRemoval` and writes nothing (shell/removal.rs:224-229) | **UndoToast** (shell/undo.rs:37-54; UndoToast.svelte), about 15 s and held while the pointer is over it. Only if the removal marked anything (undo.rs:38-40); only the latest removal; dropped on a map switch | yes / this bar *is* the confirm | native button (Enter on a focused button) | see the Esc row | No focus on open. After commit the bar unmounts and a focused button is lost to body. It does not return to the opener (the panel's Remove button) | n/a | `danger`: **"Remove"**, even when the headline says "Pointing ABC-123 at X instead of Y" or "Setting … back to unknown" (oddity) |
| Keep ‹A› / Keep ‹B› (no home reached, 80-91) | Hover **or focus** calls `previewConnectionRemoval(…, end)`, which re-previews in Rust (39-42) with no write. A click does preview then `confirmRemoval`: two calls, not atomic (44-49) | Cancel or Esc | UndoToast (same as above) | yes / the bar | native button | as below | **Tabbing onto a Keep button changes the preview** (a side effect of focus) | n/a | `danger` (with `.chosen` outline): `Keep {name}` |
| Remove / "Only … taking no systems" (paste offer, 92-110) | Hover or focus calls `previewMissingRemoval(scope)`. A click does preview then confirm (56-67) | Cancel or Esc | UndoToast if it marked anything | yes / the bar | native button | as below | Same side effect on focus | n/a | `danger`: `Remove`, and `danger`: `Only ABC-123, taking no systems` / `Only the N taking no systems` (removal.ts:52-57) |
| Cancel | at once: `cancelRemoval` | n/a | n/a | no | native button | n/a | Unmounts, so focus is lost | n/a | no class: `Cancel <kbd>Esc</kbd>` |
| Esc key | at once: `cancelRemoval` | n/a | Re-open the preview from the panel | no | n/a | **`<svelte:window onkeydown>`** (70). No target filter, so it fires while a text field (including the SystemSearch fields and panel inputs) or a `<select>` has focus. No `preventDefault` or `stopPropagation`. It **also fires when a native modal `<dialog>` is open**: the dialog closes *and* the removal is cancelled. Any other component's Esc (a panel field's revert, a native search-field clear) runs at the same time | n/a | **Peer or topic update**: Rust re-computes the preview against each new state. If the connection is gone, the preview is dropped silently and the bar vanishes (shell/mod.rs:701-708). Otherwise the bar's numbers change under the user. A new preview from any panel replaces the old one (`set_pending`, removal.rs:287-298) | n/a |

### 6. SignaturePrompts (SignaturePrompts.svelte, prompts.ts)

Non-blocking cards in the bottom-right corner, `role="status"`, one per connection end with no sig claimed. They are local to this installation (shell/prompts.rs:1-4).

| Control | Commit | Cancel | Undo | Destr./Confirm | Enter | Esc | Focus | Unsaved edit | Buttons |
|---|---|---|---|---|---|---|---|---|---|
| Candidate sig button | at once: `claimSignature(map, conn, system, sigId)` (22-28) | none | No UndoToast. Another path: `claim_signature` with a blank sig un-claims (shell/edits.rs:196-217), which ConnectionPanel.svelte:92 exposes | no (it carries over what was seen; refused on a sig another connection claims) / no confirm | native button | none | No focus on open (a live region). After a claim Rust drops the prompt, so the focused button unmounts | Candidates are re-computed on every push (`prompts::current`, shell/mod.rs:709), so a button can vanish or change under the pointer | no class (`.sig`, monospace): the sig id, e.g. `ABC-123` |
| × (Dismiss) | at once: `dismissSignaturePrompt`, held in the Rust model only (shell/prompts.rs:26-44) | none | **none**: a dismissed prompt doesn't come back (unsure whether a later jump or paste re-asks) | no / no | native button | none (no Esc) | Unmounts, so focus is lost | n/a | `.close`: `×`, aria-label "Dismiss" |

### 7. Components that hold no edit controls

- **SystemNode.svelte, UnknownCard.svelte, GroupCard.svelte** are display only. Their click and keyboard behaviour comes from Svelte Flow and MapView (section 1).
- **ConnectionPath.svelte**: the label click opens the panel (section 1); hover only lights the line.
- **UnknownPath.svelte, GroupPath.svelte**: not clickable.
- **CentreButton.svelte**: view only.

---

### Surfaces that mix commit models

1. **RemovalBar** mixes three models (RemovalBar.svelte:39-49, 56-67, 85-86, 96-97, 105-106).
   - Hovering or focusing a Keep or paste-scope button commits a new *preview* to Rust at once (`previewConnectionRemoval` / `previewMissingRemoval`).
   - The bar as a whole waits for a click, like Save.
   - Esc commits a cancel at once from anywhere in the window (70).
   - The plain Remove button, by contrast, has no hover preview (112).
2. **SystemSearch**: typing only searches (26-31), but **Enter commits the first hit at once** (39-42). A row click also commits at once. Nothing lets you look before you commit except reading the list.
3. **MapView canvas**: a click on a system card commits a Rust selection (268-277). Clicks on a connection, an unknown card or a group card are local-only view state (101-104, 167-170, 384-386). Each of these clicks can also silently discard another surface's draft by unmounting its panel.
4. **Panel resize handle**: a drag saves only on release (250-254), but arrow keys and double-click save at once (261, 424).

### Global and canvas key handlers

| Handler | Where | Keys | Targets ignored |
|---|---|---|---|
| RemovalBar Esc | `<svelte:window onkeydown>` RemovalBar.svelte:70 | Escape | **none**: not input, textarea, select, contenteditable or `.nokey`, and not inside an open `<dialog>`. No `preventDefault` |
| Scan paste | `<svelte:window onpaste>` MapView.svelte:309, filtered by paste.ts:65-74 | the paste event (Ctrl/Cmd+V) | `INPUT` (any type), `TEXTAREA`, contenteditable. **Not** `SELECT`, `.nokey` or an open `<dialog>` |
| Panel resize | element `onkeydown` MapView.svelte:423 | ArrowLeft / ArrowRight | n/a (focused element only) |
| Svelte Flow KeyHandler | window `shortcut`s (node_modules/@xyflow/svelte/src/lib/components/KeyHandler/KeyHandler.svelte:78-129) | delete, selection and multi-select are all `null`. Still active: pan activation (Space, the default) and zoom activation (Meta/Ctrl, the default) | `isInputDOMNode` (system/src/utils/dom.ts:39-48) skips `INPUT`, `SELECT`, `TEXTAREA`, `[contenteditable]` and `.closest('.nokey')`, but only for the delete key. The pan and zoom activation keys aren't filtered here (unsure whether the pane checks again) |
| Svelte Flow node keydown | NodeWrapper.svelte:178-184 | Enter, Space, Escape (`elementSelectionKeys`): internal select/unselect only; arrows move nothing (not draggable) | `isInputDOMNode`, which includes `.nokey` |
| Svelte Flow edge keydown | EdgeWrapper.svelte:93 | none in effect (every edge is `focusable:false`) | — |
| Native `<dialog>` Esc | MapNameDialog, JoinDialog, CreateMapDialog, LeaveDialog (`showModal`) | Escape closes them | Conflicts with the RemovalBar Esc, which fires as well |

No other `keydown` or `Escape` handler exists in `ui/src` (searched all `.svelte` and `.ts`). PolicyPicker.svelte:100 is an element-level Enter.

**Conflicts**
- (a) With a removal shown, Esc pressed for anything else also cancels the removal: a native dialog, a search-field clear, or a panel field.
- (b) Ctrl+V with a `<select>` or button focused, including inside a modal dialog, pastes a scan into the selected system.
- (c) Svelte Flow's Enter or Space on a focused card disagrees with a mouse click: it selects visually inside Svelte Flow only. MapView rewrites `nodes` from `selected` on the next push, so the highlight then snaps back.

### Brief oddities

- `.nokey` is never used in the app. Svelte Flow honours it, and the app's own handlers don't check for it.
- Keyboard users can't select a system in Rust, open a connection or unknown panel, or unfold a group from the canvas (`onnodeclick` doesn't fire on keys; edges aren't focusable).
- RemovalBar is `role="alertdialog"` but gets no focus on open, and focus doesn't return to the opener after Remove or Cancel.
- The RemovalBar's button reads "Remove" for repoint or reset-to-unknown corrections.
- Keep and paste-scope clicks are preview-then-confirm in two IPC calls. A peer edit in between would confirm a re-computed preview (unsure whether `pending.confirm` re-checks the state).
- An Undo of a removal can reopen a ConnectionPanel nobody asked for, because `openConnection` is never cleared.
- A pane click is an easy way to lose a panel draft: it closes every panel with no prompt.
- SystemSearch hits don't close on blur. Enter can commit a stale hit from the previous query.
- A signature prompt's × can't be undone.

## C. Side panels

Paths are relative to `crates/app/ui/src/lib/` unless noted. Rust paths are relative to `crates/app/src/`.

### Facts that hold for every panel (read once, not repeated per row)

- **Mounting / keying.** One panel at a time, in `MapView.svelte:426-466`. Each panel is wrapped in `{#key}`: ConnectionPanel by `connectionLine.id` (:427), UnknownPanel by `openUnknown` (:440), SystemPanel by `selectedCard.id` (:453). A different selection remounts the panel and **silently discards every local draft**. Drafts are seeded from props once (`// svelte-ignore state_referenced_locally`, e.g. `SystemPanel.svelte:21-25`, `ConnectionPanel.svelte:55-60`, `UnknownPanel.svelte:50-52`) and are **never resynced** from a later push for the same item.
- **Selection changes the panel doesn't control.** The selected system lives in Rust and follows your character's jumps (`MapView.svelte:141-147`), so a jump swaps SystemPanel and drops its drafts, even if you never clicked anything. Clicking an edge or unknown card swaps panels too (`:167-170`, `:389-394`). An UnknownPanel closes itself when its signature is claimed, removed or expires (`:121-139`). A ConnectionPanel closes when the connection leaves the view.
- **Errors.** Every write goes through the panel's local `run()` (`SystemPanel.svelte:30-36`, `ConnectionPanel.svelte:67-73`, `UnknownPanel.svelte:58-64`), which catches the error and calls `onError` (a notice). Nothing is rolled back in the UI.
- **Writes and pushes.** There is no optimistic state. The field shows whatever the next topic push carries. Selects are bound one-way (`value={...}` plus `onchange`).
- **Esc.** No panel or panel component has a key handler. The only Esc listener in the UI is `RemovalBar.svelte:70`, `<svelte:window onkeydown>`, which calls `cancelRemoval` whenever a removal preview is showing, wherever focus is (including inside a panel field). Esc never closes a panel. Native WebKit behaviour on `type="search"` (clearing the box) applies to SystemSearch (unsure whether the hit list then refreshes; see SystemSearch).
- **Focus.** Nothing in scope calls `.focus()`, uses `autofocus` or restores focus. On open, focus stays where it was (usually the canvas). After a commit, focus stays on the control, or is lost when the control unmounts (for example Save in a signature row, or a pick in a search). On close, focus is not returned to the opener: the panel unmounts and focus falls to `body`.
- **Conflict flagging.** `conflict.ts` is only about a **map conflict** (one signature claimed by two connections, spec #100 §9), not edit collisions. FieldWarning shows Rust-computed contradictions (#261: no hole type fits, a hand-set value overridden). **No surface detects or flags a concurrent edit to a draft.** A peer's change to the same field is never shown over a draft, and Save writes the stale draft over it.
- **Undo infrastructure.** UndoToast (`UndoToast.svelte`, App-level) appears only after `confirmRemoval`, which is a cascade removal confirmed in RemovalBar (`shell/removal.rs:229-258`, `shell/undo.rs`). It shows for 15 s and holds only the most recent removal. Rust offers no other undo command (bindings list: `undoRemoval` and `forgetUndo` only). Removals that skip the preview ("not claimed → delete at once", `shell/removal.rs:286-297`) produce **no** toast.
- **Button classes.** Panels use `primary` (SignaturePanel only) and a panel-local `.danger` (ConnectionPanel `:428`, colour only). Every other button has no class or a cosmetic one (`close`, `link`, `chip`, `more`, `leads-to-toggle`, `unknown`, `cancel`).

---

### SystemPanel (`SystemPanel.svelte`)

| Surface / control | Commit model / trigger | Cancel before apply | Undo after | Destructive? Confirm? | Enter | Esc | Focus | Unsaved draft (close / selection change / Rust push) | Button class + label |
|---|---|---|---|---|---|---|---|---|---|
| × close (:47) | at once: `select(null)` → `commands.selectSystem(null)` (Rust selection = paste target, `MapView.svelte:270-277`) | n/a | reselect the system | no | native button | none | panel unmounts; focus to body | **Label/Notes and the signature form draft are discarded silently** | `close`, "×" (aria "Close") |
| Make home / Remove home (:61-69) | at once, click → `addHome` / `removeHome` | none | toggle back (same button) | Remove home: mild; Rust refuses the last home (`shell/edits.rs:32-46`). No confirm | native button | none | stays on the button (it re-renders with the other label; unsure whether focus survives the `{#if}` swap, probably lost) | n/a | none, "Make home" / "Remove home" |
| Pin / Unpin (:70-78) | at once, click → `pinSystem` / `unpinSystem` | none | re-pin (Pin button, or toolbar "Pin a system" if the system left the view) | Unpin: **yes in effect**, since the system leaves the view unless it is a home or connected (`shell/edits.rs:56`). The panel then vanishes with its drafts. No confirm | native | none | as above; if the system leaves, panel unmounts | drafts lost if the panel unmounts | none, "Pin" / "Unpin" |
| Label input (:84-87) | **Save**: written only by form submit (`save`, :38-41) | none (no Cancel or revert; edit by hand) | none (retype) | no | **submits the form** (implicit submission) → saves Label **and** Notes | none | no autofocus | close: lost. Selection change / jump: lost. Push: draft kept, not refreshed; Save then overwrites a peer's newer value for **both** fields | n/a |
| Notes textarea (:88-91) | **Save**, as Label | none | none | no | newline | none | — | as Label | n/a |
| Save (:92) | submit → `setLabelAndNotes(label, notes)`; disabled unless `edited` (:26-28) | — | none | no | — | — | stays on the button; becomes disabled once the push matches | after Save the draft stays as typed. Rust trims (`shell/edits.rs:64`), so typed leading or trailing spaces leave `edited` true and Save enabled | none, "Save" |
| Connect to (SystemSearch, :95-101) | at once: pick a hit (click) or Enter (picks `hits[0]`, `SystemSearch.svelte:39-42`) → `connect` | clear the box / don't pick (no Esc handler; the hit list never closes on blur) | none directly; panel "Remove" on the new connection → preview → UndoToast | no | picks the first hit | native search-field clear only (unsure) | after a pick the query clears and the list unmounts; focus lost if a hit button was clicked, stays in the input if Enter was used | query text is local: lost on remount, untouched by pushes | hit rows: none, `"<class> <name> <region> Connect"` |
| *(Signatures section: see SignaturePanel)* | | | | | | | | | |

### SignaturePanel (`SignaturePanel.svelte`, inside SystemPanel)

| Surface / control | Commit model / trigger | Cancel before apply | Undo after | Destructive? Confirm? | Enter | Esc | Focus | Unsaved draft | Button class + label |
|---|---|---|---|---|---|---|---|---|---|
| Add (:114) | opens the add form (`editing="new"`, resets the draft, :59-65). No write | — | — | no | — | — | **no focus moves into the form** | **replaces any open row-edit draft silently** (single `editing` slot, :53) | none, "Add" (disabled while the add form is open) |
| Offer: Remove (:117-124) | at once on click → `removeSignatures(offered_for_removal)`. Rust: if any is claimed → **preview + RemovalBar**, otherwise **deleted at once** (`shell/removal.rs:136-157`) | unclaimed: none. Claimed: RemovalBar Cancel / Esc | unclaimed: **none**. Claimed: UndoToast after the bar confirms | **yes**; confirm only when something is claimed | native | none here (RemovalBar Esc while its preview shows) | panel stays; the offer unmounts after the push | n/a | **`primary`** (a destructive action styled primary), "Remove" |
| Add/Edit form: Sig ID input (:130-136, add only) | **Save** (form submit) | Cancel button | none | no, **but** adding an ID the system already has silently **overwrites** that signature's scan group, group and name (`shell/edits.rs:92-93` "or sets ... of the one it has") | submits the form | none | — | close / selection change: lost. Push: kept. Clicking ✎ on any row or Add again: **replaced without warning** | n/a |
| Add/Edit form: Scan group select (:138-141) | Save | Cancel | none | no | unsure (native select) | none | — | as above. For edit, seeded from the row once (:67-73); a peer's change while editing is not shown | n/a |
| Add/Edit form: Group select (:142-144) | Save | Cancel | none | no | unsure | none | — | as above | n/a |
| Add/Edit form: Name input (:145) | Save (blank clears) | Cancel | none | no | submits | none | — | as above | n/a |
| Add/Edit form: Save (:147) | submit → `setSignature(...)`, then `editing=null` **even if the write failed** (:75-81; `run` swallows the error), so **a failed Save loses the draft** | — | none | no | — | — | form unmounts, focus lost to body | — | **`primary`**, "Save" |
| Add/Edit form: Cancel (:148) | discards the draft (`editing=null`) | — | — | — | — | — | focus lost to body | — | none, "Cancel" |
| Row ✎ (:200-202) | opens the inline edit form for that row; no write | — | — | no | — | — | no focus into the form | **replaces the add draft or another row's draft silently** | none (`.row button` reset), "✎" (aria "Edit <id>") |
| Row × (:203-206) | at once → `removeSignature`. Rust: claimed → **preview + RemovalBar**; unclaimed → **deleted at once** (`shell/removal.rs:113-134`) | unclaimed: none. Claimed: RemovalBar Cancel / Esc | unclaimed: **none**. Claimed: UndoToast after confirm | **yes**; unclaimed sigs are deleted with **no confirm and no undo** | native | none | row unmounts; focus lost | if that row was being edited, the edit form unmounts with it (`editing` keeps the stale ID) | none, "×" (aria "Remove <id>") |
| Row "Leads to" toggle (:191-199) | toggles the LeadsToSearch for that row (`naming`); no write | toggle again | — | no | — | — | no focus into the search | `naming` is one slot: opening another row closes the first | `leads-to-toggle`, "Leads to" |
| Row EOL "Undo" (:212-222) | at once → `clearSignatureEol` | none | re-report EOL from UnknownPanel (only while the ghost shows) | mild (removes a report). No confirm | native | none | unmounts; focus lost | n/a | none, "Undo" (aria "Undo EOL on <id>"). **A one-way clear named "Undo"** |
| Conflict fix: "Which hole" select (:227-237) | **Save-like**: local draft in `keeping[sig_id]`; nothing written until Keep | change the select back; no Cancel | — | — | unsure (native select; the form has a submit button) | none | — | `keeping` persists across pushes and is never cleared. If the claimant list changes, the draft may name a connection that no longer claims the sig, and Rust refuses (`shell/removal.rs:200-207`). Unsure how the select renders a stale value | n/a |
| Conflict fix: Keep (:238) | submit → `resolveConflict(keep)`. If a **founding** claim loses → **preview + RemovalBar**; otherwise the losers are un-claimed **at once** (`shell/removal.rs:181-218`) | non-founding: none. Founding: RemovalBar Cancel / Esc | non-founding: **none** (no toast). Founding: UndoToast | **yes** (un-claims, may cascade). Confirm only on the founding path | submits | none | form unmounts once resolved | — | **`primary`**, "Keep" |
| Row hover (:166-167) | view-only outline; excluded | | | | | | | | |
| LeadsToSearch (:247-256) | see LeadsToSearch | | | | | | | `onDone` closes it (`naming=null`) | |

### LeadsToSearch (`LeadsToSearch.svelte`, used by SignaturePanel and UnknownPanel)

| Surface / control | Commit model / trigger | Cancel before apply | Undo after | Destructive? Confirm? | Enter | Esc | Focus | Unsaved draft | Button class + label |
|---|---|---|---|---|---|---|---|---|---|
| Search box (SystemSearch with `quickPicks`, :77-83) | at once: a pick (click or Enter on `hits[0]`) → `leadTo(target, Decide)`. Outcomes (`shell/edits.rs:319-385`): **Done**, claimed or new hole written at once; **Choose**, several open ends, switches to the chooser and writes nothing; **Previewing**, a founding sig re-pointed elsewhere previews a cascade in RemovalBar | don't pick; the hit list stays open (quick picks reappear on focus; no close-on-blur or Esc) | non-founding: none (re-point with Leads to again, or "Unknown" in some cases). Founding: UndoToast after confirm | non-founding claim: no. Founding re-point: **yes**, confirmed in RemovalBar | picks the first hit (possibly stale hits, since the search is async, `SystemSearch.svelte:26-31`) | native search clear only | after a pick the box clears; focus lost if a hit was clicked | query lost on remount | hit rows: none, `"... Leads here"` |
| Chooser: one button per open hole (:91-98) | at once → `leadTo(target, Existing id)` | chooser Cancel | as above | as above | native | none | chooser unmounts; focus lost | `choosing` is local, lost on remount | none, `openConnectionText` ("N062 · far side XYZ-987 · first seen 3 h ago") |
| Chooser: A new hole (:99) | at once → `leadTo(target, New)` | Cancel | as above | as above | native | none | as above | — | none, "A new hole" |
| Chooser: Cancel (:100) | returns to the search; no write | — | — | — | — | **Esc does not cancel the chooser** | focus lost (button unmounts) | — | `cancel` (muted), "Cancel" |
| Unknown (:84-86; founding sigs only, so only from SignaturePanel) | at once → `leadToUnknown`. A founding sig → **preview + RemovalBar** (`shell/edits.rs:387-416`) | RemovalBar Cancel / Esc | UndoToast after confirm | **yes** (cascade). Confirmed | native | none | `onDone` closes the search; focus lost | — | `unknown`, "Unknown" |

### ConnectionPanel (`ConnectionPanel.svelte`)

| Surface / control | Commit model / trigger | Cancel before apply | Undo after | Destructive? Confirm? | Enter | Esc | Focus | Unsaved draft | Button class + label |
|---|---|---|---|---|---|---|---|---|---|
| × close (:119) | local close (`openConnection=null`); no Rust write | — | — | — | — | none | focus to body | **hole-type drafts and the First seen draft are discarded silently** | `close`, "×" |
| End form, Sig select (:142-153; non-founding ends only) | **at once on change** → `claimSignature(sig or null)`; "none" un-claims (:89-93) | none | pick the old sig again (if still claimable) | un-claim: mild; no confirm | unsure | none | stays | no draft, one-way bound. On a refused write the select may keep showing the rejected pick until a push changes `w.sig_id` (unsure) | n/a (options "none", sig IDs) |
| End form, Sig output (:134-140; founding ends) | read-only; edit via "Leads to" on the row; excluded | | | | | | | | |
| End form, Type input (:155-164) | **Save** (form submit, `saveEnd`, :82-87); blank clears (`shell/edits.rs:152-155`) | none (retype); no revert | none | no | submits **this end's** form | none | — | `ends[i]` seeded once (:56-58). Close / selection: lost. Push (peer or own pick on the other end): **not refreshed**, so a later Save writes the stale draft back. A failed Save keeps the typed text | n/a |
| End form, Save (:165) | submit → `setHoleType(w.system, ends[i].hole_type)`; always enabled, even when unchanged | — | none | no | — | — | stays | — | none, "Save" |
| End form, Possible-type chips (PossibleTypes, :167-171) | **at once on click** → sets the draft and calls `setHoleType` (:77-80) | none | pick or type another type | no | native | none | chip may unmount after the push (the list changes); focus lost | overwrites the draft for that end | `chip` (static types: `chip static`), label `"★N062"` / `"N062"`. "+N more" is view-only |
| End form, FieldWarning "Clear <class>" (:176-183) | at once → `setSignatureClass(..., null)` | none | none (re-set the class from UnknownPanel, but this sig is claimed so it has no ghost; unsure there is any path) | mild; no confirm | native | none | warning unmounts; focus lost | — | `link`, "Clear <value>" |
| End form, conflict "Fix it on its row in X" (:187-194) | selection only: `onSelectSystem` → `selectSystem` (navigation, but a Rust state write) | — | — | — | — | none | panel swaps to SystemPanel; focus lost | **connection drafts discarded** | `link`, "Fix it on its row in <system>" |
| Size (ValueSelect, :206-219; hidden when collapsed) | **at once on change** → `setConnectionSize(v or null)`; disabled when `given` | none | choose the old value | no | unsure | none | stays | no draft | n/a |
| FieldWarning "Clear <size>" (:220-226) | at once → `setConnectionSize(null)` | none | re-pick the size | mild | native | none | unmounts | — | `link`, "Clear <value>" |
| EVE-Scout link (:233) | opens an external site; not an edit; excluded | | | | | | | | |
| First seen datetime-local (:241-245) | **Save** (submit with "Set") | none | none (no clear; you can only set another time) | no | submits (unsure for WebKit's datetime-local) | none | — | seeded once (:60). Push: not refreshed, so "Set" can write back a stale value. Close / selection: lost | n/a |
| Set (:246-248) | submit → `setFirstSeen`; disabled when the input doesn't parse | — | none | no | — | — | stays | — | none, "Set" |
| Seen in game: EOL 4h / EOL 1h (:255-256) | at once → `reportEol(stage)` | none | "Undo EOL" (clearEol) | no | native | none | stays | — | none, "EOL 4h" / "EOL 1h" |
| Undo EOL (:257-261) | at once → `clearEol` | none | re-report EOL (the original time is lost) | mild | native | none | button unmounts; focus lost | — | none, "Undo EOL" |
| Mass reduced / Mass critical (:262-263) | at once → `reportMass` | none | **none: no clear-mass command exists** (bindings) | mild, irreversible. No confirm | native | none | stays | — | none, "Mass reduced" / "Mass critical" |
| Collapsed (:264-269) | at once → `markCollapsed` | none | **none: no un-collapse command** (bindings, `shell/edits.rs:467-478`). The only way out is Remove | **yes** (irreversible; hides Size and Seen in game, :206, :251). **No confirm** | native | none | the whole "Seen in game" section unmounts; focus lost | — | **`danger`**, "Collapsed" |
| Remove (:289-298) | **preview**: `previewConnectionRemoval(null)` → RemovalBar → Remove / Keep ‹A› / Keep ‹B› confirms | RemovalBar Cancel or Esc (window-wide) | **UndoToast** (15 s, latest removal only) | **yes**. Confirmed in the bar | native | none in the panel; Esc anywhere cancels the preview | panel stays during preview; after confirm the connection leaves the view and the panel unmounts; focus lost | drafts lost when the panel unmounts | **`danger`**, "Remove" |

### UnknownPanel (`UnknownPanel.svelte`)

| Surface / control | Commit model / trigger | Cancel before apply | Undo after | Destructive? Confirm? | Enter | Esc | Focus | Unsaved draft | Button class + label |
|---|---|---|---|---|---|---|---|---|---|
| × close (:108) | local close (`openUnknown=null`) | — | — | — | — | none | focus to body | hole-type draft discarded | `close`, "×" |
| System name link (:110-113) | selection: `select(unknown.system)` → `selectSystem` | — | — | — | — | none | panel swaps to SystemPanel | draft discarded | `link`, "<system name>" |
| Hole type input (:119-129) | **Save** (submit, :66-71); blank clears | none | none | no | submits | none | — | seeded once (:52). Push: not refreshed (stale overwrite possible). Close / expire / claim: lost | n/a |
| Save (:130) | submit → `setSignatureHole`; always enabled | — | none | no | — | — | stays | — | none, "Save" |
| Possible-type chips (:133-137) | **at once on click** → sets the draft and `setSignatureHole` (:74-79) | none | pick or type another | no | native | none | chip may unmount | overwrites the draft | `chip`, "★N062" / "N062" |
| Class (ValueSelect, :147-154) | **at once on change** → `setSignatureClass`; disabled when given | none | re-pick | no | unsure | none | stays | no draft | n/a |
| Size (ValueSelect, :155-162) | **at once on change** → `setSignatureSize` | none | re-pick | no | unsure | none | stays | no draft | n/a |
| FieldWarning "Clear <class>" (:164-170) | at once → `setSignatureClass(null)` | none | re-pick the class | mild | native | none | unmounts | — | `link`, "Clear <value>" |
| FieldWarning "Clear <size>" (:171-177) | at once → `setSignatureSize(null)` | none | re-pick | mild | native | none | unmounts | — | `link`, "Clear <value>" |
| Leads to (LeadsToSearch, :196-199) | see LeadsToSearch. Here `founding` is false, so there is no Unknown button and no `onDone`. After a Done outcome the sig is claimed and **the panel closes itself** | — | none (a claim is a plain edit; to back it out, use row "Leads to" → ... on the SystemPanel; unsure there is a direct un-claim except the ConnectionPanel Sig select "none") | no | picks the first hit | native search clear only | panel unmounts; focus lost | — | hit rows: "... Leads here" |
| EOL 4h / EOL 1h (:204-205) | at once → `reportSignatureEol` | none | Undo EOL | no | native | none | stays | — | none, "EOL 4h" / "EOL 1h" |
| Undo EOL (:206-215) | at once → `clearSignatureEol` | none | re-report | mild | native | none | unmounts | — | none, "Undo EOL" |
| Mass reduced / Mass critical (:216-217) | at once → `reportSignatureMass` | none | **none** (no clear command) | mild, irreversible | native | none | stays | — | none, "Mass reduced" / "Mass critical" |

### Panel resize handle (`MapView.svelte:407-424`, `panelWidth.ts`) — a persisted setting

| Surface / control | Commit model / trigger | Cancel | Undo | Destructive? | Enter | Esc | Focus | Draft | Button |
|---|---|---|---|---|---|---|---|---|---|
| Drag the left edge | live while dragging; **saved to localStorage on pointerup / pointercancel** (`MapView.svelte:247-254`, `panelWidth.ts:45-50`) | **none: Esc does not abort a drag** | drag back, or double-click to reset | no | — | none (Esc only cancels a RemovalBar preview if one shows) | — | — | separator, aria "Resize panel" |
| ArrowLeft / ArrowRight on the focused edge | at once, ±16 px per key, saved on every key (:256-262) | — | press the other arrow | no | none | none | keeps focus | — | — |
| Double-click the edge | at once: reset to 330 px, saved (:424) | — | — | no | — | — | — | — | — |

---

### Surfaces that mix commit models

1. **SystemPanel**: Label/Notes wait for **Save** (`SystemPanel.svelte:83-93`), while Make home / Pin (`:60-79`) and Connect to (`:95-101`) apply **at once**, and the embedded SignaturePanel has its own Save/Cancel form (`SignaturePanel.svelte:127-151`), a draft-and-Keep form (`:225-239`), and at-once × / Remove / Undo buttons (`:121`, `:203`, `:216`). Three commit models in one scrolling panel, and two separate "Save" buttons with different styling (plain at `SystemPanel.svelte:92`, `primary` at `SignaturePanel.svelte:147`).
2. **ConnectionPanel, per-end form** (`ConnectionPanel.svelte:131-203`): inside one `<form>` with a Save button, the **Sig select commits at once on change** (`:144`), the **Type input waits for Save** (`:158`, `:165`), and the **possible-type chips commit at once** (`:167-171`) while also overwriting the Type draft.
3. **ConnectionPanel overall**: Size applies at once on change (`:211-218`), First seen waits for "Set" (`:241-249`), Seen in game buttons apply at once (`:254-270`), and Remove goes through a preview-then-confirm bar (`:289-298`).
4. **UnknownPanel**: Hole type waits for Save (`UnknownPanel.svelte:119-131`), while the chips (`:133-137`) and the Class/Size selects (`:147-162`) commit at once. It sits right next to them, so a picked chip silently replaces a typed-but-unsaved type.
5. **SignaturePanel removal**: the same × (`:203`) or Remove (`:121`) is either **delete at once, no undo** (unclaimed) or **preview → confirm → UndoToast** (claimed). Rust decides, and nothing in the UI says which will happen. The same holds for Keep (`:238`): un-claim at once, or preview if a founding claim loses.
6. **LeadsToSearch**: one pick either writes at once, opens a second-step chooser, or opens a RemovalBar preview, depending on Rust (`LeadsToSearch.svelte:45-64`).

### Oddities and risks

- **Failed signature Save drops the draft**: `editing = null` runs after `run()` regardless of the outcome (`SignaturePanel.svelte:75-81`).
- **Add with an existing Sig ID silently overwrites** that signature (Rust `set_signature` adds or updates, `shell/edits.rs:92-93`).
- **One edit slot for signatures**: Add or ✎ on another row discards the open draft without a word (`SignaturePanel.svelte:53-73`).
- **Stale drafts overwrite peers**: every text draft (Label/Notes, hole types, First seen) is seeded once and never refreshed from pushes. Save then writes it back, and Label+Notes are always written together, so editing one clobbers a peer's change to the other. Nothing flags it.
- **Label/Notes Save stays enabled after saving padded text**, because Rust trims and `edited` compares raw text (`SystemPanel.svelte:26-28`, `shell/edits.rs:64`).
- **Character jumps change the selection** and so remount SystemPanel, silently losing a draft mid-typing (`MapView.svelte:141-147`).
- **RemovalBar's Esc is global**: pressing Esc in any panel field while a preview shows cancels the preview (`RemovalBar.svelte:70`). Esc does nothing else anywhere in the panels: it closes no panel and reverts no field.
- **Irreversible with no confirm**: "Collapsed" (`danger`, no un-collapse command), Mass reduced / critical (no clear), the × on an unclaimed signature and the offer's Remove when none is claimed (deleted, no toast), and Keep on a non-founding conflict (un-claims, no toast).
- **Class mismatch**: the offer's destructive "Remove" is `primary` (`SignaturePanel.svelte:121`), while ConnectionPanel's Remove is `danger`. ConnectionPanel defines `.danger` locally (`:428`). Whether a global `.danger` exists elsewhere is unsure.
- **"Undo" naming**: the signature row's "Undo" (`SignaturePanel.svelte:220`) and "Undo EOL" (`ConnectionPanel.svelte:259`, `UnknownPanel.svelte:213`) are one-way clears of a report, not undo of the last action. The original report time is lost.
- **SystemSearch hit list never dismisses** on blur or Esc. With `quickPicks` it reopens on every focus. Enter picks `hits[0]`, which may be the previous query's results while a newer search is in flight (`SystemSearch.svelte:26-42`).
- **Selects with a rejected write** (ConnectionPanel Sig select, ValueSelects) may keep showing the rejected choice, since nothing resets the DOM value when the prop doesn't change (unsure; not verified at runtime).
- **No focus management anywhere** in scope: opening a form (Add, ✎, Leads to, the chooser) doesn't focus its first field, and closing anything leaves focus on `body`.
- **Possible conflict-fix staleness**: `keeping` (`SignaturePanel.svelte:92`) is never pruned, so a stale connection ID can be sent and Rust refuses it.
- `verdict.ts`, `farEnd.ts`, `openConnection.ts`, `unknown.ts` and `wormhole.ts` are wording or display helpers with no edit surfaces of their own. (`verdict.ts` isn't imported by any panel; it serves the Characters and Peers menus.)
