<script lang="ts">
  // The selected system's signatures in one table that the user sorts, with
  // the anomalies under it in another (#798), and adding, editing and removing
  // them by hand. A row edits in place (spec #316 §16.2): its kind, picked from
  // its icon and sig ID (#350, #364), applies at once and its name is an
  // editable field. A wormhole's row is one line that opens onto its fields
  // (spec #585).
  import {
    commands,
    type EveScoutState,
    type MapId,
    type MapView,
    type SystemCard,
  } from "./bindings";
  import { tick, untrack } from "svelte";
  import EditableField from "./EditableField.svelte";
  import { firstOf, focusIfLost, heldControl, type Focusable } from "./focusFallback";
  import type { Outline } from "./flow";
  import { closingSurface } from "./closingSurface";
  import { holdsDraft, keepDraft } from "./signatureSection";
  import KindPicker from "./KindPicker.svelte";
  import { OpenRow } from "./openRow.svelte";
  import { unknownKey } from "./picture";
  import StagedFormBox from "./StagedFormBox.svelte";
  import { sigIdInput } from "./sigIdInput";
  import { kindOf, UNKNOWN, type SignatureKind } from "./signatureKind";
  import { signatureTable, type TableRow } from "./signatureTable";
  import SortHeaders from "./SortHeaders.svelte";
  import { anomalyOrder, signatureOrder } from "./sortOrder.svelte";
  import { systemWormholes, type WormholesView } from "./systemWormholes";
  import WormholeRow from "./WormholeRow.svelte";

  let {
    mapId,
    card,
    view,
    eveScout,
    run,
    onError,
    onOutline,
    onOpenUnknown,
    onSelectSystem,
    commitPanel,
    editing = $bindable(false),
  }: {
    mapId: MapId;
    card: SystemCard;
    /** The map's view, for the system's wormholes and what can be set on
     * them by hand. */
    view: WormholesView & Pick<MapView, "classes" | "sizes">;
    /** How fresh EVE-Scout's feed is here, for an imported connection. */
    eveScout: EveScoutState;
    /** Runs an edit, reporting a refused one; says whether it worked. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
    /** Reports a refused at-once change in the notices. */
    onError: (e: unknown) => void;
    /** Outlines a wormhole's connection and far system on the map while its
     * row is hovered or holds focus; `null` clears it. */
    onOutline: (outline: Outline | null) => void;
    /** Says which unknown system's row is open, by `unknownKey`: the map
     * highlights its card. `null` for none, also once this section goes. */
    onOpenUnknown: (key: string | null) => void;
    /** Selects a system, showing its panel, once a field being edited has
     * committed: the fix for a far signature claimed twice is there. */
    onSelectSystem: (system: number) => void;
    /** Commits the panel's fields, this section's names too, as opening the Add
     * box does (spec #316 §16.1). */
    commitPanel: () => Promise<boolean>;
    /** Whether a row's name is being edited or the Add box holds a draft,
     * so the panel's swap waits (rule 6). */
    editing?: boolean;
  } = $props();

  /** The slot of the row hovered or holding focus, whichever came last. Its
   * wormhole is what the map outlines, also once another connection takes the
   * place of the row's (W12). */
  let pointedAt = $state<string | null>(null);

  /** The pointer left a row: the one holding focus is pointed at again. */
  function pointerOut() {
    pointedAt = listed.find((r) => rows[r.slot]?.contains(document.activeElement))?.slot ?? null;
  }

  /** Focus leaving a row clears its outline, unless it stays in the row. */
  function rowFocusOut(event: FocusEvent) {
    const row = event.currentTarget as HTMLElement;
    if (!row.contains(event.relatedTarget as Node | null)) pointedAt = null;
  }

  /** The Add box's fields, as it opens. */
  function blank(): { sigId: string; kind: SignatureKind; name: string } {
    return { sigId: "", kind: UNKNOWN, name: "" };
  }

  /** Whether the "Add signature" box is open (spec #316 §16.1). */
  let adding = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let added = $state(blank());
  /** Says a new row was added or how the rows are sorted now, without moving
   * focus. */
  let announced = $state("");

  async function startAdd() {
    if (adding) {
      // Already open: back to its first field.
      focusAdd();
      return;
    }
    // Opening the box commits a field being edited elsewhere in the panel
    // (rule 5). A failed one keeps its text and error, so nothing is lost.
    await commitPanel();
    added = blank();
    announced = "";
    adding = true;
  }

  function focusAdd() {
    document.getElementById(`${id}-add-id`)?.focus();
  }

  async function add() {
    const { sigId, kind, name } = added;
    await commands.addSignature(mapId, card.id, sigId, kind.scanGroup, kind.group, name);
    announced = `Added signature ${sigId.trim().toUpperCase()}`;
  }

  const id = $props.id();

  /** Whether a field in each row is being edited, by the row's slot. */
  let rowsEditing = $state<Record<string, boolean>>({});

  $effect(() => {
    editing = listed.some((r) => rowsEditing[r.slot]) || (adding && holdsDraft(added));
  });

  // Each row's name commits with the panel, as any field in it does. A
  // draft in the Add box isn't dropped: the box takes focus and the panel
  // stays, to add it or cancel it (rule 5).
  const surface = closingSurface();
  $effect(() => surface?.onClosing(keepDraft(() => adding && holdsDraft(added), focusAdd)));

  /** Writes a row's kind at once. The icon shows the pushed kind, so a
   * refused pick leaves it as it was (rule 9). */
  function setKind(sigId: string, { scanGroup, group }: SignatureKind) {
    commands.setSignatureKind(mapId, card.id, sigId, scanGroup, group).catch(onError);
  }

  const wormholes = $derived(systemWormholes(card, view));

  // Which wormhole's row is open, and how it follows its wormhole. The rules
  // for that are all in `OpenRow`.
  const opened = new OpenRow({
    rows: () => wormholes,
    commit: async (slot) => (await holes[slot]?.commit()) ?? true,
    focusRow: (slot) => void tick().then(() => focusIfLost(mainControl(rows[slot]))),
  });

  const table = $derived(
    signatureTable(card.signatures, opened.rows, {
      signatures: signatureOrder.current,
      anomalies: anomalyOrder.current,
    }),
  );
  const slotted = (of: TableRow[]) => of.map((row) => ({ ...row, slot: opened.slotOf(row.key) }));
  const signatures = $derived(slotted(table.signatures));
  const anomalies = $derived(slotted(table.anomalies));
  /** Every row in order, each by its slot. */
  const listed = $derived([...signatures, ...anomalies]);

  /** The rows, and the headers over each group that has some. One list, so a
   * row that changes place or group moves there with what is typed or open in
   * it, instead of being made anew: only becoming a wormhole, or no longer
   * being one, changes what the row is. */
  const items = $derived([
    ...(signatures.length > 0 ? [{ headers: "signatures", slot: "signatures" } as const] : []),
    ...signatures,
    ...(anomalies.length > 0 ? [{ headers: "anomalies", slot: "anomalies" } as const] : []),
    ...anomalies,
  ]);

  const outline = $derived(listed.find((r) => r.slot === pointedAt)?.wormhole?.outline ?? null);
  $effect(() => onOutline(outline));

  const openUnknown = $derived.by(() => {
    const onMap = listed.find((r) => r.slot === opened.slot)?.wormhole?.onMap;
    return onMap?.kind === "unknown" ? unknownKey(onMap.unknown) : null;
  });
  $effect(() => onOpenUnknown(openUnknown));
  $effect(() => () => onOpenUnknown(null));

  /** Opens the row of the wormhole with this signature, as a click on its
   * unknown system does, and brings it into view. A row already open stays. */
  export async function openRow(sigId: string): Promise<void> {
    const slot = opened.slotOf(sigId);
    if (!(await opened.open(slot))) return;
    await tick();
    rows[slot]?.scrollIntoView({ block: "nearest" });
    // Of one taller than the panel, that can leave out the line itself.
    mainControl(rows[slot])?.scrollIntoView({ block: "nearest" });
  }

  /** Each row's element, by its slot. */
  const rows: Record<string, HTMLElement> = $state({});
  /** The name of each row that isn't a wormhole, by its slot. */
  const names: Record<string, { commit: () => Promise<boolean> }> = $state({});
  /** Each wormhole's row, by its slot. */
  const holes: Record<string, WormholeRow> = $state({});

  /** A row's control that focus goes to when a row beside it goes: the
   * button a wormhole's row is, or another row's ×. */
  function mainControl(row: Element | null | undefined): HTMLElement | null {
    return row?.querySelector<HTMLElement>("button.line, button.remove") ?? null;
  }

  // Before the page is updated for changed rows. Apart from the effect below,
  // which reads what this one changes: that one has to run once, while focus
  // is still where it was.
  $effect.pre(() => {
    void card.signatures;
    void wormholes;
    untrack(() => {
      // The name being typed in a row goes with it when a scan or a peer
      // makes it a wormhole's: it commits first (rule 5).
      for (const { slot, wormhole } of listed) {
        if (wormhole && rowsEditing[slot]) void names[slot]?.commit();
      }
      opened.rowsChanged();
    });
  });

  // Focus stays in a row that moves, though the browser drops it: on the same
  // control, or on the row's button or kind if its new kind took that away. If
  // the row has gone, whoever took it, focus goes to one beside it (rule 21).
  let list: HTMLElement;
  let held: { control: HTMLElement; focused: boolean; row: Element; beside: Focusable } | null = null;
  $effect.pre(() => {
    void items;
    const control = list ? heldControl(list) : null;
    const row = control instanceof Element ? control.closest("li") : null;
    held =
      row && control instanceof HTMLElement
        ? { control, focused: control === document.activeElement, row, beside: beside(row) }
        : null;
  });
  $effect(() => {
    void items;
    if (held && !held.row.isConnected) {
      focusIfLost(held.beside, heading);
    } else if (held && !held.control.isConnected) {
      focusIfLost(held.row.querySelector<HTMLElement>(".line, .kind-toggle"));
    } else if (held?.focused) {
      focusIfLost(held.control);
    }
    held = null;
  });

  /** The Signatures heading: where focus goes once no row is left. */
  let heading = $state<HTMLElement>();

  /** The main control of the nearest row after `row`, or else before it, that
   * is still on the page when this is used. */
  function beside(row: Element): Focusable {
    const all = [...list.children];
    const at = all.indexOf(row);
    const nearest = [...all.slice(at + 1), ...all.slice(0, at).reverse()];
    return firstOf(...nearest.map((el) => () => (el.isConnected ? mainControl(el) : null)));
  }

  const sorted = (what: string) => (how: string) => (announced = `${what} sorted ${how}`);
