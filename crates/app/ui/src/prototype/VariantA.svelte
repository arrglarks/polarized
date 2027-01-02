<!-- PROTOTYPE, throwaway. A: the characters are the list, and the picked
     one's login, maps and Log out… are beside it. -->
<script lang="ts">
  import type { CharacterEntry } from "../lib/bindings";
  import GroupedPanel from "../lib/GroupedPanel.svelte";
  import MenuPanel from "../lib/MenuPanel.svelte";
  import { shownGroup } from "../lib/panelGroups";
  import { unusedText } from "./health";
  import LoginButton from "./LoginButton.svelte";
  import LoginState from "./LoginState.svelte";
  import LogOut from "./LogOut.svelte";
  import MapSwitch from "./MapSwitch.svelte";
  import { type Model, shortStatus } from "./model.svelte";
  import OthersSee from "./OthersSee.svelte";
  import { params } from "./params.svelte";

  let { model, picked = $bindable() }: { model: Model; picked: string } = $props();

  function value(c: CharacterEntry) {
    const status = shortStatus(c);
    if (status.trouble || params.summary === "status") return status;
    const on = c.switches.filter((s) => s.on).length;
    const maps = on === 0 ? "no maps" : on === 1 ? "1 map" : `${on} maps`;
    return { text: `${status.text}, ${maps}`, trouble: false };
  }
  const groups = $derived(
    model.list.map((c) => ({ id: String(c.character_id), title: c.name, value: value(c) })),
  );
  const shown = $derived(groups.length > 0 ? shownGroup(groups, picked) : "");
</script>

{#snippet warnings()}
  {#each model.unused as m (m.map_id)}
    <p class="mild">{unusedText(m)}</p>
  {/each}
{/snippet}

{#snippet login()}
  <div class="login"><LoginButton {model} /></div>
{/snippet}

{#snippet contents(c: CharacterEntry)}
  <LoginState {model} character={c} />
  <section aria-label="Maps">
    <h4>Map its jumps into</h4>
    {#each model.rows(c) as row (row.mapId)}
      <div class="map" class:on={row.on}>
        <MapSwitch {model} character={c} {row} label={row.gated ? `🔒 ${row.name}` : row.name} />
        {#if row.on}<div class="sub"><OthersSee character={c} {row} /></div>{/if}
      </div>
    {/each}
  </section>
  <section aria-label="Login"><LogOut character={c} /></section>
{/snippet}

{#if groups.length === 0}
  <MenuPanel label="Characters" name="characters-panel" width="22rem">
    <h2>Characters</h2>
    <p class="muted">Log in your EVE characters so their jumps can be mapped.</p>
    {@render login()}
  </MenuPanel>
{:else if groups.length === 1 && params.single === "nolist"}
  <MenuPanel label="Characters" name="characters-panel">
    {@render warnings()}
    <h2>{model.list[0].name}</h2>
    {@render contents(model.list[0])}
    <section>{@render login()}</section>
  </MenuPanel>
{:else}
  <GroupedPanel
    label="Characters"
    name="characters-panel"
    {groups}
    picked={shown}
    onPick={(id) => (picked = id)}
    top={warnings}
    listStart={params.login === "above" ? login : undefined}
    listEnd={params.login === "below" ? login : undefined}
  >
    <!-- Hidden, not gone: a question or a login under way stays. -->
    {#each model.list as c (c.character_id)}
      <div class="character" hidden={String(c.character_id) !== shown}>{@render contents(c)}</div>
    {/each}
  </GroupedPanel>
{/if}

<style>
  .character:not([hidden]),
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }

  .character:not([hidden]) {
    gap: 0.75rem;
  }

  section {
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  h4,
  p {
    margin: 0;
    font-size: 0.9rem;
  }

  h4 {
    color: var(--muted);
    font-weight: 500;
  }

  .map {
    display: grid;
    gap: 0.2rem;
  }

  .sub {
    margin-left: 1.4rem;
  }

  .login {
    padding-top: 0.4rem;
  }

  .muted {
    color: var(--muted);
  }

  .mild {
    color: var(--eol-4h);
  }
</style>
