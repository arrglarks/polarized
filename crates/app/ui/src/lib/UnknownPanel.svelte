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
  import { markHandled } from "./shortcuts";
  import { closesPanel, commitAll } from "./sidePanel";
  import FieldWarning from "./FieldWarning.svelte";
  import LeadsToSearch from "./LeadsToSearch.svelte";
  import PossibleTypes from "./PossibleTypes.svelte";
  import ValueSelect from "./ValueSelect.svelte";
  import {
    NO_TYPE_FITS,
    connectionLabel,
    eolStageText,
    lifeState,
    overriddenText,
  } from "./wormhole";

  let {
    mapId,
    unknown,
    classes,
    sizes,
    systemName,
    onSelectSystem,
    onClose,
    onError,
  }: {
    mapId: MapId;
    unknown: UnknownSystem;
    /** The classes that can be set by hand, from the view (`MapView.classes`). */
    classes: string[];
    /** The sizes that can be set by hand, from the view (`MapView.sizes`). */
    sizes: Size[];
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

  function saveHoleType(event: SubmitEvent) {
    event.preventDefault();
    run(() =>
      commands.setSignatureHole(mapId, unknown.system, unknown.sig_id, holeType),
    );
  }

  // A pick is the ordinary hole type edit, exactly as typing it.
  function pick(code: string) {
    holeType = code;
    run(() =>
      commands.setSignatureHole(mapId, unknown.system, unknown.sig_id, code),
    );
  }

  // The class set by hand (#171): `null` clears it.
  function setClass(value: string | null) {
    run(() => commands.setSignatureClass(mapId, unknown.system, unknown.sig_id, value));
  }

  // The size set by hand (#256): `null` clears it. On a K162 it is the far
  // end's size.
  function setSize(value: Size | null) {
    run(() => commands.setSignatureSize(mapId, unknown.system, unknown.sig_id, value));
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

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside aria-label="Unknown system through {unknown.sig_id}" onkeydown={keydown}>
  <header>
    <h2>Unknown system</h2>
    <button class="icon" onclick={onClose} aria-label="Close">×</button>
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

  <PossibleTypes
    possible={unknown.possible_hole_types ?? []}
    label="Possible hole types"
    onPick={pick}
  />

  <!-- A warning (#261) never blocks an edit: it sits under its field. -->
  {#if unknown.no_type_fits}
    <FieldWarning text={NO_TYPE_FITS} />
  {/if}

  <!-- While the hole type gives a class or size, that one counts: shown,
       and not set here. An inferred one is the default option, in italic. -->
  <div class="class-size">
    <ValueSelect
      label="Class"
      value={unknown.class}
      inferred={unknown.class_inferred}
      given={unknown.class_given}
      options={classes}
      onChange={setClass}
    />
    <ValueSelect
      label="Size"
      value={unknown.size}
      inferred={unknown.size_inferred}
      given={unknown.size_given}
      options={sizes}
      onChange={setSize}
    />
  </div>
  {#if unknown.overridden_class !== null}
    <FieldWarning
      text={overriddenText("Class", unknown.overridden_class, unknown.class)}
      clear={unknown.overridden_class}
      onClear={() => setClass(null)}
    />
  {/if}
  {#if unknown.overridden_size !== null}
    <FieldWarning
      text={overriddenText("Size", unknown.overridden_size, unknown.size)}
      clear={unknown.overridden_size}
      onClear={() => setSize(null)}
    />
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

  .via {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  code {
    font-weight: 700;
    color: var(--text);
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
