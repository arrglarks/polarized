<script lang="ts">
  import { onMount } from "svelte";
  import { commands, events, type CharacterId, type Characters } from "./bindings";
  import { needsAttention, statusText } from "./characters";
  import { subscribe } from "./topic";

  let { onError }: { onError: (e: unknown) => void } = $props();

  let characters = $state.raw<Characters | null>(null);
  let open = $state(false);
  let loggingIn = $state(false);
  let now = $state(Date.now());

  const list = $derived(characters?.characters ?? []);
  const trouble = $derived(list.some((c) => needsAttention(c.status)));

  onMount(() => {
    const stop = subscribe(
      events.characters,
      commands.getCharacters,
      (v) => (characters = v),
      onError,
    );
    // Retry countdowns are worked out here, so time alone never needs a push.
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => {
      stop();
      clearInterval(tick);
    };
  });

  async function login() {
    loggingIn = true;
    try {
      await commands.loginCharacter();
    } catch (e) {
      onError(e);
    } finally {
      loggingIn = false;
    }
  }

  async function logout(id: CharacterId) {
    try {
      await commands.logoutCharacter(id);
    } catch (e) {
      onError(e);
    }
  }
</script>

<div class="menu">
  <button
    onclick={() => (open = !open)}
    aria-expanded={open}
    class:trouble
    title={trouble ? "A character needs attention" : "Characters"}
  >
    Characters ({list.length}){#if trouble}<span class="badge" aria-label="needs attention">!</span>{/if}
  </button>
  {#if open}
    <div class="panel">
      {#if list.length === 0}
        <p class="muted">
          Log in your EVE characters so their jumps can be mapped.
        </p>
      {:else}
        <ul>
          {#each list as character (character.character_id)}
            <li>
              <span class="name">{character.name}</span>
              <span class="status" class:trouble={needsAttention(character.status)}>
                {statusText(character.status, now)}
              </span>
              <button onclick={() => logout(character.character_id)}>Log out</button>
            </li>
          {/each}
        </ul>
      {/if}
      <button class="primary" onclick={login} disabled={loggingIn}>
        {loggingIn ? "Waiting for the browser…" : "Log in a character"}
      </button>
      {#if loggingIn}
        <p class="muted">
          Finish the login in your browser. Starting another login cancels this
          one.
        </p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .menu {
    position: relative;
  }

  .panel {
    position: absolute;
    right: 0;
    top: calc(100% + 0.25rem);
    z-index: 10;
    display: grid;
    gap: 0.5rem;
    width: min(26rem, calc(100vw - 2rem));
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  ul {
    display: grid;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    column-gap: 0.5rem;
  }

  .name {
    font-weight: 600;
  }

  .status {
    grid-column: 1;
    color: var(--muted);
    font-size: 0.9rem;
  }

  li button {
    grid-column: 2;
    grid-row: 1 / span 2;
  }

  .trouble {
    color: var(--danger);
  }

  button.trouble {
    border-color: var(--danger);
  }

  .badge {
    margin-left: 0.35rem;
    font-weight: 700;
  }

  .muted {
    margin: 0;
    color: var(--muted);
  }
</style>
