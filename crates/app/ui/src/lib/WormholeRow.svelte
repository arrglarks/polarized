<!--
  A wormhole's row among the System panel's signatures (spec #585 §2, §3):
  one line that is a button, and under it, once pressed, the fields to fill in
  or change. Which row is open is the panel's (`openRow.svelte.ts`),
  and what a row says comes from `systemWormholes.ts`.
-->
<script lang="ts">
  import {
    commands,
    type EolStage,
    type EveScoutState,
    type MapId,
    type MassState,
    type Size,
  } from "./bindings";
  import { inferredClassColour } from "./classColour";
  import ClassTag from "./ClassTag.svelte";
  import ClassToggles from "./ClassToggles.svelte";
  import { clock } from "./clock.svelte";
  import { innerSurface } from "./closingSurface";
  import { claimantsText } from "./conflict";
  import ConflictFix from "./ConflictFix.svelte";
  import type { Claim } from "./connectionClaims.svelte";
  import EditableField from "./EditableField.svelte";
  import { checkedText } from "./eveScout";
  import EveScoutSource from "./EveScoutSource.svelte";
  import FieldWarning from "./FieldWarning.svelte";
  import KindIcon from "./KindIcon.svelte";
  import KindPicker from "./KindPicker.svelte";
  import LeadsToField from "./LeadsToField.svelte";
  import { keepFocusAfter } from "./leavingControl.svelte";
  import { closesOnEsc } from "./sidePanel";
  import { kindOf, type SignatureKind } from "./signatureKind";
  import { missingFrom, type ListedWormhole } from "./systemWormholes";
  import Toggles from "./Toggles.svelte";
  import type { Shown } from "./unknown";
  import {
    connectionLabel,
    eolStageText,
    firstSeenAt,
    MASS_LEFT,
    overriddenText,
    reportedText,
    shortState,
    toLocalInput,
  } from "./wormhole";
  import { wormholeEdits } from "./wormholeEdits";
  import WormholeSide from "./WormholeSide.svelte";

  const EOLS: { value: EolStage; text: string; name: string }[] = [
    { value: "Eol4h", text: "4h", name: eolStageText("Eol4h") },
    { value: "Eol1h", text: "1h", name: eolStageText("Eol1h") },
  ];
  const MASSES: { value: MassState; text: string; name: string }[] = [
    { value: "Reduced", text: MASS_LEFT.Reduced, name: "Mass reduced" },
    { value: "Critical", text: MASS_LEFT.Critical, name: "Mass critical" },
  ];

  let {
    mapId,
    system,
    row,
    classes,
    sizes,
    eveScout,
    open,
    offered,
    run,
    onPress,
    onEsc,
    onKind,
    onClaim,
    onSelectSystem,
    onLeadsTo,
    onError,
    editing = $bindable(false),
  }: {
    mapId: MapId;
    /** The system the row is in. */
    system: number;
    row: ListedWormhole;
    /** The classes that can be set by hand, from the view (`MapView.classes`). */
    classes: string[];
    /** The sizes that can be set by hand, from the view (`MapView.sizes`). */
    sizes: Size[];
    /** How fresh EVE-Scout's feed is here: an import's Checked. */
    eveScout: EveScoutState;
    /** Whether its fields show. */
    open: boolean;
    /** Its signature is offered for removal (`RemovalOffers`). */
    offered: boolean;
    /** Runs an edit, reporting a refused one; says whether it worked. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
    /** The row's button was pressed. */
    onPress: () => void;
    /** Esc in the opened row that nothing in it handled (W19). */
    onEsc: () => void;
    /** Writes its signature's kind at once. */
    onKind: (kind: SignatureKind) => void;
    /** Sends a claim for either end of its connection, or an un-claim. The
     * row stays open through it. */
    onClaim: (claim: Claim) => Promise<unknown>;
    /** Selects a system, showing its panel. */
    onSelectSystem: (system: number) => void;
    /** "Leads to" is about to be changed. */
    onLeadsTo: () => void;
    /** Shows a refused at-once change in the notices. */
    onError: (e: unknown) => void;
    /** Whether a field in it is being edited, so the panel's swap waits. */
    editing?: boolean;
  } = $props();

  const id = $props.id();
  const sig = $derived(row.sig);
  const edits = $derived(wormholeEdits(mapId, row.onMap));
  const collapsed = $derived(row.onMap.kind === "connection" && row.onMap.line.collapsed);
  /** The EVE-Scout entry it is imported from, if it is. */
  const entry = $derived(row.onMap.kind === "connection" ? row.onMap.line.eve_scout_entry : null);
  /** Which of its fields are being edited. */
  const fieldsEditing = $state({ name: false, near: false, far: false, firstSeen: false });
  $effect(() => {
    editing = Object.values(fieldsEditing).some(Boolean);
  });
  // A row that has gone holds nothing back.
  $effect(() => () => {
    editing = false;
  });
  /** What the line ends in. */
  const brief = $derived(row.lifeline && shortState(row.lifeline, clock.now));
  /** The same in full, as the wormhole's own panel says it. */
  const inFull = $derived((row.lifeline && connectionLabel(row.lifeline, clock.now)) || undefined);
  const gone = $derived(brief?.life === "expired" || brief?.life === "collapsed");
  /** Why it has a ⚠ and what its dot stands for (W9, W10), as their tooltips
   * and the button's description; empty without one. */
  const warned = $derived(row.warnings.join(" "));
  const missing = $derived(missingFrom(row, clock.now).join(", "));
  const toFill = $derived(missing && `Missing: ${missing}`);
  const about = $derived([warned, toFill].filter(Boolean).join(" "));
  /** A warning shows among its details. */
  const detailsWarn = $derived.by(() => {
    if (row.kindWarning !== null) return true;
    if (row.onMap.kind !== "connection") return false;
    const { far } = row.onMap;
    return far.no_type_fits || far.overridden_class !== null || far.conflict;
  });
  /** Whether its details show: folded each time the row opens, unless a
   * warning is among them. One that comes later unfolds them, and they stay
   * open when it goes, as focus may be in them. */
  let details = $state(false);
  $effect.pre(() => {
    if (!open) details = false;
    else if (detailsWarn) details = true;
  });
  /** Runs an edit of where it leads. */
  function changeLeadsTo(edit: () => Promise<unknown>): Promise<boolean> {
    onLeadsTo();
    return run(edit);
  }

  const when = (ms: number) => new Date(ms).toLocaleString();

  const commitFields = innerSurface();
  const keydown = closesOnEsc(() => onEsc());

  /** Commits a field being edited in it, as before the row closes (W18).
   * Whether nothing uncommitted is left. */
  export function commit(): Promise<boolean> {
    return commitFields();
  }

  /** Folding the details commits a field being edited in the row, as closing
   * it does (rule 5); they stay open with one that is refused. */
  async function toggleDetails(event: MouseEvent & { currentTarget: HTMLElement }) {
    event.currentTarget.focus();
    if (details && !(await commit())) return;
    details = !details;
  }

  let button: HTMLButtonElement;
  let fields = $state<HTMLElement>();

  /** WebKit on macOS doesn't focus a clicked button, and Esc is only heard
   * from inside the row (rule 16). */
  function press() {
    button.focus();
    onPress();
  }

  // A push can take a control away with focus on it: Collapsed once it is
  // marked, a warning's Clear, the conflict fix once it is settled. The row's
  // button is the nearest thing left (rule 21).
  keepFocusAfter(
    () => row,
    () => fields,
    () => button,
  );
</script>

{#snippet shown(value: Shown)}
  {#if value.inferred}<i class="inferred">{value.text}</i>{:else}{value.text}{/if}
{/snippet}

<!-- Why a field can't be set by hand (rule 32). -->
{#snippet given(field: "class" | "size")}
  <small id="{id}-{field}-given">from its type</small>
{/snippet}

<!-- Its signature's own fields. Each has its own name, signature included. -->
{#snippet nameAndKind()}
  {#if sig}
    <span class="label" aria-hidden="true">Name</span>
    <!-- One field for each signature: what is typed is that one's name. -->
    {#key sig.sig_id}
      <EditableField
        label="Name of {sig.sig_id}"
        labelHidden
        placeholder="Name"
        value={sig.name}
        onCommit={(v) => commands.setSignatureName(mapId, system, sig.sig_id, v)}
        bind:editing={fieldsEditing.name}
      />
    {/key}
    <span class="label" aria-hidden="true">Kind</span>
    <div class="control">
      <KindPicker
        label="Kind of {sig.sig_id}"
        kind={kindOf(sig.scan_group, sig.group)}
        named
        onPick={onKind}
      />
      {#if row.kindWarning}<FieldWarning text={row.kindWarning} />{/if}
    </div>
  {/if}
{/snippet}

<!-- Removing a signature takes the connection that claims it too, and a
     wormhole with no signature here is its connection. Both go at once, with
     an undo. -->
{#snippet ends()}
  <div class="wide ends">
    {#if edits?.markCollapsed && !collapsed}
      {@const { markCollapsed } = edits}
      <button type="button" class="danger" onclick={() => run(markCollapsed)}>Collapsed</button>
    {/if}
    {#if sig}
      <button
        type="button"
        class="danger"
        onclick={() => run(() => commands.removeSignature(mapId, system, sig.sig_id))}
        aria-label="Remove {sig.sig_id}">Remove</button
      >
    {:else if row.onMap.kind === "connection"}
      {@const { id: connection } = row.onMap.line}
      <button
        type="button"
        class="danger"
        onclick={() => run(() => commands.removeConnection(mapId, connection))}>Remove</button
      >
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class:open onkeydown={open ? keydown : undefined}>
  <button
    type="button"
    class="line"
    class:gone
    aria-expanded={open}
    aria-describedby={about ? `${id}-about` : undefined}
    bind:this={button}
    onclick={press}
  >
    <KindIcon kind="Wormhole" />
    <strong class:offered class:none={row.sigId === null}>{row.sigId ?? "no sig"}</strong>
    <span class="type">{#if row.holeType}{@render shown(row.holeType)}{:else}—{/if}</span>
    <span class="to">
      {#if row.onMap.kind === "conflict"}
        <span class="name">{claimantsText(row.onMap.claimants)}</span>
      {:else}
        {#if row.class?.inferred}
          <!-- As on a ghost card: a bare .class-tag, toned down, so the class
               keeps its inferred style inside it. -->
          <span class="class-tag" style:--class-colour={inferredClassColour(row.class.text)}
            >{@render shown(row.class)}</span
          >
        {:else if row.class}
          <ClassTag cls={row.class.text} />
        {/if}
        <span class="name" class:unknown={row.far === null}>{row.far?.name ?? "?"}</span>
      {/if}
    </span>
    <span class="state">
      {#if warned}<span class="warn-mark" title={warned} aria-hidden="true">⚠</span>{/if}
      {#if brief}
        <span class="life-{brief.life}" title={inFull}
          >{#if brief.size}{@render shown(brief.size)}{#if brief.rest}{" · "}{/if}{/if}{brief.rest}</span
        >
      {/if}
      <span class="dot" class:on={toFill} title={toFill || undefined} aria-hidden="true"></span>
    </span>
  </button>
  <!-- Out of the button, or it would be in its name too. -->
  <span id="{id}-about" hidden>{about}</span>

  {#if open}
    <div class="opened" role="group" aria-label="Wormhole {row.sigId ?? `to ${row.far?.name}`}" bind:this={fields}>
      {#if sig && row.onMap.kind === "conflict"}
        <ConflictFix {mapId} {system} {sig} />
        <div class="table">
          {@render nameAndKind()}
          {@render ends()}
        </div>
      {:else}
        <!-- What is filled in while scanning comes first, without names: each
             control says what it is to assistive technology. -->
        {#if row.onMap.kind === "unknown" && edits?.setClass}
          {@const { unknown } = row.onMap}
          {@const { setClass } = edits}
          <div class="control">
            <ClassToggles
              {classes}
              value={unknown.class}
              inferred={unknown.class_inferred}
              given={unknown.class_given}
              describedBy={unknown.class_given ? `${id}-class-given` : undefined}
              onPick={(cls) => run(() => setClass(cls))}
            />
            {#if unknown.class_given}{@render given("class")}{/if}
          </div>
          {#if unknown.overridden_class !== null}
            <FieldWarning
              text={overriddenText("Class", unknown.overridden_class, unknown.class)}
              clear={unknown.overridden_class}
              onClear={() => run(() => setClass(null))}
            />
          {/if}
        {/if}
        <!-- An unknown system that its report expired isn't on the map to be
             clicked, so this is where that is cleared (#113). -->
        {#if row.lifeline && edits && !collapsed}
          {@const { lifeline } = row}
          {@const { eol, mass } = lifeline.reported}
          {@const { setSize, setEol, setMass } = edits}
          <div class="strips">
            <div class="control">
              <Toggles
                label="Size"
                options={sizes.map((value) => ({ value, text: value }))}
                value={lifeline.size}
                inferred={lifeline.size_inferred}
                disabled={lifeline.size_given}
                describedBy={lifeline.size_given ? `${id}-size-given` : undefined}
                onPick={(size) => run(() => setSize(size))}
              />
              {#if lifeline.size_given}{@render given("size")}{/if}
            </div>
            <Toggles
              label="EOL"
              options={EOLS}
              value={eol?.stage ?? null}
              badNews
              onPick={(stage) => run(() => setEol(stage))}
            />
            <Toggles
              label="Mass left"
              options={MASSES}
              value={mass?.mass ?? null}
              badNews
              onPick={(left) => run(() => setMass(left))}
            />
          </div>
          {#if lifeline.overridden_size !== null}
            <FieldWarning
              text={overriddenText("Size", lifeline.overridden_size, lifeline.size)}
              clear={lifeline.overridden_size}
              onClear={() => run(() => setSize(null))}
            />
          {/if}
        {/if}
        <!-- One side component for a connection and an unknown system: a hole
             type being typed stays when the one becomes the other. -->
        {#if edits && (row.onMap.kind === "connection" || row.onMap.kind === "unknown")}
          <WormholeSide
            {mapId}
            side="this side"
            wormhole={row.onMap.kind === "connection" ? row.onMap.near : row.onMap.unknown}
            edits={edits.near}
            {run}
            {onClaim}
            {onSelectSystem}
            {onError}
            bind:editing={fieldsEditing.near}
          />
        {:else}
          <code>{row.sigId}</code>
        {/if}
        <LeadsToField {mapId} {system} {sig} far={row.far} run={changeLeadsTo} />

        <button
          type="button"
          class="details"
          aria-expanded={details}
          aria-controls={details ? `${id}-details` : undefined}
          onclick={toggleDetails}>Details</button
        >
        {#if details}
          <div class="table" id="{id}-details">
            {#if row.onMap.kind === "connection" && edits?.far}
              <span class="label tall" aria-hidden="true">Far side</span>
              <WormholeSide
                {mapId}
                side="the far side"
                wormhole={row.onMap.far}
                edits={edits.far}
                systemName={row.far?.name}
                {run}
                {onClaim}
                {onSelectSystem}
                {onError}
                bind:editing={fieldsEditing.far}
              />
            {/if}
            {@render nameAndKind()}
            {#if row.lifeline && edits}
              {@const { setFirstSeen } = edits}
              {@const { eol, mass } = row.lifeline.reported}
              <span class="label" aria-hidden={setFirstSeen !== null}>First seen</span>
              {#if setFirstSeen}
                <div class="date">
                  <EditableField
                    label="First seen"
                    labelHidden
                    type="datetime-local"
                    value={toLocalInput(row.lifeline.first_seen)}
                    onCommit={(text) => setFirstSeen(firstSeenAt(text))}
                    bind:editing={fieldsEditing.firstSeen}
                  />
                </div>
              {:else}
                <span>{when(row.lifeline.first_seen)}</span>
              {/if}
              {#if !collapsed && eol}
                <span class="label">EOL</span>
                <span>{reportedText(when(eol.at), eol.by_eve_scout)}</span>
              {/if}
              {#if !collapsed && mass}
                <span class="label">Mass left</span>
                <span>{reportedText(when(mass.at))}</span>
              {/if}
            {/if}
            {#if entry !== null}
              <span class="label">Source</span>
              <EveScoutSource {entry} {onError} />
              <span class="label">Checked</span>
              <span>{checkedText(eveScout, clock.now)}</span>
            {/if}
            {@render ends()}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  /* The columns line up down the list: all but the system's and the state's
     are of a set width. The system's gives way first, by cutting its name
     off; its class never is. Once no more than a letter or two of the name
     would be left, what doesn't fit goes on a line of its own instead. */
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.25rem;
    width: 100%;
    padding: 0.28rem 0.2rem;
    border: none;
    border-radius: 5px;
    background: none;
    font-size: 0.85rem;
    text-align: left;
  }

  .line:hover {
    background: var(--bg);
  }

  .open > .line .name {
    font-weight: 600;
  }

  /* As wide as its column's header (SignaturePanel). */
  .line > :global(svg) {
    margin-right: calc(var(--kind-width) - 1.15rem);
  }

  /* Its hole can no longer exist, or is reported gone: kept, dimmed (spec
     #100 §2). The fields under it aren't. */
  .line.gone > * {
    opacity: 0.55;
  }

  strong {
    flex: none;
    width: var(--sig-id-width);
    font-family: ui-monospace, monospace;
    white-space: nowrap;
  }

  strong.offered {
    text-decoration: line-through;
    color: var(--muted);
  }

  /* No signature is known for it here. */
  strong.none {
    font-family: inherit;
    font-weight: normal;
    color: var(--muted);
  }

  .type {
    flex: none;
    width: 2.35rem;
    color: var(--muted);
    white-space: nowrap;
  }

  .to {
    display: flex;
    flex: 1 1 0;
    align-items: baseline;
    gap: 0.25rem;
    min-width: min-content;
  }

  .to > :global(.class-tag) {
    flex: none;
  }

  /* It takes what the others leave. */
  .name {
    flex: 1 1 0;
    width: 0;
    min-width: 2em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.unknown {
    min-width: min-content;
  }

  .state {
    display: flex;
    align-items: baseline;
    gap: 0.25rem;
    margin-left: auto;
    color: var(--muted);
    font-size: 0.78rem;
    white-space: nowrap;
  }

  .state > [class^="life-"] {
    color: var(--life-colour, inherit);
  }

  .state > .warn-mark {
    color: var(--danger);
  }

  /* Something is still to fill in. Without that it keeps its column. */
  .dot {
    flex: none;
    align-self: center;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
  }

  .dot.on {
    background: var(--eol-4h);
  }

  /* An inferred value: italic with a dotted underline (#258). */
  .inferred {
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }

  .opened {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
    padding: 0.4rem 0.2rem 0.6rem;
    font-size: 0.85rem;
  }

  /* Size, EOL and mass share a line of the panel's width. */
  .strips {
    display: flex;
    flex-wrap: wrap;
    align-items: start;
    gap: 0.4rem;
  }

  .strips > * {
    flex: 1 1 auto;
  }

  .strips :global(.toggles) {
    display: flex;
    flex: 1 1 auto;
  }

  .strips :global(.toggles > button) {
    flex: 1 1 auto;
    padding: 0.25rem 0.3rem;
  }

  .details {
    justify-self: start;
    padding: 0;
    border: none;
    background: none;
    color: var(--muted);
    font-size: 0.8rem;
  }

  /* Not read out: `aria-expanded` says it. */
  .details::before {
    content: "▸ ";
    content: "▸ " / "";
  }

  .details[aria-expanded="true"]::before {
    content: "▾ ";
    content: "▾ " / "";
  }

  .table {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.45rem 0.7rem;
  }

  .label {
    color: var(--muted);
    font-size: 0.8rem;
  }

  /* Level with the first line of the side it names. */
  .label.tall {
    align-self: start;
    padding-top: 0.4rem;
  }

  .wide {
    grid-column: 1 / -1;
  }

  /* A control, and what is said about it under it, which makes it no wider. */
  .control {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.2rem;
  }

  .control > small {
    width: 0;
    min-width: 100%;
  }

  small {
    color: var(--muted);
    font-size: 0.75rem;
  }

  .ends {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.4rem;
  }

  /* A date can't wrap: without room for it beside its name, it goes under
     that. */
  @container (max-width: 18rem) {
    .date {
      grid-column: 1 / -1;
    }
  }

  /* Narrow for its text (as MapView's own rules): the system and the state
     go on a line of their own, and each field under its name. */
  @container (max-width: 14rem) {
    .line {
      position: relative;
      gap: 0 0.15rem;
      padding-inline: 0.1rem;
      font-size: 0.7rem;
    }

    /* Ends the first line. */
    .line::before {
      content: "";
      order: 1;
      flex-basis: 100%;
    }

    .type {
      width: auto;
    }

    .to {
      order: 2;
    }

    /* Closer together, to fit beside the class with a ⚠ too. */
    .state {
      order: 2;
      gap: 0.1rem;
      font-size: 0.65rem;
      word-spacing: -0.2em;
    }

    /* At the end of the first line, which has no room to give it. */
    .dot {
      position: absolute;
      top: 0.65rem;
      right: 0.1rem;
      width: 0.35rem;
      height: 0.35rem;
    }

    .opened {
      padding-inline: 0.1rem;
    }

    .table {
      grid-template-columns: minmax(0, 1fr);
      gap: 0.2rem;
    }

    .label.tall {
      padding-top: 0;
    }

    .date,
    .wide {
      grid-column: 1;
    }

    .strips :global(.toggles > button) {
      padding-inline: 0.15rem;
    }
  }
</style>
