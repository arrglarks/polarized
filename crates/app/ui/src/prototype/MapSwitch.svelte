<!-- PROTOTYPE, throwaway: one character's switch for one map, as a checkbox
     or a chip, with its question in its place and what came of it below. -->
<script lang="ts">
  import type { CharacterEntry } from "../lib/bindings";
  import { checkingText, checkMark, type SwitchRow } from "../lib/characters";
  import FollowUpQuestion from "../lib/FollowUpQuestion.svelte";
  import { verdictTitle } from "../lib/verdict";
  import { key, type Model } from "./model.svelte";

  let {
    model,
    character,
    row,
    label,
    chip = false,
  }: { model: Model; character: CharacterEntry; row: SwitchRow; label: string; chip?: boolean } = $props();

  const id = $derived(character.character_id);
  const k = $derived(key(id, row.mapId));
  const question = $derived(model.questions[k]);
  const pending = $derived(model.pending[k]);
  const working = $derived(pending?.kind === "checking" || pending?.kind === "browser");
  let asker = $state<{ open(): void }>();
  $effect(() => {
    if (asker) model.askers[k] = asker;
  });
</script>

<FollowUpQuestion
  bind:this={asker}
  message={question?.message ?? ""}
  detail={question?.detail}
  verb={question?.verb ?? ""}
  busyVerb={question?.busyVerb}
  danger={question?.danger ?? false}
  onConfirm={() => model.confirm(id, row)}
  onAnswered={() => model.answered(id, row)}
>
  {#snippet control()}
    {#if chip}
      <button
        class="map-chip"
        aria-pressed={row.on}
        aria-disabled={working}
        title={row.check ? verdictTitle(row.check) : undefined}
        onclick={() => !working && model.setSwitch(id, row, !row.on)}
      >
        {#if row.gated}🔒{/if}
        {label}{#if row.check && row.check !== "Passes"}&nbsp;<span class="trouble">{checkMark(row.check)}</span>{/if}
      </button>
    {:else}
      <label>
        <input
          type="checkbox"
          checked={row.on}
          aria-disabled={working}
          onchange={(e) => {
            const on = e.currentTarget.checked;
            e.currentTarget.checked = row.on;
            if (!working) void model.setSwitch(id, row, on);
          }}
        />
        {label}
        {#if row.check}
          <b class:trouble={row.check !== "Passes"} title={verdictTitle(row.check)}>{checkMark(row.check)}</b>
        {/if}
      </label>
    {/if}
  {/snippet}
</FollowUpQuestion>
{#if pending?.kind === "checking"}
  <p class="muted" role="status">{checkingText(character.name)}</p>
{:else if pending?.kind === "browser"}
  <p class="muted" role="status">{model.login.hint} <button onclick={model.cancelLogin}>Cancel</button></p>
{:else if pending?.kind === "failure"}
  <p class="trouble" role="alert">{pending.text}</p>
{/if}

<style>
  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  p {
    flex-basis: 100%;
    margin: 0;
    font-size: 0.9rem;
  }

  .muted {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }

  .map-chip {
    padding: 0.15rem 0.65rem;
    border-radius: 999px;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .map-chip[aria-pressed="true"] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, var(--surface));
    color: var(--text);
  }
</style>
