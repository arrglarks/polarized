<script lang="ts">
  // PROTOTYPE (#67) variant B: a dialog over the map (which shows the
  // subtree highlighted behind it). One row per signature, each with what
  // it takes; the user can untick any of them. An empty subtree never gets
  // here: it is removed at once, with undo.
  import { invoke } from "@tauri-apps/api/core";
  import type { Preview } from "./mock";
  import { cancel, confirm, plural, proto, type Pending } from "./state.svelte";
  import Consequences from "./Consequences.svelte";

  let { pending }: { pending: Pending } = $props();

  let dialog: HTMLDialogElement;
  $effect(() => {
    dialog.showModal();
  });

  let each = $state<Record<string, Preview>>({});
  // svelte-ignore state_referenced_locally
  let ticked = $state<Record<string, boolean>>(
    Object.fromEntries(pending.sigIds.map((id) => [id, true])),
  );
  $effect(() => {
    Promise.all(
      pending.sigIds.map((id) =>
        invoke<Preview>("prototype_preview", { systemId: pending.systemId, sigIds: [id] }),
      ),
    ).then((ps) => (each = Object.fromEntries(pending.sigIds.map((id, i) => [id, ps[i]]))));
  });

  const chosen = $derived(pending.sigIds.filter((id) => ticked[id]));

  // The map highlight follows the ticks.
  $effect(() => {
    const ids = chosen;
    invoke<Preview>("prototype_preview", { systemId: pending.systemId, sigIds: ids }).then(
      (p) => {
        if (proto.pending) proto.pending.preview = p;
      },
    );
  });

  const p = $derived(pending.preview);
  const single = $derived(pending.sigIds.length === 1);
  const title = $derived(
    single
      ? `Remove ${pending.sigIds[0]} and what lies beyond it?`
      : `Remove ${plural(pending.sigIds.length, "signature")} missing from the scan?`,
  );
</script>

<dialog bind:this={dialog} onclose={cancel} aria-labelledby="cascade-title">
  <form
    onsubmit={(e) => {
      e.preventDefault();
      confirm(chosen);
    }}
  >
    <h2 id="cascade-title">{title}</h2>

    {#if single}
      <p>
        It's the wormhole to {p.roots[0]?.far}. Everything only reachable
        through it goes too, highlighted on the map:
      </p>
      <Consequences preview={p} />
    {:else}
      <ul class="rows">
        {#each pending.sigIds as id (id)}
          {@const one = each[id]}
          <li>
            <label>
              <input type="checkbox" bind:checked={ticked[id]} />
              <strong>{id}</strong>
              {#if one && one.roots.length > 0}
                <span>wormhole to {one.roots[0].far}</span>
                {#if one.systems.length > 0}
                  <span class="badge"
                    >+{plural(one.systems.length, "system")}</span
                  >
                {:else}
                  <span class="muted">connection only</span>
                {/if}
              {:else}
                <span class="muted">no connection</span>
              {/if}
            </label>
          </li>
        {/each}
      </ul>
      {#if p.systems.length > 0}
        <h3>Ticked, this also takes</h3>
        <Consequences preview={p} compact />
      {/if}
    {/if}

    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="danger" disabled={chosen.length === 0}>
        {p.systems.length === 0
          ? `Remove ${plural(chosen.length, "signature")}`
          : `Remove ${plural(p.systems.length, "system")}`}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    padding: 1.25rem;
    width: min(30rem, calc(100vw - 2rem));
    margin: 4rem auto auto 2rem;
  }
  /* Light backdrop: the highlighted subtree must show through. */
  dialog::backdrop {
    background: rgb(0 0 0 / 0.08);
  }
  h2 {
    margin: 0 0 0.75rem;
    font-size: 1.1rem;
  }
  h3 {
    margin: 0.75rem 0 0.25rem;
    font-size: 0.9rem;
  }
  p {
    margin: 0 0 0.4rem;
  }
  .rows {
    display: grid;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  strong {
    font-family: ui-monospace, monospace;
  }
  .muted {
    color: var(--muted);
  }
  .badge {
    padding: 0 0.35rem;
    border-radius: 4px;
    background: var(--danger);
    color: var(--surface);
    font-size: 0.8rem;
  }
  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
