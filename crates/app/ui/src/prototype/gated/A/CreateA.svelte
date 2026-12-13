<script lang="ts">
  // PROTOTYPE (#181) A: today's create dialog, with "who can join" added.
  import Dialog from "../Dialog.svelte";
  import PolicyPicker from "../PolicyPicker.svelte";
  import { ANONYMITY_WARNING, createMap, say, type Policy } from "../state.svelte";

  let { onClose }: { onClose: () => void } = $props();
  let name = $state("");
  let gated = $state(false);
  let policy = $state<Policy>([]);

  const ok = $derived(name.trim() !== "" && (!gated || policy.length > 0));

  function submit(e: Event) {
    e.preventDefault();
    if (!ok) return;
    const id = createMap(name.trim(), gated ? policy : null);
    if (gated) say(id, `Switch on a character for ${name.trim()} in Characters to start syncing.`, "warn");
    onClose();
  }
</script>

<Dialog title="Create a map" {onClose}>
  <form onsubmit={submit}>
    <label class="field">
      Name
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={name} autofocus />
    </label>
    <fieldset>
      <legend>Who can join</legend>
      <label><input type="radio" bind:group={gated} value={false} /> Anyone with an invite</label>
      <label>
        <input type="radio" bind:group={gated} value={true} /> Only characters in these corps and alliances
      </label>
    </fieldset>
    {#if gated}
      <div class="indent">
        <PolicyPicker bind:policy />
        <p class="help">This is fixed for the map's life. To change it later, you move to a new map.</p>
        <p class="warning">{ANONYMITY_WARNING}</p>
      </div>
    {/if}
    <div class="actions">
      <button type="button" onclick={onClose}>Cancel</button>
      <button type="submit" class="primary" disabled={!ok}>Create</button>
    </div>
  </form>
</Dialog>

<style>
  fieldset {
    display: grid;
    gap: 0.3rem;
    margin: 0 0 0.5rem;
    padding: 0;
    border: none;
  }
  legend {
    margin-bottom: 0.3rem;
  }
  .indent {
    margin-left: 1.5rem;
  }
</style>
