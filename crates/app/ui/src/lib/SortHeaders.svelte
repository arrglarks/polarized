<!--
  The column headers over the System panel's signatures, and over its
  anomalies (#798): pressing one sorts its rows. The rows lay out their icon
  and sig ID as wide as `--kind-width` and `--sig-id-width`, which
  SignaturePanel sets.
-->
<script lang="ts">
  import { directionOf, type Column, type SortOrder } from "./sortOrder.svelte";

  let {
    order,
    name,
    onSorted,
  }: {
    order: SortOrder;
    /** The last column's header. */
    name: string;
    /** Says how the rows are sorted now, such as "by Kind, descending". */
    onSorted: (how: string) => void;
  } = $props();

  const columns: { column: Column; text: string }[] = $derived([
    { column: "kind", text: "Kind" },
    { column: "id", text: "ID" },
    { column: "name", text: name },
  ]);

  function press(column: Column, text: string) {
    order.press(column);
    onSorted(`by ${text}, ${directionOf(order.current)}`);
  }
</script>

<div class="headers">
  {#each columns as { column, text } (column)}
    {@const on = order.current.column === column}
    <button
      type="button"
      class={[column, { on }]}
      aria-label="Sort by {text}{on ? `, now ${directionOf(order.current)}` : ''}"
      onclick={() => press(column, text)}
    >
      {text}<span class="arrow" aria-hidden="true">{on && order.current.descending ? "▼" : "▲"}</span>
    </button>
  {/each}
</div>

<style>
  .headers {
    display: flex;
    gap: 0 0.1rem;
    padding-right: 0.2rem;
    border-bottom: 1px solid var(--muted);
    color: var(--muted);
    font-size: 0.7rem;
  }

  button {
    flex: none;
    padding: 0.25rem 0;
    border: none;
    border-radius: 3px;
    background: none;
    text-align: left;
    white-space: nowrap;
  }

  /* Each starts where its column does in the rows, which have a padding of
     0.2rem and gaps of 0.25rem. In a font too wide for "Kind" to fit, the ID
     gives way, as it has room to spare. */
  .kind {
    min-width: calc(var(--kind-width) + 0.35rem);
  }

  .id {
    flex: 0 1 calc(var(--sig-id-width) + 0.15rem);
  }

  .name {
    width: calc(100% - var(--kind-width) - var(--sig-id-width) - 0.7rem);
  }

  button:hover,
  .on {
    color: var(--text);
  }

  .on {
    font-weight: 700;
  }

  .arrow {
    margin-left: 0.1rem;
    font-size: 0.55rem;
  }

  /* Only says that it can be pressed. */
  button:not(.on) > .arrow {
    opacity: 0.35;
  }

  /* The rows' columns are narrower than these there (SignaturePanel), and at
     their narrowest the rows take two lines, as this then may. */
  @container (max-width: 18rem) {
    .headers {
      flex-wrap: wrap;
      column-gap: 0.5rem;
    }

    .kind {
      min-width: 0;
    }

    .id {
      flex: none;
    }

    .name {
      width: auto;
    }
  }
</style>
