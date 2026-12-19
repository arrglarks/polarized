<script lang="ts">
  // The selected system's signatures, sorted into sections by signature kind
  // (#360): the offer to remove the ones a scan didn't contain, and adding,
  // editing and removing them by hand. A row edits in place (spec #316
  // §16.2): its kind, picked from its icon and sig ID (#350, #364), applies
  // at once and its name is an editable field.
  import {
    commands,
    type MapId,
    type SignatureLine,
    type SystemCard,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import ConflictFix from "./ConflictFix.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import EditableField from "./EditableField.svelte";
  import { farEndText } from "./farEnd";
  import { FocusFallback, firstOf, focusIfLost } from "./focusFallback";
  import type { Outline } from "./flow";
  import { offerText } from "./paste";
  import { closingSurface } from "./closingSurface";
  import { inSections } from "./kindSections";
  import { holdsDraft, keepDraft } from "./signatureSection";
  import KindPicker from "./KindPicker.svelte";
  import LeadsToSearch from "./LeadsToSearch.svelte";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import StagedFormBox from "./StagedFormBox.svelte";
  import { sigIdInput } from "./sigIdInput";
  import { kindOf, UNKNOWN, type SignatureKind } from "./signatureKind";
  import { isExpired, rowKnown } from "./unknown";
  import { eolStageText } from "./wormhole";

  let {
    mapId,
    card,
    run,
    onError,
    onOutline,
    commitPanel,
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
    /** Commits the panel's fields, this section's names too, as opening the Add
     * box does (spec #316 §16.1). */
    commitPanel: () => Promise<boolean>;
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

  /** The Add box's fields, as it opens. */
  function blank(): { sigId: string; kind: SignatureKind; name: string } {
    return { sigId: "", kind: UNKNOWN, name: "" };
  }

  /** Whether the "Add signature" box is open (spec #316 §16.1). */
  let adding = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let added = $state(blank());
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

  /** Whether each row's name is being edited, by sig ID. */
  let namesEditing = $state<Record<string, boolean>>({});

  $effect(() => {
    editing =
      card.signatures.some((s) => namesEditing[s.sig_id]) || (adding && holdsDraft(added));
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

  /** Every row in section order, the first of each section with its
   * count, for the heading. One list, so a row that changes section moves
   * there with what is typed or open in it, instead of being made anew. */
  const listed = $derived(
    inSections(card.signatures).flatMap(({ name, signatures }) =>
      signatures.map((sig, i) => ({
        sig,
        section: name,
        count: i === 0 ? signatures.length : null,
      })),
    ),
  );

  // Moving a row in the page drops focus from it: put it back, or on the
  // row's kind if the new kind took the focused control away (rule 21).
  let list: HTMLElement;
  let held: { control: HTMLElement; row: HTMLElement; section?: string } | null = null;
  $effect.pre(() => {
    void listed;
    const control = document.activeElement;
    const row = list?.contains(control) ? control?.closest("li") : null;
    held =
      row && control instanceof HTMLElement
        ? { control, row, section: row.dataset.section }
        : null;
  });
  $effect(() => {
    void listed;
    if (held && held.row.dataset.section !== held.section) {
      focusIfLost(held.control, held.row.querySelector<HTMLElement>(".kind-toggle"));
    }
    held = null;
  });

  /** The Signatures heading: where focus goes once no row is left. */
  let heading = $state<HTMLElement>();

  const fallback = new FocusFallback();

  // Rust's push deletes the rows; by now the DOM shows them gone.
  $effect(() => {
    void card.signatures;
    void card.offered_for_removal;
    fallback.settle();
  });

  /** The × on the nearest row after `row` and before it, in any section. */
  function neighbours(row: Element | undefined) {
    const nearest = (way: "nextElementSibling" | "previousElementSibling") => {
      for (let el = row?.[way]; el; el = el[way]) {
        const x = el.querySelector<HTMLElement>("button.remove");
        if (x) return x;
      }
      return null;
    };
    return { next: nearest("nextElementSibling"), previous: nearest("previousElementSibling") };
  }

  /** Runs a delete that may take away `origin`, which may hold focus:
   * focus then goes to `next`, `previous`, or else the heading (rule 21). */
  async function deleting(
    origin: HTMLElement,
    places: { next?: HTMLElement | null; previous?: HTMLElement | null },
    edit: () => Promise<unknown>,
  ) {
    fallback.leaving(origin, { ...places, container: heading });
    if (!(await run(edit))) fallback.cancel();
  }

  /** The offer's Remove. With nothing it takes claimed, Rust deletes them
   * at once with one undo; otherwise it previews the cascade removal, and
   * its question takes the button's place. */
  function remove(event: Event, ids: string[]) {
    const offer = (event.currentTarget as HTMLElement).closest<HTMLElement>(".offer");
    if (offer) deleting(offer, {}, () => commands.removeSignatures(mapId, card.id, ids));
  }

  /** The × on a row. A claimed signature previews its cascade removal,
   * and its question takes the ×'s place; an unclaimed one is deleted at
   * once with an undo (Rust decides which). */
  function removeOne(event: Event, sigId: string) {
    const row = (event.currentTarget as HTMLElement).closest("li");
    if (!row) return;
    deleting(row, neighbours(row), () => commands.removeSignature(mapId, card.id, sigId));
  }

  /** Each row's element, by sig ID. */
  const rows: Record<string, HTMLElement> = $state({});

  /** Where focus goes once a row's removal took the row: the × on the
   * next row, the previous one, or else the heading (rule 21). */
  function afterRow(sigId: string) {
    const { next, previous } = neighbours(rows[sigId]);
    return firstOf(
      () => next,
      () => previous,
      () => heading,
    );
  }
</script>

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
    {#each listed as { sig, section, count } (sig.sig_id)}
      {#if count !== null}
        <li class="section"><h4>{section} ({count})</h4></li>
      {/if}
      <li
        bind:this={rows[sig.sig_id]}
        data-section={section}
        class:missing={card.offered_for_removal.includes(sig.sig_id)}
        class:expired={isExpired(sig, clock.now)}
        onmouseenter={() => outline(sig)}
        onmouseleave={() => onOutline(null)}
        onfocusin={() => outline(sig)}
        onfocusout={rowFocusOut}
      >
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
            bind:editing={
              () => namesEditing[sig.sig_id] ?? false, (v) => (namesEditing[sig.sig_id] = v)
            }
          />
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
          {#if sig.can_lead_to}
            <!-- One of the window's disclosure menus (rule 18, spec #316
                 §16.7): opening it closes any other, another row's Leads to
                 included. The search comes right after its toggle, so Tab
                 goes in from it; it is drawn under the row. -->
            <DisclosureMenu>
              {#snippet toggle(attrs)}
                <button {...attrs} class="leads-to-toggle">Leads to</button>
              {/snippet}
              {#snippet children(close)}
                <div class="leads-to-search">
                  <LeadsToSearch
                    {mapId}
                    system={card.id}
                    sigId={sig.sig_id}
                    founding={sig.far_end?.founding ?? false}
                    {run}
                    onDone={close}
                    fallback={() =>
                      rows[sig.sig_id]?.querySelector<HTMLElement>(".leads-to-toggle") ?? null}
                  />
                </div>
              {/snippet}
            </DisclosureMenu>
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
          <ConflictFix {mapId} system={card.id} {sig} />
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
    grid-template-columns: minmax(0, 1fr);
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

  li.section {
    padding-top: 0.5rem;
  }

  h4 {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  li.missing strong {
    text-decoration: line-through;
    color: var(--muted);
  }

  /* An unclaimed wormhole signature whose hole can no longer exist: kept,
     dimmed, its unknown system hidden (spec #100 §2). Its open kind menu
     isn't dimmed, nor is its name while you edit it or it has a message. */
  li.expired .row:not(:has(:global([role="menu"], .field :focus, .field p))) {
    opacity: 0.55;
  }

  .expired-mark {
    color: var(--muted);
    font-size: 0.8rem;
    font-style: italic;
  }

  /* Facts about its wormhole that can't all be true (#261). */
  .warn-mark {
    color: var(--danger);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.25rem;
  }

  strong {
    font-family: ui-monospace, monospace;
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

  /* The kind picker and Leads to lay their toggle and popover out in the
     row itself: the popover after its toggle in Tab order, on a line of its
     own under the row. */
  .row > :global(.disclosure) {
    display: contents;
  }

  .leads-to-search {
    order: 1;
    flex-basis: 100%;
    display: grid;
    gap: 0.3rem;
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
    padding: 0 0.15rem;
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
