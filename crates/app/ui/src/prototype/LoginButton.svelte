<!-- PROTOTYPE, throwaway: "Log in a character", its progress and Cancel. -->
<script lang="ts">
  import type { Model } from "./model.svelte";
  let { model }: { model: Model } = $props();
</script>

<div class="login">
  <button onclick={model.logInNew} disabled={model.phase !== null}>{model.login.button}</button>
  {#if model.phase !== null}
    <button onclick={model.cancelLogin}>Cancel</button>
    <p role="status">{model.login.hint}</p>
  {/if}
</div>

<style>
  .login {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  button:first-child {
    flex: 1 1 auto;
  }

  p {
    flex-basis: 100%;
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }
</style>
