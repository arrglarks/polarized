<script lang="ts">
  // A connection's two wormholes, its countdown and what members saw in
  // game. Every edit names the map, and the view push brings it back.
  import {
    commands,
    type ConnectionLine,
    type EolStage,
    type MapId,
    type MassState,
    type WormholeLine,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import {
    connectionLabel,
    eolStageText,
    fromLocalInput,
    lifeState,
    lifetimeText,
    massText,
    toLocalInput,
  } from "./wormhole";
  import { lastFetch, sourceOf, variant } from "../prototype/eveScout";
  import { agoShort } from "../prototype/variants";

  let {
    mapId,
    line,
    nameOf,
    onSelectSystem,
    onClose,
    onError,
  }: {
    mapId: MapId;
    line: ConnectionLine;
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
  // PROTOTYPE (#227)
  const source = $derived(sourceOf(line));
  const entryUrl = "https://eve-scout.com/thera/";

  async function run(edit: () => Promise<unknown>) {
    try {
      await edit();
    } catch (e) {
      onError(e);
    }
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

<aside aria-label="Connection {nameOf(line.a)} to {nameOf(line.b)}">
  <header>
    <h2>{nameOf(line.a)} ↔ {nameOf(line.b)}</h2>
    <button class="close" onclick={onClose} aria-label="Close">×</button>
  </header>

  {#if source && variant === "A"}
    <p class="proto-source-banner">
      <span class="es">ES</span>
      <span>From <a href={entryUrl} target="_blank" rel="noreferrer">EVE-Scout</a>,
        scanned by its volunteer scouts · entry {source.id} · checked {agoShort(lastFetch, clock.now)}</span>
    </p>
  {/if}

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
          <input bind:value={ends[i].hole_type} maxlength="8" />
        </label>
        <button type="submit">Save</button>
      </div>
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

  {#if source && variant === "B"}
    <dl class="proto-source-row">
      <dt>Source</dt>
      <dd><a href={entryUrl} target="_blank" rel="noreferrer">EVE-Scout</a> entry {source.id}</dd>
      <dt>Checked</dt>
      <dd>{agoShort(lastFetch, clock.now)}</dd>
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
      <li>
        {eolStageText(line.reported.eol.stage)} reported
        {when(line.reported.eol.at)}{#if source?.eol_by_scout}{" "}by EVE-Scout{/if}
      </li>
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

  {#if source && variant === "C"}
    <footer class="proto-source-foot">
      <p><strong>Imported from <a href={entryUrl} target="_blank" rel="noreferrer">EVE-Scout</a></strong>
        (entry {source.id}), whose volunteers scan Thera and Turnur. Checked {agoShort(lastFetch, clock.now)}.</p>
      <p>Your edits stand until a scout changes the same thing. Once you remove it,
        the feed won't bring it back.</p>
    </footer>
  {/if}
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

  .close {
    border: none;
    font-size: 1.2rem;
    padding: 0 0.4rem;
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

  .danger {
    color: var(--danger);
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

  .link {
    border: none;
    padding: 0;
    background: none;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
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
