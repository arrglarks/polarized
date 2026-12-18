<script lang="ts">
  // The selected system's signatures: the offer to remove the ones a scan
  // didn't contain, and adding, editing and removing them by hand. A row
  // edits in place (spec #316 §16.2): its scan group and group apply at
  // once and its name is an editable field.
  import {
    commands,
    type MapId,
    type ScanGroup,
    type SignatureGroup,
    type SignatureLine,
    type SystemCard,
  } from "./bindings";
  import { changeAtOnce } from "./atOnce";
  import { clock } from "./clock.svelte";
  import { claimantName, conflictText } from "./conflict";
  import EditableField from "./EditableField.svelte";
  import { farEndText } from "./farEnd";
  import { FocusFallback, firstOf } from "./focusFallback";
  import type { Outline } from "./flow";
  import { offerText } from "./paste";
  import { markHandled } from "./shortcuts";
  import { closesPanel } from "./sidePanel";
  import { commitSection, holdsDraft } from "./signatureSection";
  import LeadsToSearch from "./LeadsToSearch.svelte";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import StagedFormBox from "./StagedFormBox.svelte";
  import { isExpired, rowKnown } from "./unknown";
  import { eolStageText } from "./wormhole";

  let {
    mapId,
    card,
    run,
    onError,
    onOutline,
    commitOthers,
    editing = $bindable(false),
  }: {
    mapId: MapId;
    card: SystemCard;
    /** Runs an edit, reporting a refused one; says whether it worked. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
    /** Reports a refused at-once change in the notices. */
    onError: (e: unknown) => void;
    /** Outlines a claimed signature's connection and far system on the map
     * while its row is hovered or holds focus; `null` clears it. */
    onOutline: (outline: Outline | null) => void;
    /** Commits the panel's fields outside this section, as opening the Add
     * box does (spec #316 §16.1). */
    commitOthers: () => Promise<boolean>;
    /** Whether a row's name is being edited or the Add box holds a draft,
     * so the panel's swap waits (rule 6). */
    editing?: boolean;
  } = $props();

  function outline(sig: SignatureLine) {
    const far = sig.far_end;
    onOutline(far && { connection: far.connection_id, system: far.system.id });
  }

  /** Focus leaving a row clears its outline, unless it stays in the row. */
  function rowFocusOut(event: FocusEvent) {
    const row = event.currentTarget as HTMLElement;
    if (!row.contains(event.relatedTarget as Node | null)) onOutline(null);
  }

  const when = (ms: number) => new Date(ms).toLocaleString();

  const GROUPS: SignatureGroup[] = [
    "Unknown",
    "Wormhole",
    "Data",
    "Relic",
    "Gas",
    "Combat",
    "Ore",
  ];

  /** Whether the "Add signature" box is open (spec #316 §16.1). */
  let adding = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let added = $state({
    sigId: "",
    scanGroup: "Signature" as ScanGroup,
    group: "Unknown" as SignatureGroup,
    name: "",
  });
  /** Says a new row was added, without moving focus to it. */
  let announced = $state("");

  async function startAdd() {
    if (adding) {
      // Already open: back to its first field.
      focusAdd();
      return;
    }
    // Opening the box commits a field being edited elsewhere in the panel
    // (rule 5). A failed one keeps its text and error, so nothing is lost.
    await Promise.all([commitOthers(), commitNames()]);
    added = { sigId: "", scanGroup: "Signature", group: "Unknown", name: "" };
    announced = "";
    adding = true;
  }

  function focusAdd() {
    document.getElementById(`${id}-add-id`)?.focus();
  }

  async function add() {
    const { sigId, scanGroup, group, name } = added;
    await commands.addSignature(mapId, card.id, sigId, scanGroup, group, name);
    announced = `Added signature ${sigId.trim().toUpperCase()}`;
  }

  const id = $props.id();

  /** Each row's name field, and whether it is being edited, by sig ID. */
  let nameFields = $state<Record<string, EditableField | null>>({});
  let namesEditing = $state<Record<string, boolean>>({});

  $effect(() => {
    editing =
      card.signatures.some((s) => namesEditing[s.sig_id]) || (adding && holdsDraft(added));
  });

  function commitNames(): Promise<boolean> {
    return commitSection(Object.values(nameFields), null);
  }

  /** Commits each row's name, as the panel does before it closes or swaps
   * (rule 5). A draft in the Add box isn't dropped: the box takes focus
   * and the panel stays, to add it or cancel it. */
  export function commit(): Promise<boolean> {
    return commitSection(
      Object.values(nameFields),
      adding && holdsDraft(added) ? focusAdd : null,
    );
  }

  /** The latest pushed line of signature `sigId`. */
  const line = (sigId: string) => card.signatures.find((s) => s.sig_id === sigId);

  /** A row's scan group or group select: it writes that field alone, at
   * once, and goes back to the pushed value when Rust refuses (rule 9). */
  function setScanGroup(select: HTMLSelectElement, sigId: string) {
    changeAtOnce(
      select,
      () => line(sigId)?.scan_group ?? "",
      () => commands.setSignatureScanGroup(mapId, card.id, sigId, select.value as ScanGroup),
      onError,
    );
  }

  function setGroup(select: HTMLSelectElement, sigId: string) {
    changeAtOnce(
      select,
      () => line(sigId)?.group ?? "",
      () => commands.setSignatureGroup(mapId, card.id, sigId, select.value as SignatureGroup),
      onError,
    );
  }

  /** The section's heading: where focus goes once no row is left. */
  let heading = $state<HTMLElement>();

  const fallback = new FocusFallback();

  // Rust's push deletes the rows; by now the DOM shows them gone.
  $effect(() => {
    void card.signatures;
    void card.offered_for_removal;
    fallback.settle();
  });

  /** Runs a delete that may take away `origin`, which may hold focus:
   * focus then goes to the × on the `next` row, the `previous` one, or
   * else the heading (rule 21). */
  async function deleting(
    origin: HTMLElement,
    rows: { next?: Element | null; previous?: Element | null },
    edit: () => Promise<unknown>,
  ) {
    const x = (row: Element | null | undefined) =>
      row?.querySelector<HTMLElement>("button.remove") ?? null;
    fallback.leaving(origin, {
      next: x(rows.next),
      previous: x(rows.previous),
      container: heading,
    });
    if (!(await run(edit))) fallback.cancel();
  }

  /** The offer's Remove. With nothing it takes claimed, Rust deletes them
   * at once with one undo; otherwise it previews the cascade removal, and
   * its question takes the button's place. */
  function remove(event: Event, ids: string[]) {
    const offer = (event.currentTarget as HTMLElement).closest<HTMLElement>(".offer");
    if (offer) deleting(offer, {}, () => commands.removeSignatures(mapId, card.id, ids));
  }

  /** The row whose "Leads to" disclosure is open, by sig ID: one at a
   * time (spec #316 §16.7). */
  let naming = $state<string | null>(null);

  /** Esc that nothing inside handled closes Leads to and puts focus back
   * on its toggle (rule 18). */
  function leadsToKey(event: KeyboardEvent) {
    if (naming === null || !closesPanel(event)) return;
    markHandled(event);
    const row = (event.currentTarget as HTMLElement).closest("li");
    naming = null;
    row?.querySelector<HTMLElement>("button.leads-to-toggle")?.focus();
  }

  /** A press outside the open Leads to closes it, without moving focus.
   * Another row's toggle is left to its click, which opens that row's in
   * its place: closing this one first would move that toggle away from
   * under the pointer before the click lands. */
  function pointerDown(event: PointerEvent) {
    if (naming === null) return;
    const inside = (event.target as Element | null)?.closest?.("[data-leads-to]");
    // A removal question open in it stays: leaving a question by click
    // neither confirms nor cancels it, and the map shows its preview.
    const asking = document.querySelector(".leads-to-search .ask") !== null;
    if (!inside && !asking) naming = null;
  }

  /** The fix's pick on each conflicted row, by sig ID: a claimant's
   * connection ID, or `""` for "Neither (unknown)". */
  let keeping = $state<Record<string, string>>({});

  /** Keeps one claim of a conflicted signature, or none (spec #100 §9.5).
   * A founding claim that loses previews its cascade removal, and its
   * question takes Keep's place. */
  function resolve(event: SubmitEvent, sig: SignatureLine) {
    event.preventDefault();
    const keep = keeping[sig.sig_id] ?? sig.conflict[0].connection_id;
    run(() =>
      commands.resolveConflict(mapId, card.id, sig.sig_id, keep === "" ? null : keep),
    );
  }

  /** The × on a row. A claimed signature previews its cascade removal,
   * and its question takes the ×'s place; an unclaimed one is deleted at
   * once with an undo (Rust decides which). */
  function removeOne(event: Event, sigId: string) {
    const row = (event.currentTarget as HTMLElement).closest("li");
    if (!row) return;
    const rows = { next: row.nextElementSibling, previous: row.previousElementSibling };
    deleting(row, rows, () => commands.removeSignature(mapId, card.id, sigId));
  }

  /** Each row's element, by sig ID. */
  const rows: Record<string, HTMLElement> = $state({});

  /** Where focus goes once a row's removal took the row: the × on the
   * next row, the previous one, or else the heading (rule 21). */
  function afterRow(sigId: string) {
    const row = rows[sigId];
    const x = (el: Element | null | undefined) =>
      el?.querySelector<HTMLElement>("button.remove") ?? null;
    const next = x(row?.nextElementSibling);
    const previous = x(row?.previousElementSibling);
    return firstOf(
      () => next,
      () => previous,
      () => heading,
    );
  }
