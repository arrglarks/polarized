# Research: desktop and accessibility conventions for committing and cancelling edits

Ticket: #277 (child of #263). Gathered 2026-12-16. This note reports what the
sources say and what each one recommends. It does not decide anything for the
project; the decision tickets under #263 do that.

Sources, by kind:

- **Apple Human Interface Guidelines (HIG)**: current pages on developer.apple.com.
- **Windows, current (WinUI / Fluent)**: Windows app design pages on learn.microsoft.com.
- **Windows, legacy (Win32 UX guide)**: Microsoft marks these pages "created for
  Windows 7 and has not been updated for newer versions of Windows. Much of the
  guidance still applies in principle". They are cited where the current pages
  are silent.
- **WAI-ARIA Authoring Practices Guide (APG)** at w3.org, and the WHATWG HTML standard.
- **Svelte Flow**: the installed source (`@xyflow/svelte` 2.0.3,
  `@xyflow/system`) and svelteflow.dev. Also our own code.

## 1. Apply at once, or apply with a button

### Windows (current)

- App settings: "When a user changes a setting, the app should immediately
  reflect the change." And: "When a user changes a setting, the app should
  immediately reflect the change — don't require a confirmation button."
  Settings pages hold infrequently changed options. Commands from the normal
  workflow "shouldn't be in a settings page".
  <https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings>
- Flyouts suit "Collecting additional information needed before an action can
  be completed". A flyout light-dismisses: a click outside, Esc or Back closes
  it.
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/>

### Windows (legacy Win32 guide): the commit model follows the window type

- Modal dialog boxes: "Use for critical or infrequent, one-off tasks that
  require completion before continuing." "Use a delayed commit model so that
  changes don't take effect until explicitly committed."
