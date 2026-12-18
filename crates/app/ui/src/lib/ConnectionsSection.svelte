<script lang="ts">
  // The System panel's Connections section (spec #316 §15.5): every
  // connection at the system, folded away or not, one button per row. It is
  // how a keyboard user reaches a connection, as lines stay out of Tab
  // order (ADR 0016 rule 33).
  import type { ConnectionLine } from "./bindings";
  import { clock } from "./clock.svelte";
  import { connectionRows, type ConnectionRow } from "./connectionRows";
  import type { Outline } from "./flow";
  import LineLabelText from "./LineLabelText.svelte";

  let {
    system,
    connections,
    nameOf,
    onOpen,
    onOutline,
  }: {
    system: number;
    connections: ConnectionLine[];
    nameOf: (systemId: number) => string;
    /** Opens the connection's panel, moving focus to its heading (rule 34). */
    onOpen: (connectionId: string) => void;
    onOutline: (outline: Outline | null) => void;
  } = $props();

  const rows = $derived(connectionRows(system, connections, nameOf, clock.now));

  const outline = (row: ConnectionRow) => onOutline({ connection: row.id, system: row.far });
</script>

{#if rows.length > 0}
  <section aria-label="Connections">
    <h3>Connections ({rows.length})</h3>
    <ul>
      {#each rows as row (row.id)}
        <li>
          <!-- Closing the connection's panel brings focus back here, found by
               `data-connection` (rule 34). -->
          <button
            data-connection={row.id}
            class:collapsed={row.collapsed}
            class:imported={row.imported}
            onclick={() => onOpen(row.id)}
            onmouseenter={() => outline(row)}
            onmouseleave={() => onOutline(null)}
            onfocus={() => outline(row)}
            onblur={() => onOutline(null)}
          >
            <span class="far">{row.name}</span>
            {#if row.which !== null}<span class="which">{row.which}</span>{/if}
            {#if row.label !== null}<span class="label"><LineLabelText label={row.label} /></span>{/if}
            {#if row.imported}<span class="visually-hidden">, EVE-Scout</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }

  ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    border-bottom: 1px solid var(--border);
  }

  /* A row reads as a line on the map, not a boxed button. */
  button {
    display: flex;
    align-items: baseline;
    gap: 0.4rem;
    width: 100%;
    padding: 0.25rem 0.2rem;
    border: none;
    border-radius: 4px;
    background: none;
    color: inherit;
    font-size: 0.9rem;
    text-align: left;
  }

  button:hover {
    background: var(--bg);
  }

  .far {
    font-weight: 600;
  }

  .which {
    font-family: ui-monospace, monospace;
    color: var(--muted);
  }

  .label {
    margin-left: auto;
    color: var(--muted);
    font-size: 0.85rem;
    white-space: nowrap;
  }

  /* Drawn as its line is: an import in EVE-Scout's blue, a collapsed one
     dimmed and dashed. */
  .imported .far {
    color: var(--es);
  }

  .collapsed {
    opacity: 0.55;
  }

  .collapsed .far {
    text-decoration: line-through dashed;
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
