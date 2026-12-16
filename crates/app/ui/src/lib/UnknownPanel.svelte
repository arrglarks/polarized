<script lang="ts">
  // The unknown-system panel (#102, #103, spec #100 §3.4): what was seen on
  // the wormhole signature before anyone jumped through it, set with the
  // same controls as a connection's "Seen in game". Opening it doesn't
  // change the selected system, so pastes still go to the system the
  // signature is in.
  import {
    commands,
    type EolStage,
    type MapId,
    type MassState,
    type Size,
    type UnknownSystem,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import LeadsToSearch from "./LeadsToSearch.svelte";
  import { dropdown } from "./unknown";
  import {
    NO_TYPE_FITS,
    SIZES,
    connectionLabel,
    eolStageText,
    lifeState,
    overriddenText,
  } from "./wormhole";

  let {
    mapId,
    unknown,
    classes,
    systemName,
    onSelectSystem,
    onClose,
    onError,
  }: {
    mapId: MapId;
    unknown: UnknownSystem;
    /** The classes that can be set by hand, from the view (`MapView.classes`). */
    classes: string[];
    systemName: string;
    onSelectSystem: () => void;
    onClose: () => void;
    onError: (e: unknown) => void;
  } = $props();

  // The panel is keyed by unknown system, so the draft starts from it once.
  // svelte-ignore state_referenced_locally
  let holeType = $state(unknown.hole_type ?? "");

  const life = $derived(lifeState(unknown, clock.now));
  const status = $derived(connectionLabel(unknown, clock.now));
  const when = (ms: number) => new Date(ms).toLocaleString();

  async function run(edit: () => Promise<unknown>) {
    try {
      await edit();
    } catch (e) {
      onError(e);
    }
  }

  function saveHoleType(event: SubmitEvent) {
    event.preventDefault();
    run(() =>
      commands.setSignatureHole(mapId, unknown.system, unknown.sig_id, holeType),
    );
  }

  // The possible hole types (#257): the first few as chips, the rest
  // behind "+N more".
  const SHOWN = 6;
  let expanded = $state(false);
  const possible = $derived(unknown.possible_hole_types ?? []);
  const chips = $derived(expanded ? possible : possible.slice(0, SHOWN));

  // An inferred class or size (#258) is its dropdown's default option.
  const classPick = $derived(dropdown(unknown.class, unknown.class_inferred));
  const sizePick = $derived(dropdown(unknown.size, unknown.size_inferred));

  // A pick is the ordinary hole type edit, exactly as typing it.
  function pick(code: string) {
    holeType = code;
    run(() =>
      commands.setSignatureHole(mapId, unknown.system, unknown.sig_id, code),
    );
  }

  // The class set by hand (#171): "" is "not known", which clears it.
  function setClass(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    run(() =>
      commands.setSignatureClass(mapId, unknown.system, unknown.sig_id, value || null),
    );
  }

  // The size set by hand (#256): "" is "not known", which clears it. On a
  // K162 it is the far end's size.
  function setSize(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    run(() =>
      commands.setSignatureSize(
        mapId,
        unknown.system,
        unknown.sig_id,
        (value || null) as Size | null,
      ),
    );
  }

  function reportEol(stage: EolStage) {
    run(() =>
      commands.reportSignatureEol(mapId, unknown.system, unknown.sig_id, stage),
    );
  }

  function reportMass(mass: MassState) {
    run(() =>
      commands.reportSignatureMass(mapId, unknown.system, unknown.sig_id, mass),
    );
  }
</script>

<aside aria-label="Unknown system through {unknown.sig_id}">
  <header>
    <h2>Unknown system</h2>
    <button class="close" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="via">
    Through <code>{unknown.sig_id}</code> in
    <button class="link" onclick={onSelectSystem}>{systemName}</button>
  </p>

  {#if life !== "unknown"}
    <p class="status life-{life}" role="status">{status}</p>
  {/if}

  <form class="hole" onsubmit={saveHoleType}>
    <label>
      Hole type
      <!-- An inferred type (#258) is the placeholder: typing overrides it. -->
      <input
        bind:value={holeType}
        maxlength="8"
        placeholder={unknown.inferred_hole_type ?? ""}
        class:inferred={unknown.inferred_hole_type !== null}
      />
    </label>
    <button type="submit">Save</button>
  </form>

  {#if possible.length > 0}
    <div class="chips" aria-label="Possible hole types">
      <span class="muted">{possible.length} possible:</span>
      {#each chips as p (p.code)}
        <button
          type="button"
          class="chip"
          class:static={p.is_static}
          title={p.is_static ? `${p.code}, static` : p.code}
          onclick={() => pick(p.code)}
        >
          {#if p.is_static}★{/if}{p.code}
        </button>
      {/each}
      {#if !expanded && possible.length > SHOWN}
        <button type="button" class="more" onclick={() => (expanded = true)}>
          +{possible.length - SHOWN} more
        </button>
      {/if}
    </div>
  {/if}

  <!-- A warning (#261) never blocks an edit: it sits under its field. -->
  {#if unknown.no_type_fits}
    <p class="warn" role="alert">⚠ {NO_TYPE_FITS}</p>
  {/if}

  <!-- While the hole type gives a class or size, that one counts: shown,
       and not set here. An inferred one is the default option, in italic. -->
  <div class="class-size">
    <label>
      Class
      <select
        value={classPick.value}
        disabled={unknown.class_from_hole_type}
        class:inferred={classPick.inferredDefault}
        onchange={setClass}
      >
        <option value="" class:inferred={classPick.inferredDefault}>{classPick.defaultLabel}</option>
        {#each classes as c (c)}
          <option value={c}>{c}</option>
        {/each}
      </select>
    </label>
    <label>
      Size
      <select
        value={sizePick.value}
        disabled={unknown.size_from_hole_type}
        class:inferred={sizePick.inferredDefault}
        onchange={setSize}
      >
        <option value="" class:inferred={sizePick.inferredDefault}>{sizePick.defaultLabel}</option>
        {#each SIZES as s (s)}
          <option value={s}>{s}</option>
        {/each}
      </select>
    </label>
  </div>
  {#if unknown.overridden_class !== null}
    {@const handSet = unknown.overridden_class}
    <p class="warn" role="alert">
      ⚠ {overriddenText("Class", handSet, unknown.class)}
      <button
        type="button"
        class="link"
        onclick={() =>
          run(() => commands.setSignatureClass(mapId, unknown.system, unknown.sig_id, null))}
      >
        Clear {handSet}
      </button>
    </p>
  {/if}
  {#if unknown.overridden_size !== null}
    {@const handSet = unknown.overridden_size}
    <p class="warn" role="alert">
      ⚠ {overriddenText("Size", handSet, unknown.size)}
      <button
        type="button"
        class="link"
        onclick={() =>
          run(() => commands.setSignatureSize(mapId, unknown.system, unknown.sig_id, null))}
      >
        Clear {handSet}
      </button>
    </p>
  {/if}

  <dl>
    <dt>First seen</dt>
    <dd>{when(unknown.first_seen)}</dd>
    <dt>EOL</dt>
    <dd>
      {unknown.reported.eol === null
        ? "not reported"
        : `${eolStageText(unknown.reported.eol.stage)} reported ${when(unknown.reported.eol.at)}`}
    </dd>
    <dt>Mass</dt>
    <dd>
      {unknown.reported.mass === null
        ? "not reported"
        : `${unknown.reported.mass.mass.toLowerCase()}, reported ${when(unknown.reported.mass.at)}`}
    </dd>
  </dl>

  <section>
    <h3>Leads to</h3>
    <LeadsToSearch {mapId} system={unknown.system} sigId={unknown.sig_id} {run} />
  </section>

  <section>
    <h3>Seen in game</h3>
    <div class="actions">
      <button onclick={() => reportEol("Eol4h")}>EOL 4h</button>
      <button onclick={() => reportEol("Eol1h")}>EOL 1h</button>
      {#if unknown.reported.eol !== null}
        <button
          onclick={() =>
            run(() =>
              commands.clearSignatureEol(mapId, unknown.system, unknown.sig_id),
            )}
        >
          Undo EOL
        </button>
      {/if}
      <button onclick={() => reportMass("Reduced")}>Mass reduced</button>
      <button onclick={() => reportMass("Critical")}>Mass critical</button>
    </div>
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
    font-size: 1.15rem;
    font-style: italic;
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

  .via {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  code {
    font-weight: 700;
    color: var(--text);
  }

  .link {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }

  .status {
    margin: 0;
    font-weight: 600;
    color: var(--life-colour, currentColor);
  }

  .hole {
    display: flex;
    align-items: end;
    gap: 0.4rem;
  }

  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.85rem;
  }

  .class-size {
    display: flex;
    gap: 0.6rem;
  }

  /* A warning (#261), in the danger colour under its field. */
  .warn {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    font-size: 0.85rem;
  }

  .muted {
    color: var(--muted);
  }

  .chip {
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .chip.static {
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 700;
  }

  .more {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    font-size: 0.85rem;
    cursor: pointer;
  }

  select {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    font: inherit;
  }

  select.inferred,
  option.inferred {
    font-style: italic;
  }

  /* Only the inferred default is italic, not the values to pick. */
  select.inferred option:not(.inferred) {
    font-style: normal;
  }

  input.inferred::placeholder {
    font-style: italic;
    color: var(--muted);
  }

  input {
    width: 5.5rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.25rem 0.75rem;
    margin: 0;
    font-size: 0.9rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
