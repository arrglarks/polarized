<!-- PROTOTYPE, throwaway: a character's status, jump source and new login. -->
<script lang="ts">
  import type { CharacterEntry } from "../lib/bindings";
  import { gatingLoginText, statusText } from "../lib/characters";
  import { clock } from "../lib/clock.svelte";
  import { jumpSourceText } from "../lib/eveLogs";
  import { characterHealth } from "./health";
  import { type Model, troubled } from "./model.svelte";
  let { model, character, source = true }: { model: Model; character: CharacterEntry; source?: boolean } = $props();
  const from = $derived(source && character.jump_source ? jumpSourceText(character.jump_source) : null);
  const health = $derived(characterHealth(character, clock.now));
  const loginNeeded = $derived(gatingLoginText(character));
</script>

<div class="state">
  {#if character.status.kind === "EsiError"}
    <p class:trouble={health.level === "failed"} class:mild={health.level === "trouble"}>{health.text}</p>
    <p class="muted small">{statusText(character.status, clock.now).replace("EVE servers unreachable, retrying", "Trying again")}</p>
  {:else if character.status.kind === "TokenExpired"}
    <p class:trouble={health.level === "failed"} class:mild={health.level === "trouble"}>{statusText(character.status, clock.now)}</p>
  {:else}
    <p>{statusText(character.status, clock.now)}</p>
  {/if}
  {#if from}
    <p class="muted">{from.text}</p>
    {#if from.reason}<p class="muted small">{from.reason}</p>{/if}
  {/if}
  {#if model.renewing.includes(character.character_id)}
    <div class="row">
      <p class="muted" role="status">{model.login.hint}</p>
      <button onclick={model.cancelLogin}>Cancel</button>
    </div>
  {:else if troubled(character) && character.status.kind !== "EsiError"}
    <div class="row">
      {#if loginNeeded}<p class="mild" role="alert">{loginNeeded}</p>{/if}
      <button onclick={() => model.renew(character.character_id)}>Log in again</button>
    </div>
  {/if}
</div>

<style>
  .state {
    display: grid;
    gap: 0.2rem;
    font-size: 0.9rem;
  }

  p {
    margin: 0;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .muted {
    color: var(--muted);
  }

  .small {
    font-size: 0.85rem;
  }

  .trouble {
    color: var(--danger);
  }

  .mild {
    color: var(--eol-4h);
  }
</style>
