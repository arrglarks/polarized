<script lang="ts">
  // The selected system's signatures: the offer to remove the ones a scan
  // didn't contain, and adding, editing and removing them by hand.
  import {
    commands,
    type MapId,
    type ScanGroup,
    type SignatureGroup,
    type SignatureLine,
    type SystemCard,
  } from "./bindings";
  import { offerText } from "./paste";
  // PROTOTYPE (#67): every removal goes through the cascade preview.
  import { leadsTo, proto, requestRemoval, where } from "../prototype/cascade/state.svelte";
  import InlineA from "../prototype/cascade/InlineA.svelte";
  import OfferA from "../prototype/cascade/OfferA.svelte";

  let {
    mapId,
    card,
    run,
  }: {
    mapId: MapId;
    card: SystemCard;
    run: (edit: () => Promise<unknown>) => Promise<void>;
  } = $props();

  const GROUPS: SignatureGroup[] = [
    "Unknown",
    "Wormhole",
    "Data",
    "Relic",
    "Gas",
    "Combat",
    "Ore",
  ];

  /** The row being edited, or `"new"` for the add form. */
  let editing = $state<string | null>(null);
  let sigId = $state("");
  let scanGroup = $state<ScanGroup>("Signature");
  let group = $state<SignatureGroup>("Unknown");
  let name = $state("");

  function startAdd() {
    editing = "new";
    sigId = "";
    scanGroup = "Signature";
    group = "Unknown";
    name = "";
  }

  function startEdit(sig: SignatureLine) {
    editing = sig.sig_id;
    sigId = sig.sig_id;
    scanGroup = sig.scan_group;
    group = sig.group;
    name = sig.name ?? "";
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    await run(() =>
      commands.setSignature(mapId, card.id, sigId, scanGroup, group, name),
    );
    editing = null;
  }

  function remove(ids: string[], from: "hand" | "paste" = "hand") {
    run(() => requestRemoval(mapId, card.id, ids, from));
  }
</script>

<section aria-label="Signatures">
  <header>
    <h3>Signatures ({card.signatures.length})</h3>
    <button onclick={startAdd} disabled={editing === "new"}>Add</button>
  </header>

  {#if proto.variant === "A" && proto.pending && proto.pending.systemId === card.id}
    <InlineA pending={proto.pending} />
  {/if}
  {#if proto.variant === "A" && proto.after}
    <p class="after" role="status">
      {proto.after}. Changed your mind? Jump into a system again to bring it
      back, or add the signature by hand.
      <button onclick={() => (proto.after = null)} aria-label="Dismiss">×</button>
    </p>
  {/if}

  {#if card.offered_for_removal.length > 0 && proto.variant === "A"}
    <OfferA {mapId} {card} />
  {:else if card.offered_for_removal.length > 0}
    <div class="offer" role="alert">
      <p>{offerText(card.offered_for_removal.length)}</p>
      <p class="ids">{card.offered_for_removal.join(", ")}</p>
      <button class="primary" onclick={() => remove(card.offered_for_removal, "paste")}>
        Remove
      </button>
    </div>
  {/if}

  {#snippet form()}
    <form onsubmit={save}>
      {#if editing === "new"}
        <input
          bind:value={sigId}
          placeholder="ABC-123"
          aria-label="Sig ID"
          maxlength="7"
          required
        />
      {/if}
      <select bind:value={scanGroup} aria-label="Scan group">
        <option value="Signature">Signature</option>
        <option value="Anomaly">Anomaly</option>
      </select>
      <select bind:value={group} aria-label="Group">
        {#each GROUPS as g (g)}<option value={g}>{g}</option>{/each}
      </select>
      <input bind:value={name} placeholder="Name" aria-label="Name" />
      <div class="buttons">
        <button type="submit" class="primary">Save</button>
        <button type="button" onclick={() => (editing = null)}>Cancel</button>
      </div>
    </form>
  {/snippet}

  {#if editing === "new"}
    {@render form()}
  {/if}

  {#if card.signatures.length === 0 && editing !== "new"}
    <p class="hint">Copy the probe scanner's results and press Ctrl+V.</p>
  {/if}

  <ul>
    {#each card.signatures as sig (sig.sig_id)}
      {@const to = leadsTo(card.id, sig.sig_id)}
      <li
        class:missing={card.offered_for_removal.includes(sig.sig_id)}
        class:hovered={to !== null && where.hover === to.line.id}
        onmouseenter={() => (where.hover = to?.line.id ?? null)}
        onmouseleave={() => (where.hover = null)}
      >
        {#if editing === sig.sig_id}
          <strong>{sig.sig_id}</strong>
          {@render form()}
        {:else}
          <div class="row">
            <strong>{sig.sig_id}</strong>
            <span class="group">
              {sig.group === "Unknown" ? "?" : sig.group}{sig.scan_group ===
              "Anomaly"
                ? " (anomaly)"
                : ""}
            </span>
            <span class="signal">{sig.signal}%</span>
            <button onclick={() => startEdit(sig)} aria-label="Edit {sig.sig_id}">
              ✎
            </button>
            <button
              onclick={() => remove([sig.sig_id])}
              aria-label="Remove {sig.sig_id}">×</button
            >
          </div>
          {#if to}
            <div class="leads">
              {sig.name ?? "?"} → <b>{to.far?.name ?? "?"}</b>
              {#if to.far?.class}<span class="cls">{to.far.class}</span>{/if}
              {#if to.far?.label}“{to.far.label}”{/if}
              {#if to.far?.home}⌂{/if}
              {#if to.line.collapsed}<span class="cls">collapsed</span>{/if}
              {#if to.farHole.sig_id}<span class="cls">· {to.farHole.sig_id} there</span>{/if}
            </div>
          {:else if sig.name}<div class="name">{sig.name}</div>{/if}
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  section {
    display: grid;
    gap: 0.4rem;
  }

  header {
    display: flex;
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

  .after {
    margin: 0;
    padding: 0.4rem 0.6rem;
    border-radius: 6px;
    background: var(--bg);
    color: var(--muted);
    font-size: 0.85rem;
  }

  .after button {
    border: none;
    padding: 0 0.25rem;
    background: none;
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

  li.missing strong {
    text-decoration: line-through;
    color: var(--muted);
  }

  li.hovered {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  .leads {
    font-size: 0.85rem;
  }

  .leads .cls {
    color: var(--muted);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  strong {
    font-family: ui-monospace, monospace;
    white-space: nowrap;
  }

  .group {
    flex: 1;
  }

  .signal,
  .name,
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

  form {
    display: grid;
    gap: 0.3rem;
    margin: 0.3rem 0;
  }

  input,
  select {
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: inherit;
  }

  .buttons {
    display: flex;
    gap: 0.4rem;
  }
</style>