</script>

<section aria-label="Signatures">
  <header>
    <h3 tabindex="-1" bind:this={heading}>Signatures ({card.signatures.length - anomalies.length})</h3>
    <button bind:this={addButton} onclick={startAdd} aria-expanded={adding}>Add</button>
  </header>
  <p class="visually-hidden" role="status">{announced}</p>

  {#if adding}
    <StagedFormBox
      title="Add signature"
      verb="Add"
      opener={addButton}
      onApply={add}
      onClose={() => (adding = false)}
      errorField="id"
    >
      <label>
        ID
        <input
          id="{id}-add-id"
          name="id"
          bind:value={added.sigId}
          {@attach sigIdInput}
          placeholder="ABC-123"
          maxlength="7"
          autocomplete="off"
        />
      </label>
      <!-- Not a label: it would pass a click in the open menu to the button. -->
      <div class="field">
        <span aria-hidden="true">Kind</span>
        <KindPicker label="Kind" kind={added.kind} named onPick={(kind) => (added.kind = kind)} />
      </div>
      <label>
        Name
        <input name="name" bind:value={added.name} placeholder="optional" autocomplete="off" />
      </label>
    </StagedFormBox>
  {/if}

  {#if card.signatures.length === 0 && !adding}
    <p class="hint">Copy the probe scanner's results and press Ctrl+V.</p>
  {/if}

  <ul bind:this={list}>
    {#each items as item (item.slot)}
      {#if "headers" in item}
        <li class={["headers", item.headers]}>
          {#if item.headers === "signatures"}
            <SortHeaders order={signatureOrder} name="Leads to / name" onSorted={sorted("Signatures")} />
          {:else}
            <h4>Anomalies ({anomalies.length})</h4>
            <SortHeaders order={anomalyOrder} name="Name" onSorted={sorted("Anomalies")} />
          {/if}
        </li>
      {:else}
        {@const { slot, wormhole, sig } = item}
        {@const sigId = (wormhole ? wormhole.sigId : sig?.sig_id) ?? ""}
        {@const offered = card.offered_for_removal?.sig_ids.includes(sigId) ?? false}
        <li
          bind:this={rows[slot]}
          class:missing={offered}
          class:open={wormhole && opened.slot === slot}
          onmouseenter={() => (pointedAt = slot)}
          onmouseleave={pointerOut}
          onfocusin={() => (pointedAt = slot)}
          onfocusout={rowFocusOut}
        >
          {#if wormhole}
            <WormholeRow
              {mapId}
              system={card.id}
              row={wormhole}
              classes={view.classes}
              sizes={view.sizes}
              {eveScout}
              open={opened.slot === slot}
              {offered}
              {run}
              onPress={() => opened.press(slot)}
              onEsc={() => opened.close()}
              onKind={(kind) => setKind(sigId, kind)}
              onClaim={(claim) => opened.claim(claim)}
              {onSelectSystem}
              onLeadsTo={() => opened.followSignature()}
              {onError}
              bind:editing={() => rowsEditing[slot] ?? false, (v) => (rowsEditing[slot] = v)}
              bind:this={holes[slot]}
            />
          {:else if sig}
            <div class="row">
              <KindPicker
                label="Kind of {sig.sig_id}"
                kind={kindOf(sig.scan_group, sig.group)}
                onPick={(kind) => setKind(sig.sig_id, kind)}
              >
                <strong>{sig.sig_id}</strong>
              </KindPicker>
              <EditableField
                label="Name of {sig.sig_id}"
                labelHidden
                placeholder="Name"
                value={sig.name}
                onCommit={(v) => commands.setSignatureName(mapId, card.id, sig.sig_id, v)}
                bind:editing={() => rowsEditing[slot] ?? false, (v) => (rowsEditing[slot] = v)}
                bind:this={names[slot]}
              />
              <button
                class="icon danger remove"
                onclick={() => run(() => commands.removeSignature(mapId, card.id, sig.sig_id))}
                aria-label="Remove {sig.sig_id}">×</button
              >
            </div>
          {/if}
        </li>
      {/if}
    {/each}
  </ul>
</section>

<style>
  section {
    /* The first columns, as wide on every row as their headers. Any wider, and
       a wormhole's row that says everything wouldn't fit on one line. */
    --kind-width: 2rem;
    --sig-id-width: 3.75rem;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.4rem;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
  }

  h3 {
    margin: 0;
    font-size: 0.9rem;
  }

  ul {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: 0.1rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }

  /* A wormhole's open row is ruled off from the rows around it, across the
     panel and its padding (MapView). Its columns stay in line with theirs. */
  li.open {
    margin-inline: calc(-1 * var(--panel-padding));
    padding-inline: var(--panel-padding);
    border-block: 2px solid var(--muted);
  }

  li.headers {
    padding: 0;
    border: none;
  }

  li.anomalies {
    padding-top: 0.9rem;
  }

  h4 {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  /* Offered for removal (`RemovalOffers`). A wormhole's row does its own. */
  li.missing strong {
    text-decoration: line-through;
    color: var(--muted);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.25rem;
    font-size: 0.85rem;
  }

  strong {
    width: var(--sig-id-width);
    font-family: ui-monospace, monospace;
    text-align: left;
    white-space: nowrap;
  }

  /* The name lays itself out in the row: its input takes the line's free
     space, and gives way first. Its messages go under the line at full
     width, and stay next to the input in Tab order. */
  .row > :global(.field) {
    display: contents;
  }

  .row > :global(.field > .anchor) {
    flex: 1 1 1.5rem;
    min-width: 0;
    /* Its text starts where the column does, not its border. */
    margin-left: -0.25rem;
  }

  .row > :global(.field > .anchor input) {
    padding-inline: 0.25rem;
    text-overflow: ellipsis;
  }

  .row > :global(.field > p) {
    order: 1;
    flex-basis: 100%;
  }

  .field {
    display: grid;
    gap: 0.15rem;
    font-size: 0.85rem;
  }

  /* The kind picker lays its toggle and menu out in the row itself: the menu
     after its toggle in Tab order, on a line of its own under the row. */
  .row > :global(.disclosure) {
    display: contents;
  }

  /* In line with a wormhole's. */
  .row > :global(.disclosure > .kind-toggle) {
    padding: 0.15rem 0 0.15rem 0.2rem;
  }

  .row > :global(.disclosure > .kind-toggle > svg) {
    margin-right: calc(var(--kind-width) - 1.15rem);
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .row button {
    border: none;
    padding: 0 0.3rem;
    background: none;
  }

  /* Without room to spare, the rows come before lining up with the headers. */
  @container (max-width: 18rem) {
    section {
      --kind-width: 1.15rem;
    }
  }

  /* Narrow for its text (as MapView's own rules). */
  @container (max-width: 14rem) {
    section {
      --sig-id-width: auto;
    }
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
