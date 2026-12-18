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
  import { changeAtOnce } from "./atOnce";
  import { clock } from "./clock.svelte";
  import EditableField from "./EditableField.svelte";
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
    firstSeenAt,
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
    /** Selects a system, showing its panel, once a field being edited has
     * committed: "In X", and the fix on a conflicted sig's row there.
     * Focus goes to this connection's row in it (rule 34). */
    onSelectSystem: (systemId: number) => void;
    onClose: () => void;
    onError: (e: unknown) => void;
  } = $props();

  // Each end's Type field, so a possible-type chip can replace its text.
  // Read only on a pick, so it needn't be reactive.
  const typeFields: EditableField[] = [];
  let firstSeenField = $state<EditableField>();

  const wormholes = $derived([line.a_wormhole, line.b_wormhole]);
  const life = $derived(lifeState(line, clock.now));
  const status = $derived(connectionLabel(line, clock.now));
  const when = (ms: number) => new Date(ms).toLocaleString();

  /** Commits a field being edited, as the panel does before it closes or
   * swaps (rule 5). Whether nothing uncommitted is left. */
  export function commit(): Promise<boolean> {
    return commitAll([...typeFields, firstSeenField]);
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

  // Writes one end's hole type, and that alone: the other end's type stays
  // inferred, and the sig changes by claiming, below.
  function setHoleType(w: WormholeLine, code: string) {
    return commands.setHoleType(mapId, line.id, w.system, code);
  }

  // Picking a sig claims it for this end at once; "none" un-claims the one
  // there. A refused pick goes back to the claimed sig (rule 9).
  function claim(select: HTMLSelectElement, i: number) {
    const sig = select.value;
    changeAtOnce(
      select,
      () => wormholes[i].sig_id ?? "",
      () => commands.claimSignature(mapId, line.id, wormholes[i].system, sig || null),
      onError,
    );
  }

  // The pair's size set by hand (#256): `null` clears it.
  function setSize(value: Size | null) {
    return commands.setConnectionSize(mapId, line.id, value);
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
    <!-- Focus lands here when the panel is opened from its row (rule 34). -->
    <h2 tabindex="-1">{nameOf(line.a)} ↔ {nameOf(line.b)}</h2>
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
    <!-- Each end edits in place (rule 1): the sig applies at once, the
         type commits on its own. -->
    <section class="end">
      <!-- Following it walks the chain on: X's panel, with focus on this
           connection's row there (rule 34). -->
      <h3>
        <button type="button" class="link" onclick={() => onSelectSystem(w.system)}>
          In {nameOf(w.system)}
        </button>
      </h3>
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
            <select value={w.sig_id ?? ""} onchange={(e) => claim(e.currentTarget, i)}>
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
        <!-- An inferred type (#259) is the placeholder: typing overrides it. -->
        <div class="type">
          <EditableField
            label="Type"
            value={w.hole_type}
            maxlength={8}
            placeholder={w.inferred_hole_type ?? ""}
            onCommit={(code) => setHoleType(w, code)}
            bind:this={typeFields[i]}
          />
        </div>
      </div>
      <!-- A pick is the ordinary hole type edit, on the clicked end alone,
           and replaces any typed text (rule 8). -->
      <PossibleTypes
        possible={w.possible_hole_types ?? []}
        label="Possible hole types in {nameOf(w.system)}"
        onPick={(code) => typeFields[i]?.replace(code)}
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
    </section>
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
        {onError}
      />
    </div>
    {#if line.overridden_size !== null}
      <FieldWarning
        text={overriddenText("Size", line.overridden_size, line.size)}
        clear={line.overridden_size}
        onClear={() => run(() => setSize(null))}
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

  <div class="first-seen">
    <EditableField
      label="First seen"
      type="datetime-local"
      value={toLocalInput(line.first_seen)}
      onCommit={(text) => commands.setFirstSeen(mapId, line.id, firstSeenAt(text))}
      bind:this={firstSeenField}
    />
  </div>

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

  /* "In X" reads as the heading it is. */
  h3 button {
    font: inherit;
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

  .type {
    width: 6.5rem;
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

  .facts {
    margin: 0.3rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .size {
    justify-self: start;
  }

  .first-seen {
    justify-self: start;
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