- Modeless dialog boxes: "Use for frequent, repetitive, on-going tasks." "Use an
  immediate commit model so that changes take effect immediately." Use an
  explicit **Close** button, never Cancel ("Don't use Cancel buttons in modeless
  dialog boxes. Rather, use Close instead.") and never OK ("Don't use OK buttons
  in modeless dialog boxes").
- Cancel "means abandon all changes, cancel the task, close the window, and
  return the environment to its previous state, leaving no side effect." OK "in
  modal dialogs ... means apply the values, perform the task, and close the
  window."
- Apply: "Don't use Apply buttons in dialog boxes that aren't property sheets or
  control panels."
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/win-dialog-box>

### Apple HIG

None of the current HIG pages says outright "apply settings at once". What
they do say:

- Settings: put only "general, infrequently changed settings" in the settings
  window. "When possible, prefer letting people modify task-specific options
  without going to your settings area ... make these options available in the
  screens they affect". The macOS settings window is made of panes and has no
  commit buttons in its description.
  <https://developer.apple.com/design/human-interface-guidelines/settings>
- Panels and inspectors: "An inspector displays the details of the currently
  selected item, automatically updating its contents when the item changes or
  when people select a new item." "Prefer simple adjustment controls in a
  panel. As much as possible, avoid including controls that require typing text
  ... consider using controls like sliders and steppers because these components
  can give people more direct control."
  <https://developer.apple.com/design/human-interface-guidelines/panels>
- Sheets (a modal, task-scoped view): "The Cancel (or Close) button dismisses a
  sheet without saving any changes." "If you provide a Done button, always pair
  it with a Cancel button". "Use a panel instead of a sheet if people need to
  repeatedly provide input and observe results."
  <https://developer.apple.com/design/human-interface-guidelines/sheets>
- Saving work: "Help people be confident that their work is always preserved
  unless they cancel or delete it. In general, avoid making people take an
  explicit action to save their work. Instead, automatically perform periodic
  saves". A dot on the close button marks unsaved changes only when autosave is
  off. With autosave on, the dot "is confusing, because it implies that people
  need to take action".
  <https://developer.apple.com/design/human-interface-guidelines/file-management>
- Entering data: "Dynamically validate field values ... verify values as soon as
  people enter them". When to validate depends on the field. An email is best
  checked when people move to another field, while a user name or password must
  pass before they leave the field.
  <https://developer.apple.com/design/human-interface-guidelines/entering-data>,
  <https://developer.apple.com/design/human-interface-guidelines/text-fields>

### Unsaved edits when a modal view closes

- Apple: "When necessary, help people avoid data loss by getting confirmation
  before closing a modal view ... if closing the view could result in the loss
  of user-generated content, be sure to explain the situation and give people
  ways to resolve it."
  <https://developer.apple.com/design/human-interface-guidelines/modality>
- Win32: "Is the user about to abandon a task? If so, don't confirm. Assume
  users understand the consequences of not completing a task." And: "Use 'Save
  changes' confirmations only when there are significant changes."
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm>
- Windows (current) lists "Not saving a file before closing" as an action that
  warrants a confirmation dialog.
  <https://learn.microsoft.com/en-us/windows/apps/design/basics/commanding-basics>

## 2. Destructive actions: confirm first, or undo afterwards

Both platforms favour undo for frequent, reversible actions. They keep
confirmation for rare actions that can't be undone.

- Apple, alerts: "Avoid displaying alerts for common, undoable actions, even
  when they're destructive. ... In comparison, when people take an uncommon
  destructive action that they can't undo, it's important to display an alert
  in case they initiated the action accidentally."
  <https://developer.apple.com/design/human-interface-guidelines/alerts>
- Apple, undo: "Show the results of an undo or redo", and scroll to it if it's
  offscreen. "Let people undo multiple times." Label the menu items with the
  action ("Undo Typing"). On macOS, put undo in the Edit menu with Command-Z and
  Shift-Command-Z.
  <https://developer.apple.com/design/human-interface-guidelines/undo-and-redo>
- Windows (current), "When to confirm or undo actions": "For actions that can't
  be undone and have major consequences, we recommend using a confirmation
  dialog" (examples: overwriting a file, permanent deletion, purchase). "For
  actions that can be undone, offering a simple undo command is usually enough"
  (examples: deleting a file, deleting an email, editing text, renaming).
  Confirmation dialogs "are a hindrance whenever the user is trying to perform
  an action intentionally."
  <https://learn.microsoft.com/en-us/windows/apps/design/basics/commanding-basics>
- Windows (current), dialogs and flyouts: "If you expect the user to perform a
  particular action frequently, consider providing a way for the user to undo
  the action if it was a mistake, rather than forcing users to confirm the
  action every time." Dialogs are for when "the user is about to permanently
  alter a valuable asset" or "delete a valuable asset".
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/>
- Win32, confirmations: "Frequent confirmations are annoying and have little
  value because users learn to respond without thinking." Alternatives: prevent
  errors, provide undo, provide feedback ("Providing undo alone isn't sufficient
  if users don't realize when they make a mistake"), or assume the likely outcome
  and make it easy to change. A confirmation is warranted "if the action has
  significant consequences or cannot be easily undone". The default button for a
  risky-action confirmation is "Don't proceed (or the safe choice)".
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm>
- Windows flyouts: light dismiss must never trigger a destructive action.
  "Close, Delete, or similarly destructive buttons should not activate on light
  dismiss".
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/flyouts>
- APG dialog: put initial focus "on the least destructive action, especially if
  undoing the action is difficult or impossible".
  <https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/>

### Button roles and labels

- Apple: titles are verbs that describe the result ("Erase", "Delete"). "Avoid
  using OK as the default button title unless the alert is purely
  informational." "Always use 'Cancel' to title a button that cancels the
  alert's action." Don't make Cancel the default button. "Don't assign the
  primary role to a button that performs a destructive action, even if that
  action is the most likely choice." Use the destructive (red) style only for a
  destructive action "people didn't deliberately choose". When the user
  deliberately chose the action (Empty Trash), the confirm button stays
  unstyled so Return confirms it. Placement: default button on the trailing
  side, Cancel on the leading side.
  <https://developer.apple.com/design/human-interface-guidelines/alerts>,
  <https://developer.apple.com/design/human-interface-guidelines/buttons>
- Windows (current) ContentDialog: there are three roles. **CloseButton** is
  required: "the safe, nondestructive action", the rightmost button, and it is
  what Esc triggers. **PrimaryButton** and **SecondaryButton** are the optional
  "do it" actions, leftmost. Use "specific responses to the main instruction ...
  as button text" (e.g. "Allow" / "Block"). There is no default button unless
  you set `DefaultButton`.
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/dialogs>
- Win32: "Never use OK and Cancel for confirmations." Use specific verbs, or
  Yes/No when the reason needs thought. Add "anyway" ("Uninstall anyway") so a
  hasty user notices there is a reason to stop. Label a stop button **Cancel**
  only if it leaves no side effect, otherwise **Stop**.
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm>,
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/win-dialog-box>
- The platforms order buttons in opposite directions. Apple puts the default
  button on the trailing (right) side; Windows ContentDialog puts the "do it"
  buttons on the left and Close on the right.

## 3. A dialog, or editing in place

- Apple: "Present content modally only when there's a clear benefit. A modal
  experience takes people out of their current context". "Aim to keep modal
  tasks simple, short, and streamlined." Task-specific options belong "in the
  screens they affect".
  <https://developer.apple.com/design/human-interface-guidelines/modality>,
  <https://developer.apple.com/design/human-interface-guidelines/settings>
- Windows (current): reserve dialogs "for situations where you want the user to
  drop everything". "Use a flyout for ... Collecting additional information
  needed before an action can be completed." "Don't use dialogs for errors that
  are contextual to a specific place on the page ... use the app's canvas itself
  to show inline errors."
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/>,
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/dialogs>
- Windows commanding: "Always try to let users manipulate content directly
  rather than through commands that act on the content". Commands that are
  "constantly needed" go on the canvas, near the objects they affect.
  <https://learn.microsoft.com/en-us/windows/apps/design/basics/commanding-basics>

## 4. Keyboard and focus (WAI-ARIA APG, HTML)

### Modal dialog

- When it opens, "focus moves to an element inside the dialog", generally the
  first focusable one. For destructive or irreversible actions, focus the least
  destructive action. Tab and Shift+Tab wrap inside the dialog. "Escape: Closes
  the dialog."
- When it closes, "focus returns to the element that invoked the dialog unless"
  one of these holds: the invoker "no longer exists" (then focus "another
  element that provides logical work flow"), re-invoking is very unlikely, or
  the task leads straight into a next step.
- `alertdialog` is "a special-case dialog role designed specifically for dialogs
  that divert users' attention to a brief, important message."
  <https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/>
- HTML `<dialog>` opened with `showModal()`: a close request (Esc) fires a
  cancelable `cancel` event and then closes the dialog. The element saves the
  previously focused element on open and focuses it again on close.
  <https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element>
- Windows agrees on Esc. ContentDialog's CloseButton fires on Esc. Win32:
  "Pressing the Esc key always closes an active dialog box." A default button
  answers Enter "unless" focus is on "a control that handles ENTER".
  <https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/dialogs>,
  <https://learn.microsoft.com/en-us/windows/win32/uxguide/win-dialog-box>
- Apple: Esc or Command-Period cancels an alert on macOS. A primary-role button
  answers Return, and in a sheet or alert "the view can automatically close when
  people press Return."
  <https://developer.apple.com/design/human-interface-guidelines/alerts>,
  <https://developer.apple.com/design/human-interface-guidelines/buttons>
- HTML forms: pressing Enter in a text field "implicitly submits the form" by
  clicking its first submit button. With no submit button, Enter submits only if
  the form has a single text-like field.
  <https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission>

### Combobox

- DOM focus stays on the input. Options are tracked with
  `aria-activedescendant`.
- In the popup, Enter "Accepts the focused option ... by closing the popup,
  placing the accepted value in the combobox". Escape "Closes the popup and
  returns focus to the combobox", and may optionally clear an editable
  combobox. On the combobox itself, Escape "Dismisses the popup if it is
  visible", or may optionally clear the field if the popup is already hidden.
  Alt+Up closes the popup.
  <https://www.w3.org/WAI/ARIA/apg/patterns/combobox/>

### Listbox

- Arrows move focus. Home and End are recommended when there are more than five
  options, and type-ahead when there are more than seven. Space toggles
  selection, with optional Shift and Ctrl ranges and Ctrl+A. The pattern doesn't
  define Enter or Delete. Its rearrangeable example adds, moves and removes
  options with separate buttons.
  <https://www.w3.org/WAI/ARIA/apg/patterns/listbox/>

### Editable cells (grid pattern: edit mode inside a navigable widget)

- Enter or F2 "Disables grid navigation" and puts focus in the cell's input.
  Typing a character also starts editing. Pressing F2 again restores navigation.
  Escape "restores grid navigation. If content was being edited, it may also
  undo edits." While editing, the arrow keys go to the focused input, not to grid
  navigation.
  <https://www.w3.org/WAI/ARIA/apg/patterns/grid/>

### Focus after deletion, and shortcut keys

- If the focused element is removed and nothing manages focus, "browsers move
  focus to the body element". The APG's examples are the button that opened the
  dialog, or "the list item following the deleted item".
- Shortcuts: "Do not use keyboard shortcuts as a substitute for access via
  navigation." Avoid OS-level combinations, for example "Any modifier keys + any
  of Tab, Enter, Space, or Escape", and assistive-technology keys such as
  Control+Option on macOS. Follow the conventions of the platform.
  <https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/>

## 5. Editing next to the canvas

### What Svelte Flow does by default (installed `@xyflow/svelte` 2.0.3)

The key handler is `components/KeyHandler/KeyHandler.svelte`. It listens on
`window` for keydown and keyup through `@svelte-put/shortcut`, so it hears keys
wherever focus is. The defaults:

| Prop | Default | Effect |
| --- | --- | --- |
| `deleteKey` | `'Backspace'` | Deletes every selected node and edge |
| `selectionKey` | `'Shift'` | Hold to drag a selection box |
| `multiSelectionKey` | `'Meta'` (macOS) / `'Control'` | Hold to click-select several |
| `panActivationKey` | `' '` (Space) | Hold to pan |
| `zoomActivationKey` | `'Meta'` / `'Control'` | Hold to zoom with the wheel |

How it keeps out of text fields:

- The delete handler runs only if no Ctrl, Meta or Shift is held **and**
  `!isInputDOMNode(event)`. In `@xyflow/system`, `isInputDOMNode` is true when
  the event target is an `INPUT`, `SELECT` or `TEXTAREA`, has a
  `contenteditable` attribute, or sits inside an element with the class
  `nokey`. So Backspace in a text field is safe by default.
- The other window-level handlers only set "pressed" flags in the store and
  call no `preventDefault` (`@svelte-put/shortcut` defaults
  `preventDefault: false`). Holding Space in a text field still sets
  `panActivationKeyPressed`, though the source shows no text-input side effect.
- Focused nodes and edges (`nodesFocusable` and `edgesFocusable` default to
  `true`) handle Enter, Space and Escape (`elementSelectionKeys`). Escape
  deselects. Arrow keys move a selected, draggable node. These handlers also
  return early when `isInputDOMNode(event)` is true or `disableKeyboardA11y` is
  set. The default node ARIA description reads: "Press enter or space to select
  a node. Press delete to remove it and escape to cancel."
- Docs: <https://svelteflow.dev/api-reference/svelte-flow> (prop defaults).
  The `nokey` behaviour appears only in the source, not in that page.

### What our app sets (`crates/app/ui/src/lib/MapView.svelte`)

- `deleteKey={null}`, `selectionKey={null}`, `multiSelectionKey={null}`, and
  `nodesDraggable={false}`. So Svelte Flow's Backspace delete, Shift box-select
  and modifier multi-select are off. `panActivationKey` (Space) and
  `zoomActivationKey` (Meta or Ctrl) keep their defaults. The node and edge
  Enter, Space and Escape handlers stay on, because `disableKeyboardA11y` isn't
  set.
- Paste: `<svelte:window onpaste={paste} />` treats a paste as a probe scan for
  the selected system unless `isTextEntry(event.target)` is true
  (`src/lib/paste.ts`). That check covers `INPUT`, `TEXTAREA` and
  `isContentEditable`. It doesn't cover the `.nokey` class or `SELECT`. Being a
  `paste` event, not a Ctrl+V keydown, it works with either Ctrl+V or Cmd+V and
  with the Edit menu.
- `RemovalBar.svelte` closes on Escape through
  `<svelte:window onkeydown=...>`, whatever has focus, including a text field
  elsewhere on the page.

### What the sources imply for this coexistence (facts, not a decision)

- The grid pattern is the APG's model for "a navigable surface with its own keys
  that contains editable fields". Entering edit mode hands the keys to the field.
  Escape gives them back and may undo the edit.
- Svelte Flow's own way to keep out of an editor is to check the event target
  (form controls, contenteditable, `.nokey`). Our paste guard uses the same idea
  but checks a narrower set of targets.
- A window-level Escape handler (as in RemovalBar) and a field's own Escape
  (cancel the edit, close the combobox popup per APG) can both fire on one key
  press unless one of them stops propagation or checks the target.
- APG: avoid modifier+Tab/Enter/Space/Escape and Meta+key for custom shortcuts.
  Cmd/Ctrl+V and Cmd/Ctrl+Z are the platform's own Edit-menu commands (Apple
  undo-and-redo), so Cmd/Ctrl+Z inside a text field is expected to undo
  typing in that field.