</script>

<svelte:document onpointerdown={pointerDown} />

<section aria-label="Signatures">
  <header>
    <h3 tabindex="-1" bind:this={heading}>Signatures ({card.signatures.length})</h3>
    <button bind:this={addButton} onclick={startAdd} aria-expanded={adding}>Add</button>
  </header>
  <p class="visually-hidden" role="status">{announced}</p>

  {#if card.offered_for_removal.length > 0}
    <div class="offer" role="alert">
      <p>{offerText(card.offered_for_removal.length)}</p>
      <p class="ids">{card.offered_for_removal.join(", ")}</p>
      <RemovalQuestion
        trigger={{ kind: "Paste", system: card.id }}
        fallback={() => heading}
        onOpen={() => fallback.cancel()}
      >
        {#snippet control()}
          <button class="danger" onclick={(e) => remove(e, card.offered_for_removal)}>
            Remove
          </button>
        {/snippet}
      </RemovalQuestion>
    </div>
  {/if}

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
          placeholder="ABC-123"
          maxlength="7"
          autocomplete="off"
        />
      </label>
      <label>
        Scan group
        <select name="scan-group" bind:value={added.scanGroup}>
          <option value="Signature">Signature</option>
          <option value="Anomaly">Anomaly</option>
        </select>
      </label>
      <label>
        Group
        <select name="group" bind:value={added.group}>
          {#each GROUPS as g (g)}<option value={g}>{g}</option>{/each}
        </select>
      </label>
      <label>
        Name
        <input name="name" bind:value={added.name} placeholder="optional" autocomplete="off" />
      </label>
    </StagedFormBox>
  {/if}

  {#if card.signatures.length === 0 && !adding}
    <p class="hint">Copy the probe scanner's results and press Ctrl+V.</p>
  {/if}

  <ul>
    {#each card.signatures as sig (sig.sig_id)}
      <li
        bind:this={rows[sig.sig_id]}
        class:missing={card.offered_for_removal.includes(sig.sig_id)}
        class:expired={isExpired(sig, clock.now)}
        onmouseenter={() => outline(sig)}
        onmouseleave={() => onOutline(null)}
        onfocusin={() => outline(sig)}
        onfocusout={rowFocusOut}
      >
        <div class="row">
          <strong>{sig.sig_id}</strong>
          <select
            class="quiet"
            aria-label="Scan group of {sig.sig_id}"
            value={sig.scan_group}
            onchange={(e) => setScanGroup(e.currentTarget, sig.sig_id)}
          >
            <option value="Signature">Signature</option>
            <option value="Anomaly">Anomaly</option>
          </select>
          <select
            class="quiet"
            aria-label="Group of {sig.sig_id}"
            value={sig.group}
            onchange={(e) => setGroup(e.currentTarget, sig.sig_id)}
          >
            {#each GROUPS as g (g)}<option value={g}>{g}</option>{/each}
          </select>
          {#if isExpired(sig, clock.now)}
            <span class="expired-mark">expired</span>
          {/if}
          {#if sig.warning}
            <!-- Facts about its wormhole that can't all be true (#261):
                 the panel the row leads to says which. -->
            <span class="warn-mark" title="The facts about this wormhole can't all be true"
              >⚠</span
            >
          {/if}
          <span class="spacer"></span>
          {#if sig.can_lead_to}
            <button
              class="leads-to-toggle"
              data-leads-to={sig.sig_id}
              onclick={() => (naming = naming === sig.sig_id ? null : sig.sig_id)}
              onkeydown={leadsToKey}
              aria-expanded={naming === sig.sig_id}
            >
              Leads to
            </button>
            {#if naming === sig.sig_id}
              <!-- Next to its toggle, so Tab goes in from it; drawn under the
                   row. The keys belong to the search; Esc it leaves closes
                   Leads to. -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="leads-to-search" data-leads-to={sig.sig_id} onkeydown={leadsToKey}>
                <LeadsToSearch
                  {mapId}
                  system={card.id}
                  sigId={sig.sig_id}
                  founding={sig.far_end?.founding ?? false}
                  {run}
                  onDone={() => (naming = null)}
                  fallback={() =>
                    rows[sig.sig_id]?.querySelector<HTMLElement>(".leads-to-toggle") ?? null}
                />
              </div>
            {/if}
          {/if}
          <RemovalQuestion
            trigger={{ kind: "Signature", system: card.id, sig_id: sig.sig_id }}
            fallback={() => afterRow(sig.sig_id)}
            onOpen={() => fallback.cancel()}
          >
            {#snippet control()}
              <button
                class="icon danger remove"
                onclick={(e) => removeOne(e, sig.sig_id)}
                aria-label="Remove {sig.sig_id}">×</button
              >
            {/snippet}
          </RemovalQuestion>
        </div>
        <EditableField
          label="Name of {sig.sig_id}"
          labelHidden
          placeholder="Name"
          value={sig.name}
          onCommit={(v) => commands.setSignatureName(mapId, card.id, sig.sig_id, v)}
          bind:editing={
            () => namesEditing[sig.sig_id] ?? false, (v) => (namesEditing[sig.sig_id] = v)
          }
          bind:this={nameFields[sig.sig_id]}
        />
        {#if sig.eol_reported !== null}
          <!-- Offered here too, as an unknown system its report expired
               can't be opened on the map (#113). -->
          <div class="eol">
            {eolStageText(sig.eol_reported.stage)} reported
            {when(sig.eol_reported.at)}
            <button
              onclick={() =>
                run(() => commands.clearSignatureEol(mapId, card.id, sig.sig_id))}
              aria-label="Clear EOL on {sig.sig_id}"
            >
              Clear EOL
            </button>
          </div>
        {/if}
        {#if sig.conflict.length > 0}
          <form class="conflict" onsubmit={(e) => resolve(e, sig)}>
            <p role="alert">⚠ {conflictText(sig.conflict)}</p>
            <select
              aria-label="Which hole {sig.sig_id} is"
              value={keeping[sig.sig_id] ?? sig.conflict[0].connection_id}
              onchange={(e) =>
                (keeping[sig.sig_id] = (e.currentTarget as HTMLSelectElement).value)}
            >
              {#each sig.conflict as c (c.connection_id)}
                <option value={c.connection_id}>{claimantName(c)}</option>
              {/each}
              <option value="">Neither (unknown)</option>
            </select>
            <RemovalQuestion
              trigger={{ kind: "Conflict", system: card.id, sig_id: sig.sig_id }}
            >
              {#snippet control()}
                <button type="submit" class="primary">Keep</button>
              {/snippet}
            </RemovalQuestion>
          </form>
        {:else if sig.far_end}
          <div class="leads-to">{farEndText(sig.far_end)}</div>
        {:else}
          <!-- What is known of its wormhole, kept once it expires (#260). -->
          {@const known = rowKnown(sig)}
          {#if known !== null}<div class="leads-to">{known}</div>{/if}
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  section {
    display: grid;
    gap: 0.4rem;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h3 {
    margin: 0;
    font-size: 0.9rem;
  }

  .offer {
    display: grid;
    gap: 0.3rem;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.9rem;
  }

  .offer p {
    margin: 0;
  }

  .offer .ids {
    color: var(--muted);
    font-family: ui-monospace, monospace;
  }

  .offer button {
    justify-self: start;
  }

  ul {
    display: grid;
    gap: 0.2rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: 0.25rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }

  li.missing strong {
    text-decoration: line-through;
    color: var(--muted);
  }

  /* An unclaimed wormhole signature whose hole can no longer exist: kept,
     dimmed, its unknown system hidden (spec #100 §2). */
  li.expired .row {
    opacity: 0.55;
  }

  .expired-mark {
    color: var(--muted);
    font-style: italic;
  }

  /* Facts about its wormhole that can't all be true (#261). */
  .warn-mark {
    color: var(--danger);
  }

  /* A sig claimed for more than one connection (spec #100 §9). */
  .conflict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    margin: 0.2rem 0 0;
  }

  .conflict p {
    flex-basis: 100%;
    margin: 0;
    color: var(--danger);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  strong {
    font-family: ui-monospace, monospace;
    white-space: nowrap;
  }

  .spacer {
    flex: 1;
  }

  /* Leads to's popover: after its toggle in Tab order, on a line of its
     own under the row. */
  .leads-to-search {
    order: 1;
    flex-basis: 100%;
    display: grid;
    gap: 0.3rem;
  }

  /* Variant B of the prototype (#299): quiet selects that read as text
     until hovered or focused. */
  select.quiet {
    padding: 0.1rem 0.2rem;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: inherit;
    font: inherit;
  }

  select.quiet:hover {
    border-color: var(--border);
  }

  select.quiet:focus {
    border-color: var(--accent);
    background: var(--bg);
  }

  .leads-to,
  .eol,
  .hint {
    color: var(--muted);
  }

  .hint {
    margin: 0;
    font-size: 0.9rem;
  }

  .row button {
    border: none;
    padding: 0 0.3rem;
    background: none;
  }

  .row .leads-to-toggle {
    color: var(--accent);
    font-size: 0.85rem;
    white-space: nowrap;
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
