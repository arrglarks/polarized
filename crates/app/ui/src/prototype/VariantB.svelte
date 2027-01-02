<!-- PROTOTYPE, throwaway. B: the maps are the list, each with every
     character's switch beside it. Logins are a group of their own. -->
<script lang="ts">
  import GroupedPanel from "../lib/GroupedPanel.svelte";
  import { type PanelGroup, shownGroup } from "../lib/panelGroups";
  import { unusedText } from "./health";
  import LoginButton from "./LoginButton.svelte";
  import LoginState from "./LoginState.svelte";
  import LogOut from "./LogOut.svelte";
  import MapSwitch from "./MapSwitch.svelte";
  import { type Model, shortStatus, troubled } from "./model.svelte";
  import OthersSee from "./OthersSee.svelte";

  let { model, picked = $bindable() }: { model: Model; picked: string } = $props();

  const wrong = $derived(model.list.filter(troubled));
  const logins = $derived<PanelGroup<string>>({
    id: "logins",
    title: "Logins",
    value:
      wrong.length > 0
        ? { text: wrong.length === 1 ? `${wrong[0].name}: ${shortStatus(wrong[0]).text}` : `${wrong.length} need attention`, trouble: true, mild: wrong.every((c) => shortStatus(c).mild) }
        : { text: model.list.length === 0 ? "No characters" : `${model.list.length} logged in`, trouble: false },
  });
  const groups = $derived<PanelGroup<string>[]>([
    ...(model.list.length === 0
      ? []
      : model.mapList.map((m) => {
          const on = model.list.filter((c) => c.switches.some((s) => s.map_id === m.map_id && s.on)).length;
          return {
            id: m.map_id,
            title: m.gated ? `🔒 ${m.name}` : m.name,
            heading: `Characters on ${m.name}`,
            value: { text: on === 0 ? "Nobody on" : `${on} of ${model.list.length} on`, trouble: model.unused.includes(m), mild: true },
          };
        })),
    logins,
  ]);
  const shown = $derived(shownGroup(groups, picked));
</script>

<GroupedPanel label="Characters" name="characters-panel" {groups} picked={shown} onPick={(id) => (picked = id)}>
  {#each model.mapList as m (m.map_id)}
    <div class="group" hidden={shown !== m.map_id}>
      {#if model.unused.includes(m)}<p class="mild">{unusedText(m)}</p>{/if}
      {#each model.list as c (c.character_id)}
        {@const row = model.rows(c).find((r) => r.mapId === m.map_id)}
        {#if row}
          <div class="line">
            <MapSwitch {model} character={c} {row} label={c.name} />
            {#if row.on}<div class="sub"><OthersSee character={c} {row} /></div>{/if}
          </div>
        {/if}
      {/each}
    </div>
  {/each}
  <div class="group" hidden={shown !== "logins"}>
    {#if model.list.length === 0}
      <p class="muted">Log in your EVE characters so their jumps can be mapped.</p>
    {/if}
    {#each model.list as c (c.character_id)}
      <div class="account">
        <div><b>{c.name}</b><LoginState {model} character={c} /></div>
        <LogOut character={c} />
      </div>
    {/each}
    <LoginButton {model} />
  </div>
</GroupedPanel>

<style>
  .group:not([hidden]) {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.6rem;
  }

  .line {
    display: grid;
    gap: 0.2rem;
  }

  .sub {
    margin-left: 1.4rem;
  }

  .account {
    display: flex;
    flex-wrap: wrap;
    align-items: start;
    justify-content: space-between;
    gap: 0.5rem;
    padding-bottom: 0.6rem;
    border-bottom: 1px solid var(--border);
  }

  .account > div {
    flex: 1 1 10rem;
  }

  p {
    margin: 0;
    font-size: 0.9rem;
  }

  .muted {
    color: var(--muted);
  }

  .mild {
    color: var(--eol-4h);
  }
</style>
