<script lang="ts">
  // PROTOTYPE, throwaway. Three Characters menus in the real top bar, by
  // `?variant=` (#803). The box at the bottom left has the states to try and
  // the choices that are still open. Logging in "in the browser" takes 4.5 s.
  import type { MapEntry } from "../lib/bindings";
  import MapSwitcher from "../lib/MapSwitcher.svelte";
  import NetworkMenu from "../lib/NetworkMenu.svelte";
  import SettingsMenu from "../lib/SettingsMenu.svelte";
  import CurrentMenu from "../lib/CharactersMenu.svelte";
  import { applyTextSize } from "../lib/textSize";
  import CharactersIcon from "./CharactersIcon.svelte";
  import CharactersPrototype from "./CharactersPrototype.svelte";
  import { pick, SCENARIOS, settings } from "./fakeRust";
  import { OPTIONS, params, setParam, stepVariant, VARIANTS } from "./params.svelte";

  const ignore = () => {};
  const name = $derived(VARIANTS.find((v) => v.key === params.variant)!.name);
  const map = $derived(SCENARIOS[params.scenario].make().maps[0] as MapEntry);
  let textSize = $state(100);
  let today = $state(false);

  function keydown(e: KeyboardEvent) {
    const typing = (e.target as Element).closest("input, textarea, select, [contenteditable], .menu-panel");
    if (typing || e.defaultPrevented) return;
    if (e.key === "ArrowLeft") stepVariant(-1);
    if (e.key === "ArrowRight") stepVariant(1);
  }
</script>

<svelte:window onkeydown={keydown} />

<header>
  <MapSwitcher maps={[map]} onSwitch={async () => {}} onError={ignore} />
  {#if today}<CurrentMenu onError={console.error} />{/if}
  <div class="end">
  {#key `${params.variant} ${params.scenario} ${params.opens} ${today}`}
    {#if !today}<CharactersPrototype />{/if}
  {/key}
    <NetworkMenu
      tor={{ kind: "Ready" }}
      {map}
      feed={{ state: { kind: "Fresh", fetched_at: Date.now() }, danger: false }}
      eveScoutImport={{ on: true, changed_at: null }}
      onError={console.error}
    />
    <SettingsMenu
      updateCheck={true}
      routes={settings.routes}
      kills={settings.kills}
      eveLogs={settings.eve_logs}
      onError={ignore}
      onOpenAbout={ignore}
    />
  </div>
</header>

<aside>
  <b>Try</b>
  <label>
    State
    <select
      value={params.scenario}
      onchange={(e) => {
        const scenario = e.currentTarget.value as typeof params.scenario;
        pick(scenario);
        setParam("scenario", scenario);
      }}
    >
      {#each Object.entries(SCENARIOS) as [key, s] (key)}<option value={key}>{s.name}</option>{/each}
    </select>
  </label>
  <label>
    Text size
    <select bind:value={textSize} onchange={() => applyTextSize(textSize)}>
      <option value={100}>100%</option>
      <option value={200}>200%</option>
    </select>
  </label>
  <label>Today's menu instead <input type="checkbox" bind:checked={today} /></label>
  <b>Button</b>
  <div class="icons">
    {#each OPTIONS.icon as icon (icon)}
      <button aria-pressed={icon === params.icon} aria-label="Icon: {icon}" onclick={() => setParam("icon", icon)}>
        {#each ["ok", "trouble", "failed"] as const as level (level)}<CharactersIcon {icon} {level} />{/each}
      </button>
    {/each}
  </div>
  <label>
    Orange with nobody on
    <select value={params.unused} onchange={(e) => setParam("unused", e.currentTarget.value as typeof params.unused)}>
      <option value="any">any map</option>
      <option value="active">shown or gated map</option>
      <option value="gated">gated map</option>
    </select>
  </label>
  <label>
    Expired login
    <select value={params.expired} onchange={(e) => setParam("expired", e.currentTarget.value as typeof params.expired)}>
      <option value="failed">red</option>
      <option value="trouble">orange</option>
    </select>
  </label>
  <b>Menu</b>
  <label class:off={params.variant === "C"}>
    A, B: opens on
    <select value={params.opens} onchange={(e) => setParam("opens", e.currentTarget.value as typeof params.opens)}>
      <option value="last">the one picked last</option>
      <option value="trouble">one with trouble</option>
    </select>
  </label>
  <label class:off={params.variant !== "A"}>
    A: list says
    <select value={params.summary} onchange={(e) => setParam("summary", e.currentTarget.value as typeof params.summary)}>
      <option value="maps">status and maps</option>
      <option value="status">status only</option>
    </select>
  </label>
  <label class:off={params.variant !== "A"}>
    A: log in button
    <select value={params.login} onchange={(e) => setParam("login", e.currentTarget.value as typeof params.login)}>
      <option value="below">below the list</option>
      <option value="above">above the list</option>
    </select>
  </label>
  <label class:off={params.variant !== "A"}>
    A: with 1 character
    <select value={params.single} onchange={(e) => setParam("single", e.currentTarget.value as typeof params.single)}>
      <option value="nolist">no list</option>
      <option value="list">a list of one</option>
    </select>
  </label>
</aside>

{#if import.meta.env.DEV}
  <div class="switcher-bar">
    <button onclick={() => stepVariant(-1)} aria-label="Previous variant">←</button>
    <span>{params.variant} ({name})</span>
    <button onclick={() => stepVariant(1)} aria-label="Next variant">→</button>
  </div>
{/if}

<style>
  /* As in App.svelte. */
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: min(0.5rem, 7.5px);
    padding: min(0.5rem, 7.5px) min(1rem, 15px);
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }

  .end {
    display: flex;
    gap: min(0.5rem, 7.5px);
    margin-left: auto;
  }

  /* In px: not part of the design, so the text size leaves it alone. */
  aside {
    position: fixed;
    left: 16px;
    bottom: 16px;
    display: grid;
    gap: 6px;
    width: 270px;
    padding: 12px;
    border: 2px dashed var(--border);
    border-radius: 8px;
    font-size: 13px;
  }

  aside label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .icons {
    display: flex;
    justify-content: space-between;
  }

  .icons button {
    display: flex;
    gap: 6px;
    padding: 6px 8px;
  }

  .icons button[aria-pressed="true"] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, var(--surface));
  }

  .off {
    opacity: 0.4;
  }

  .switcher-bar {
    position: fixed;
    bottom: 20px;
    right: 16px;
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 5px 8px;
    border-radius: 999px;
    background: #111;
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.4);
    color: #fff;
    font-size: 15px;
  }

  .switcher-bar button {
    border: none;
    border-radius: 999px;
    background: #333;
    color: #fff;
  }

  .switcher-bar span {
    min-width: 200px;
    text-align: center;
  }
</style>
