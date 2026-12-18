<script lang="ts">
  // A connection's two wormholes, its countdown and what members saw in
  // game. Every edit names the map, and the view push brings it back.
  import {
    commands,
    type ConnectionLine,
    type EolStage,
    type EveScoutState,
    type MapId,
    type MassState,
    type Size,
    type WormholeLine,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import { markHandled } from "./shortcuts";
  import { closesPanel, commitAll } from "./sidePanel";
  import { checkedText, EVE_SCOUT_WEBSITE, openEveScout } from "./eveScout";
  import FieldWarning from "./FieldWarning.svelte";
  import PossibleTypes from "./PossibleTypes.svelte";
  import ValueSelect from "./ValueSelect.svelte";
  import {
    NO_TYPE_FITS,
    connectionLabel,
    eolReportText,
    fromLocalInput,
    lifeState,
    lifetimeText,
    massText,
    overriddenText,
    toLocalInput,
  } from "./wormhole";

  let {
    mapId,
    line,
    sizes,
    eveScout,
    nameOf,
    onSelectSystem,
    onClose,
    onError,
  }: {
    mapId: MapId;
    line: ConnectionLine;
    /** The sizes that can be set by hand, from the view (`MapView.sizes`). */
    sizes: Size[];
    /** How fresh EVE-Scout's feed is here: an import's Checked row. */
    eveScout: EveScoutState;
    nameOf: (systemId: number) => string;
    /** Selects a system, showing its panel: where a conflicted sig's row
     * offers the fix. */
    onSelectSystem: (systemId: number) => void;
    onClose: () => void;
    onError: (e: unknown) => void;
  } = $props();

  // The panel is keyed by connection, so the drafts start from it once.
  const draft = (w: WormholeLine) => ({ hole_type: w.hole_type ?? "" });
  // svelte-ignore state_referenced_locally
  let ends = $state([draft(line.a_wormhole), draft(line.b_wormhole)]);
  // svelte-ignore state_referenced_locally
  let firstSeen = $state(toLocalInput(line.first_seen));

  const wormholes = $derived([line.a_wormhole, line.b_wormhole]);
  const life = $derived(lifeState(line, clock.now));
  const status = $derived(connectionLabel(line, clock.now));
  const when = (ms: number) => new Date(ms).toLocaleString();

  /** Commits a field being edited, as the panel does before it closes or
   * swaps (rule 5). Whether nothing uncommitted is left. Its fields join
   * this list as they become editable fields (spec #316 §18, §19). */
  export function commit(): Promise<boolean> {
    return commitAll([]);
  }

  /** Esc that no inner layer handled closes the panel, like × (rule 17). */
  function keydown(event: KeyboardEvent) {
    if (!closesPanel(event)) return;
    markHandled(event);
    onClose();
  }

  async function run(edit: () => Promise<unknown>) {
    try {
      await edit();
    } catch (e) {
      onError(e);
    }
  }

  // A pick is the ordinary hole type edit, exactly as typing it, and on
  // the clicked end alone: the other end's type stays inferred.
  function pick(i: number, code: string) {
    ends[i].hole_type = code;
    run(() => commands.setHoleType(mapId, line.id, wormholes[i].system, code));
  }

  // Saves only the hole type: the sig changes by claiming, below.
  function saveEnd(event: SubmitEvent, i: number) {
    event.preventDefault();
    const w = wormholes[i];
    run(() => commands.setHoleType(mapId, line.id, w.system, ends[i].hole_type));
  }

  // Picking a sig claims it for this end; "none" un-claims the one there.
  function claim(event: Event, w: WormholeLine) {
    const sig = (event.currentTarget as HTMLSelectElement).value;
    run(() => commands.claimSignature(mapId, line.id, w.system, sig || null));
  }

  // The pair's size set by hand (#256): `null` clears it.
  function setSize(value: Size | null) {
    run(() => commands.setConnectionSize(mapId, line.id, value));
  }

  function saveFirstSeen(event: SubmitEvent) {
    event.preventDefault();
    const at = fromLocalInput(firstSeen);
    if (at === null) return;
    run(() => commands.setFirstSeen(mapId, line.id, at));
  }

  function reportEol(stage: EolStage) {
    run(() => commands.reportEol(mapId, line.id, stage));
  }

  function reportMass(mass: MassState) {
    run(() => commands.reportMass(mapId, line.id, mass));
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside aria-label="Connection {nameOf(line.a)} to {nameOf(line.b)}" onkeydown={keydown}>
  <header>
    <h2>{nameOf(line.a)} ↔ {nameOf(line.b)}</h2>
    <button class="icon" onclick={onClose} aria-label="Close">×</button>
  </header>

  <p class="status life-{life}" role="status">
    {#if life === "unknown"}
      No estimate: set a hole type or report EOL.
    {:else}
      {status}
    {/if}
  </p>

  {#each wormholes as w, i (w.system)}
    <form class="end" onsubmit={(e) => saveEnd(e, i)}>
      <h3>In {nameOf(w.system)}</h3>
      <div class="fields">
        {#if w.founding}
          <label>
            Sig
            <output title="Founded on this signature: change it with “Leads to” on its row">
              {w.sig_id}
            </output>
          </label>
        {:else}
          <label>
            Sig
            <select value={w.sig_id ?? ""} onchange={(e) => claim(e, w)}>
              <option value="">none</option>
              {#if w.sig_id}
                <option value={w.sig_id}>{w.sig_id}</option>
              {/if}
              {#each w.claimable as sig (sig)}
                <option value={sig}>{sig}</option>
              {/each}
            </select>
          </label>
        {/if}
        <label>
          Type
          <!-- An inferred type (#259) is the placeholder: typing overrides it. -->
          <input
            bind:value={ends[i].hole_type}
            maxlength="8"
            placeholder={w.inferred_hole_type ?? ""}
            class:inferred={w.inferred_hole_type !== null}
          />
        </label>
        <button type="submit">Save</button>
      </div>
      <PossibleTypes
        possible={w.possible_hole_types ?? []}
        label="Possible hole types in {nameOf(w.system)}"
        onPick={(code) => pick(i, code)}
      />
      <!-- A warning (#261) never blocks an edit: it sits under its field. -->
      {#if w.no_type_fits}
        <FieldWarning text={NO_TYPE_FITS} />
      {/if}
      {#if w.overridden_class !== null && w.sig_id !== null}
        {@const sigId = w.sig_id}
        <FieldWarning
          text={overriddenText("Class", w.overridden_class, w.class)}
          clear={w.overridden_class}
          onClear={() => run(() => commands.setSignatureClass(mapId, w.system, sigId, null))}
        />
      {/if}
      {#if w.founding}
        <p class="hint">Founding signature: change it with “Leads to” on its row.</p>
      {/if}
      {#if w.conflict}
        <p class="conflict" role="alert">
          ⚠ {w.sig_id} is claimed by another connection too.
          <button type="button" class="link" onclick={() => onSelectSystem(w.system)}>
            Fix it on its row in {nameOf(w.system)}
          </button>
        </p>
      {/if}
      {#if w.details}
        <p class="facts">
          {lifetimeText(w.details.lifetime_minutes)}
          · {massText(w.details.max_mass_kg)}
          · jump {massText(w.details.max_jump_mass_kg)} ({w.details.size})
          {#if w.details.class}· to {w.details.class}{/if}
        </p>
      {/if}
    </form>
  {/each}

  {#if !line.collapsed}
    <!-- One size for the pair. While a hole type gives it, that one counts:
         shown, and not set here. An inferred one is the default option, in
         italic. The far system gives the class. -->
    <div class="size">
      <ValueSelect
        label="Size"
        value={line.size}
        inferred={line.size_inferred}
        given={line.size_given}
        options={sizes}
        onChange={setSize}
      />
    </div>
    {#if line.overridden_size !== null}
      <FieldWarning
        text={overriddenText("Size", line.overridden_size, line.size)}
        clear={line.overridden_size}
        onClear={() => setSize(null)}
      />
    {/if}
  {/if}

  {#if line.eve_scout_entry !== null}
    <dl class="source">
      <dt>Source</dt>
      <dd>
        <a href={EVE_SCOUT_WEBSITE} onclick={(e) => openEveScout(e, onError)}>EVE-Scout</a>
        entry {line.eve_scout_entry}
      </dd>
      <dt>Checked</dt>
      <dd>{checkedText(eveScout, clock.now)}</dd>
    </dl>
  {/if}

  <form class="first-seen" onsubmit={saveFirstSeen}>
    <label>
      First seen
      <input type="datetime-local" bind:value={firstSeen} />
    </label>
    <button type="submit" disabled={fromLocalInput(firstSeen) === null}>
      Set
    </button>
  </form>

  {#if !line.collapsed}
    <section>
      <h3>Seen in game</h3>
      <div class="actions">
        <button onclick={() => reportEol("Eol4h")}>EOL 4h</button>
        <button onclick={() => reportEol("Eol1h")}>EOL 1h</button>
        {#if line.reported.eol !== null}
          <button onclick={() => run(() => commands.clearEol(mapId, line.id))}>
            Undo EOL
          </button>
        {/if}
        <button onclick={() => reportMass("Reduced")}>Mass reduced</button>
        <button onclick={() => reportMass("Critical")}>Mass critical</button>
        <button
          class="danger"
          onclick={() => run(() => commands.markCollapsed(mapId, line.id))}
        >
          Collapsed
        </button>
      </div>
    </section>
  {/if}

  <ul class="reports">
    {#if line.reported.eol !== null}
      <li>{eolReportText(line.reported.eol, when(line.reported.eol.at))}</li>
    {/if}
    {#if line.reported.mass !== null}
      <li>
        Mass {line.reported.mass.mass.toLowerCase()} reported
        {when(line.reported.mass.at)}
      </li>
    {/if}
    {#if line.reported.collapsed !== null}
      <li>Collapsed {when(line.reported.collapsed)}</li>
    {/if}
  </ul>

  <section class="remove">
    <button
      class="danger"
      onclick={() =>
        run(() => commands.previewConnectionRemoval(mapId, line.id, null))}
    >
      Remove
    </button>
    <p class="hint">Shows on the map what goes with it before anything is removed.</p>
  </section>
</aside>

<style>
  aside {
    display: grid;
    align-content: start;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1.05rem;
  }

  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }

  .source {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 10px;
    margin: 0;
    font-size: 0.8rem;
  }

  .source dt {
    color: var(--muted);
  }

  .source dd {
    margin: 0;
  }

  .source a {
    color: var(--es);
  }

  .status {
    margin: 0;
    font-weight: 600;
    color: var(--life-colour, currentColor);
  }

  .life-unknown,
  .life-collapsed {
    color: var(--muted);
    font-weight: normal;
  }

  .fields {
    display: flex;
    align-items: end;
    gap: 0.4rem;
  }

  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.85rem;
  }

  .fields input {
    width: 5.5rem;
  }

  output {
    padding: 0.3rem 0;
    font-family: monospace;
  }

  select {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  input {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  .facts {
    margin: 0.3rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .size {
    justify-self: start;
  }

  input.inferred::placeholder {
    font-style: italic;
    color: var(--muted);
  }

  .first-seen {
    display: flex;
    align-items: end;
    gap: 0.4rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .remove {
    border-top: 1px solid var(--border);
    padding-top: 0.75rem;
  }

  /* This side's sig is claimed by another connection too (spec #100 §9). */
  .conflict {
    margin: 0.3rem 0 0;
    color: var(--danger);
    font-size: 0.85rem;
  }

  /* An end's chips and warnings (#259, #261) sit just under its fields. */
  .end > :global(.chips),
  .end > :global(.warn) {
    margin-top: 0.3rem;
  }

  .hint {
    margin: 0.25rem 0 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .reports {
    margin: 0;
    padding-left: 1rem;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
