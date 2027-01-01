# The UI edits in place, undoes rather than asks, and handles Esc one layer at a time

The [inventory of edit surfaces](https://github.com/arrglarks/polarized/issues/276) found 15 surfaces that each commit in their own way. Panels held drafts behind Save buttons, so Save overwrote a peer's newer edit, and a draft was dropped without a word when the selection changed. The only undo was the one after removing a connection, while some actions that can't be undone ran without asking. One window-wide Esc handler served the whole UI, and nothing outside the dialogs managed focus. This ADR sets one set of rules for every edit surface. They follow the desktop and accessibility conventions in [Research: desktop and accessibility conventions for committing and cancelling edits](https://github.com/arrglarks/polarized/issues/277): a modeless surface applies a change at once, a frequent action that can be undone gets undo and no confirmation, and Esc closes and gives focus back to whatever opened it. The decisions are [when an edit applies](https://github.com/arrglarks/polarized/issues/278), [undo or confirm](https://github.com/arrglarks/polarized/issues/279), [Enter, Esc and focus](https://github.com/arrglarks/polarized/issues/280), [button roles, styles and labels](https://github.com/arrglarks/polarized/issues/281), [the exceptions](https://github.com/arrglarks/polarized/issues/300) and [reaching a connection by keyboard](https://github.com/arrglarks/polarized/issues/301), which [#360](https://github.com/arrglarks/polarized/issues/360) and [#585](https://github.com/arrglarks/polarized/issues/585) changed since (rule 33). [#731](https://github.com/arrglarks/polarized/issues/731) added how an unknown system is reached (rule 35), and [#766](https://github.com/arrglarks/polarized/issues/766) put Settings in groups, with selects (rules 17 and 31). A surface follows these rules unless it is listed under **Exceptions**. [Spec: consistent editing interactions](https://github.com/arrglarks/polarized/issues/316) lists what changes on each surface and what each shared component does.

## Terms

These are interaction terms, not domain words, so they are defined here and not in `GLOSSARY.md`.

- **Edit surface:** anything that changes the map, a setting or the app's state when you act on it: panels, dialogs, menus, searches that commit a choice, signature prompts and confirmations. Things that only show information, and controls that only move the view (unfolding a group, Fold), are not edit surfaces.
- **Edit in place:** a control on a modeless surface (a panel or menu) that applies its change by itself, with no Save.
- **Staged form:** a boxed set of fields on a modeless surface that applies nothing until its verb button is pressed.
- **Action argument:** a control that only picks what an action button acts on. It belongs to that action and is never written on its own.
- **Layer:** one level that Esc can handle. From the inside out: a field; a staged form or follow-up question; an opened row; a menu, panel or dialog.
- **Opened row:** a wormhole's row in the System panel with its fields showing under it. A press on the row, which is a button, opens and closes it, and one is open at a time. A click on an unknown system opens its signature's row (rule 35). ([Spec: edit every wormhole property from the System panel](https://github.com/arrglarks/polarized/issues/585))
- **Follow-up question:** a question attached to the control that started an action, asked before the action goes ahead. An **inline confirmation** is one kind of follow-up question: it asks whether to go ahead with a destructive action.
- **Undo toast:** the toast that offers to undo your latest undoable action. *Undo* means only this.
- **Focus fallback:** where focus goes when the focused element disappears (rule 21).
- **Primary, plain, danger, link:** the four button styles (rule 24). **Chip**, **list option** and **toggles:** the three styles for a choice (rule 31).

## Rules

### When an edit applies

1. **Edit in place is the default.** On a panel or menu, selects, chips and buttons apply when you use them. A single-line field commits when you press Enter or leave it, and Esc puts the old value back. Each commit writes only its own field. Panels and menus have no Save or Set buttons.
2. **A modal dialog is only for an action that needs several inputs before anything can be written and isn't about the selected item.** Join and Create are dialogs. Rename is a field. This rule covers edit surfaces only: a dialog that only shows information, such as About, may be modal. ([License Polarized under MIT, and add an About dialog with the version and notices](https://github.com/arrglarks/polarized/issues/367))
3. **A staged form is the only allowed mix** of a commit button and edit in place on one surface. It is used only to create something whose fields must be set together (Add signature). It sits in a box, applies nothing until its verb is pressed, has a Cancel, and refuses an ID the system already has. Once the item exists, its fields are edited in place.
4. **An action argument doesn't count as mixing.** It is drawn as one unit with its button and is cleared when its options change.
5. **Leaving a field commits it**, however it is left: Tab, a click elsewhere, closing the panel or menu, closing its opened row, its row being removed, or another form opening. A failed commit leaves the field open with what you typed and the error. A draft is never dropped, except when you lose the right to make the edit while typing it: the map's name, once you are no longer a manager ([ADR 0018](0018-gated-maps-admit-characters-through-an-acl-signed-by-the-owner-and-managers.md)).
6. **A selection change you didn't make** (your character jumping) moves the Rust selection at once, so pastes go to the system you're in. The panel waits to swap until the field being edited commits or is cancelled.
7. **A peer's change to a value you're editing** shows as a note on the field, with a way to take their value. Your text stays. If you commit, your value wins. A field you aren't editing always shows the latest pushed value, so nothing holds a copy taken when the panel opened.
8. **A chip clicked over typed text** replaces the text and commits once with the chip's value.
9. **A refused at-once change** puts the control back to the last pushed value and shows the error in a notice.

### Undo afterwards or ask first

10. **A destructive action gets undo afterwards, and no confirmation.** It asks first only when at least one of these holds:
    - (a) the app can't undo it, and redoing it costs effort outside the map: a new invite, an SSO login, a gate check;
    - (c) it changes every member's map at once and isn't a routine map edit: switching off the EVE-Scout import;
    - (d) it reveals something to peers that can't be taken back: letting two maps link your characters.

    There was a reason (b), for a removal that took more than you could see until it ran. A removal now takes only the connection, so it doesn't ask either. What lies beyond may be hidden, and the undo toast says how many systems were ([#754](https://github.com/arrglarks/polarized/issues/754)).
11. **Not destructive, so neither undo nor a confirmation:** toggles and clears you can redo in the same place, overwrites from a paste (newer scan data is meant to win), and dismissals.

    **Unpin and Remove home are the exception** ([#755](https://github.com/arrglarks/polarized/issues/755)): they get undo when they take the chain's last home or pin. That can hide a whole chain, for everyone, and the button to redo it goes with it. The toast says how many systems are now hidden, or hide once you close the panel, since an open panel keeps its chain, or that the chain now shows only while a character is online in it. A chain that still has a home or a pin stays as it was, so then nothing is said. Undoing Remove home adds the home to the end of the list as it is by then, and so needs the right to edit homes.
12. **One undo slot.** Rust holds one undo, for your latest undoable action. A newer undoable action replaces it, and its toast replaces the old toast. An ordinary edit doesn't end it. Switching map ends it.
13. **An undo puts back only what the action wrote and is still as the action left it.** Anything written since, by you or a peer, stays. One action is one undo, however much it wrote. Only the member who acted can undo, on that installation, and peers see no toast. This is the rule of ADR 0011, extended to every undoable action.
14. **The undo toast** lasts 15 s and pauses while the pointer is over it or focus is inside it. It is announced through a live region and never takes focus when it appears. When it closes, the undo record is dropped. A paste's offer to remove the signatures it didn't contain is a popup that follows the same rules, and Esc inside it dismisses it. Its countdown also stops while Polarized's window is out of focus, because scans are picked up from the clipboard while you are in EVE. Running out and dismissing both withdraw the offer and change nothing on the map. ([Offer to remove missing signatures in a popup instead of the side panel](https://github.com/arrglarks/polarized/issues/576))
15. **A follow-up question is inline, never modal.** It is attached to the control that started it, doesn't block the rest of the app, and waits for an answer. Leaving it by Tab or click neither confirms nor cancels it. It closes when you answer it, when its control disappears, or when another follow-up question opens (both count as Cancel). Only one is open at a time.

### Esc, Enter and focus

16. **Esc handles the innermost layer, one per press.** A layer handles Esc only while focus is inside it, and then marks the key as handled. In a field you've changed, Esc puts the old value back and keeps focus there. In a field you haven't changed, Esc passes up. In an opened row, a search that "Change" put in a value's place is a layer of its own: Esc puts the value back. No Esc handler listens on the whole window.
17. **Esc closes a panel or menu**, like its ×. In an opened row it closes the row, with focus on the row's button, and the next Esc closes the panel. Closing a System panel deselects. Closing a Connection panel brings back its system's panel and keeps the selection. Settings shows one of its groups at a time, and picking a group is not a layer: Esc closes the whole panel. ([Make the Settings menu organized and less overwhelming](https://github.com/arrglarks/polarized/issues/766))
18. **Menus are disclosures.** They open on click, keep focus on the toggle, and don't trap focus. Esc or a click outside closes them. Opening one menu closes the others.
19. **Enter or Space on a focused card does what a click does.** After Enter commits a single-line field, focus stays in it. In a dialog, Enter in a single-line field submits. In a staged form, Enter presses its verb, and its fields never commit one at a time. A follow-up question opens with focus on Cancel and has no default button.
20. **A running command can't be cancelled from its dialog.** Its Cancel is disabled and Esc is ignored until the command succeeds or fails.
21. **Focus never falls to `body`.** When the focused element disappears or a surface closes, focus goes, in order of preference:
    1. for an item removed from a list, to the next item, the previous one, or the list's container or heading;
    2. for a closed surface, to the control that opened it;
    3. if that control is gone, to its nearest surviving container: a menu's toggle, or for a panel its card or else the canvas.

    Our code restores focus explicitly and doesn't rely on `<dialog>` doing it, because WebKitGTK and WKWebView aren't known to.
22. **One filter guards every window-wide shortcut.** A window shortcut is ignored when its target is a field (`input`, `textarea`, `select` or contenteditable), sits inside `.nokey`, or a modal dialog is open, or an earlier handler has marked the key as handled. `.nokey` is the one marker, the class Svelte Flow already respects.
23. **Cmd+Z (macOS) or Ctrl+Z presses the undo toast's Undo** while the toast shows, through that filter. In a text field it stays the field's own undo. There is no redo.

### Buttons and labels

24. **Four button styles, all defined in `app.css`.** **Primary** completes the surface's task. **Plain** is the default. **Danger** starts an action that removes something from the map or ends your membership. **Link** is text only, for going somewhere or a small fix inside a sentence.
25. **At most one primary per surface**, and only where something is committed: a dialog's or staged form's verb, or an empty screen's main action. Panels and menus have none. A destructive button is never primary.
26. **Danger marks the button that starts a destructive action.** It is never a status report, a reversible toggle or the safe choice in a follow-up question. Focus never starts on a danger button.
27. **A label is a verb that names the result**, in sentence case. OK, Yes, No and Save aren't used. Each action has one wording everywhere. An icon button has an `aria-label` made of a verb and an object.
28. **Cancel means abandoning without applying anything.** It appears only in dialogs, staged forms, follow-up questions and the login wait. Modeless surfaces close with ×, labelled "Close".
29. **"…" means the button asks for more before anything happens**: it opens a dialog or a follow-up question. The only other use is a busy label ("Joining…"), shown only for commands that go over the network or wait on a person. A local map edit only disables its button until the change lands.
30. **Buttons run safe-first**: Cancel or the safe choice first, the verb last on the trailing side, on every OS.
31. **A choice isn't an action button.** Options are labelled with their own name and no verb, as a **chip**, a **list option** or **toggles**, or in a native `<select>`. The verb goes in the heading or question around them. Toggles are a strip of small buttons for a value that may be unset, at most one of them on: pressing one sets it, and pressing the one that is on clears it. A label too short to say what it sets, such as "4h", has its full name, "EOL 4h", for assistive technology and as its tooltip. ([Spec: edit every wormhole property from the System panel](https://github.com/arrglarks/polarized/issues/585)) In Settings a choice of a few named options is a select beside its label, never chips, so that a group of settings stays short. A label there may lean on its group's name, as "Smallest hole" does under Routes, but its accessible name makes sense on its own: "Smallest hole for routes". ([#766](https://github.com/arrglarks/polarized/issues/766))
32. **Unavailable actions:** hide an action that doesn't apply in the current state. Disable one that applies but is blocked for now, and give the reason in text tied to it, not just a `title`.

### Reaching a connection or an unknown system

33. **Connection lines stay out of Tab order and open their panel with the mouse only**, by clicking the line or its label on the map. Everything in that panel can be reached by keyboard from the System panel of a system at either end: the connection has a row under Wormholes there, with or without a signature, and the opened row edits all that its panel does. ([Sort the System panel's signatures into sections and remove the Connections section](https://github.com/arrglarks/polarized/issues/360), [Spec: edit every wormhole property from the System panel](https://github.com/arrglarks/polarized/issues/585))
34. **Opening a Connection panel doesn't move focus.** Closing it, or following "In X" in it, moves focus to the heading of the System panel that takes its place, or to the canvas when there is none.
35. **An unknown system has no panel of its own.** Its wormhole is edited in one place: its signature's row in the System panel of the system it leads out of. A click on the unknown system's card, its line or the line's label selects that system, so pastes go there too, opens the row and brings it into view. A click never closes the row. The unknown system's card is highlighted while its row is open, however it was opened, but it never takes focus and isn't in Tab order: the click puts focus on the card of the system it leads out of, and by keyboard the row is reached from there, as a connection's is. ([Clicking an unknown system opens its signature's row in the known system's panel](https://github.com/arrglarks/polarized/issues/731))

## Exceptions

Each is a surface that departs from a rule above, with its reason.

- **An open native popup handles its own keys** (rules 16 and 19). While a native `<select>` dropdown or the date-and-time picker is open, Enter and Esc belong to it. First seen commits when you leave the whole field, not when you move between its parts. ([#300](https://github.com/arrglarks/polarized/issues/300))
- **The signature kind picker takes focus when it opens** (rule 18). It is a menu of ten choices: focus goes to the current kind, the arrow keys move between kinds without picking, and Enter or a click picks and closes it. Reaching the tenth kind by Tab would take ten presses, and the native `<select>` it replaces had arrow keys. Focus goes back to its toggle, the kind icon and sig ID, when it closes; otherwise it behaves as any menu. ([Show a signature's kind as an icon before its line, with a named icon picker](https://github.com/arrglarks/polarized/issues/350), [Open a signature's kind picker from its sig ID too, not just the icon](https://github.com/arrglarks/polarized/issues/364))
- **Notes commits when you leave it and on Cmd/Ctrl+Enter, not on Enter** (rules 1 and 19), because Enter adds a line. ([Decide: what Enter, Esc and focus do during an edit](https://github.com/arrglarks/polarized/issues/280))
- **Enter in Join's invite box adds a line, and Cmd/Ctrl+Enter submits** (rule 19), because the box takes several lines, as Notes does. ([#280](https://github.com/arrglarks/polarized/issues/280))
- **Enter in PolicyPicker's name box presses its Add, not the dialog's Create** (rule 19), because the box is an action argument with its own button. ([#280](https://github.com/arrglarks/polarized/issues/280))
- **A refused change to EVE's logs shows its error in Settings, below the setting, not in a notice** (rule 9). The panel can cover the notices. A refusal is an ordinary answer here, as when the picked folder has no chat logs, and says which folder to pick instead, so it has to be readable beside the button that asks again. The notice about the logs has a button for the same, with the panel closed: a refusal of that is a notice. ([#554](https://github.com/arrglarks/polarized/issues/554))
- **The link in the Destinations box's heading takes the next of shorter, safer and less secure routes with each press** (rules 24 and 31). Three options wouldn't fit the heading, and Settings has them in a select. ([Spec: list destinations and show the route to each over gates and wormholes](https://github.com/arrglarks/polarized/issues/614))
- **The System panel says "Make destination" and "Remove destination", without "private"** (rule 27), where the icons in the Destinations box say "Make X a private destination". The panel is of one system and offers only this kind, while in the box the map-wide icon is beside the private one. ([#614](https://github.com/arrglarks/polarized/issues/614))
- **Undoing a tidy up of the web brings back the whole old picture** (rule 13), also where cards have moved since. Putting back only what the tidy up moved would mix places from two pictures, so cards could overlap and lines cross. What has changed on the map since stays, and is worked into the old picture as one ordinary update. Rust's one undo slot (rule 12) only notes that there was a tidy up; the UI keeps the old picture until the toast closes. Switching to the tree ends this offer too, but not the offer to undo another action. ([Spec: the web](https://github.com/arrglarks/polarized/issues/688))
- **Login's Cancel works while its command runs** (rule 20), because `cancel_login` really stops the login. ([#280](https://github.com/arrglarks/polarized/issues/280))

## Considered options

- **Keep drafts behind Save on panels** (as before): a draft is a copy taken when the panel opened, so Save overwrites a peer's newer edit, and a draft has to be either kept across selection changes or dropped. Committing each field on its own, with a peer note while you edit, removes both.
- **Confirm every destructive action first:** people learn to answer a frequent question without thinking, so it doesn't catch the mistake it is there for. Undo does, so asking is kept for the three reasons in rule 10.
- **Modal confirmations** (as Leave was): a modal blocks the whole app and takes you out of context for a question about one control. An inline question keeps the context in view and follows the same focus rules as every other surface.
- **One window-wide Esc** (as RemovalBar had): it fired while a field had focus and couldn't tell which layer the user meant. Per-layer handlers only act where focus is.
- **Focusable connection lines:** Svelte Flow renders every line before every card, so every line on the map would come in Tab order ahead of the first card.

## Consequences

- **Rust gains undo** for deleting an unclaimed signature, Collapsed, Mass reduced and Mass critical, Keep on a conflict that isn't founding, and Unpin and Remove home when they take the chain's last home or pin (rule 11). Each keeps an in-memory record like a removal's (ADR 0011). ADR 0011's record was dropped by a newer removal; it is now dropped by any newer undoable action.
- Label and Notes are no longer saved together, and Leave stops being a dialog.
- "Undo EOL" is renamed "Clear EOL", so *undo* only means the undo toast. `GLOSSARY.md`'s **EOL report** says the same.
- The shared components (editable field, staged form box, action with its argument, follow-up question, undo toast, dialog shell, disclosure menu, notice, button styles, choice styles and focus ring) take their look from variant B of [Prototype: the shared edit components](https://github.com/arrglarks/polarized/issues/299). The spec says what each one does.
- What gets written to the map document doesn't change. Staging several edits into one Automerge change was ruled out of scope.
