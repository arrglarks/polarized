<script lang="ts">
  // The top bar's Settings panel (#265): preferences of this installation
  // that no other member sees (GLOSSARY.md, Setting). What a map's members
  // share is in the Map menu. The settings are in named groups (#766): the
  // list of them on the left, and the picked one's settings on the right.
  // Text size, the theme and how the main view is arranged are the UI's own.
  // The others are Rust's, in the `installation` topic. The About dialog
  // opens from here too (#367).
  import { onMount } from "svelte";
  import { commands, type EveLogs, type KillSettings, type RouteSettings } from "./bindings";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import { keepFocusAfter } from "./leavingControl.svelte";
  import MenuPanel from "./MenuPanel.svelte";
  import { pressSteps } from "./pressSteps";
  import SettingsAppearance from "./SettingsAppearance.svelte";
  import { type GroupId, groupValue, SETTINGS_GROUPS } from "./settingsGroups";
  import SettingsKills from "./SettingsKills.svelte";
  import SettingsLogs from "./SettingsLogs.svelte";
  import SettingsMapView from "./SettingsMapView.svelte";
  import SettingsRoutes from "./SettingsRoutes.svelte";
  import SettingSwitch from "./SettingSwitch.svelte";
  import { loadTextSize } from "./textSize";

  let {
    updateCheck,
    routes,
    kills,
    eveLogs,
    onError,
    onOpenAbout,
  }: {
    /** Whether the check for new versions is on, as last pushed. */
    updateCheck: boolean;
    /** The settings routes are chosen by, as last pushed. */
    routes: RouteSettings;
    /** The settings for zKillboard's kills, as last pushed. */
    kills: KillSettings;
    /** The setting for EVE's logs, as last pushed. */
    eveLogs: EveLogs;
    onError: (e: unknown) => void;
    /** Opens the About dialog; focus goes back to `opener` after it. */
    onOpenAbout: (opener: HTMLElement) => void;
  } = $props();

  let gear = $state<HTMLButtonElement>();
  /** The group whose settings show, also when the panel opens again. */
  let picked = $state<GroupId>("appearance");
  let textSize = $state(loadTextSize());
  let logRefusal = $state<string | null>(null);
  /** The warning range's − and +. Here, as presses still being saved count
   * also when the group or the panel has been closed since. */
  const pressRange = pressSteps(
    () => kills.warning_range,
    () => kills.max_warning_range,
    commands.setWarningRange,
    (e) => onError(e),
  );

  const groups = $derived(
    SETTINGS_GROUPS.map((group) => ({
      ...group,
      value: groupValue(group.id, { textSize, routes, kills, eveLogs }),
    })),
  );
  const title = $derived(groups.find((g) => g.id === picked)!.title);
  /** A closed group with something wrong, which the select can't show. */
  const troubled = $derived(groups.filter((g) => g.value?.trouble && g.id !== picked));

  /** Whether there is the width for the list beside the settings.
   * Without it, a select of the groups is above them instead. */
  let columns = $state(true);
  /** The list or the select. */
  let switcher = $state<HTMLElement>();
  // The window can get narrower or wider with focus in it.
  keepFocusAfter(
    () => columns,
    () => switcher,
    () => switcher?.querySelector<HTMLElement>("select, [aria-current]"),
  );

  /** It keeps focus, which a click doesn't give it in WebKit on macOS, so Esc
   * still closes the panel. */
  function pick(control: HTMLElement, group: GroupId) {
    control.focus();
    picked = group;
  }

  /** Without the commit, which the About dialog has. */
  let version = $state<string | null>(null);
  onMount(async () => {
    try {
      version = (await commands.getAbout()).version.split(" ")[0];
    } catch {
      // The About dialog says why, if the user wants to know the version.
    }
  });

  /** Closes the panel, then opens the dialog. */
  async function openAbout(close: () => boolean | Promise<boolean>) {
    if (gear && (await close())) onOpenAbout(gear);
  }
</script>

{#snippet versionText()}
  {#if version}<small class="version">Version {version}</small>{/if}
{/snippet}

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button {...attrs} bind:this={gear} class="gear" aria-label="Open settings" title="Settings">
      <!-- Lucide's "settings" (see THIRD_PARTY_NOTICES). -->
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path
          d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"
        />
        <circle cx="12" cy="12" r="3" />
      </svg>
    </button>
  {/snippet}
  {#snippet children(close)}
    <MenuPanel label="Settings" name="settings-panel" width="37rem">
      <div
        class="spare-width"
        bind:clientWidth={null, (width) => (columns = (width ?? 0) > 0)}
      ></div>
      <div class="split" class:columns>
        {#if columns}
          <nav class="groups" aria-label="Settings groups" bind:this={switcher}>
            <h2>Settings</h2>
            {#each groups as { id, title, value } (id)}
              <button
                aria-current={id === picked ? "true" : undefined}
                onclick={(e) => pick(e.currentTarget, id)}
              >
                {title}
                {#if value}<small class:trouble={value.trouble}>{value.text}</small>{/if}
              </button>
            {/each}
            {@render versionText()}
          </nav>
        {:else}
          <div class="groups" bind:this={switcher}>
            <div class="heading">
              <h2>Settings</h2>
              {@render versionText()}
            </div>
            <select
              aria-label="Settings group"
              value={picked}
              onchange={(e) => pick(e.currentTarget, e.currentTarget.value as GroupId)}
            >
              {#each groups as { id, title, value } (id)}
                <option value={id}>{value ? `${title} (${value.text})` : title}</option>
              {/each}
            </select>
            {#each troubled as { id, title, value } (id)}
              <small class="trouble">{title}: {value?.text}</small>
            {/each}
          </div>
        {/if}
        <div class="picked" role="group" aria-label={title}>
          {#if columns}<h3>{title}</h3>{/if}
          {#if picked === "appearance"}
            <SettingsAppearance bind:textSize />
          {:else if picked === "map"}
            <SettingsMapView />
          {:else if picked === "routes"}
            <SettingsRoutes {routes} {onError} />
          {:else if picked === "kills"}
            <SettingsKills {kills} {pressRange} {onError} />
          {:else if picked === "logs"}
            <SettingsLogs {eveLogs} bind:refusal={logRefusal} />
          {:else if picked === "app"}
            <SettingSwitch
              label="Check for new versions"
              on={updateCheck}
              write={commands.setUpdateCheck}
              {onError}
            />
            <button class="about" onclick={() => openAbout(close)}>About Polarized…</button>
          {/if}
        </div>
      </div>
    </MenuPanel>
  {/snippet}
</DisclosureMenu>

<style>
  .gear {
    padding-inline: 0.5rem;
  }

  svg {
    display: block;
    width: 1.2rem;
    height: 1.2rem;
  }

  /* What the window has over the least that two columns need. Not measured on
     the panel: its scrollbar can come and go with the columns, and would then
     have them come and go too. */
  .spare-width {
    position: fixed;
    left: 0;
    width: calc(100vw - 32rem);
  }

  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.75rem;
  }

  .split.columns {
    grid-template-columns: 11rem minmax(0, 1fr);
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 0.75rem;
  }

  .groups select {
    padding: 0.3rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  nav.groups {
    gap: 0.15rem;
    padding-right: 0.75rem;
    border-right: 1px solid var(--border);
  }

  nav h2 {
    padding: 0.1rem 0.5rem 0.4rem;
  }

  nav button {
    display: grid;
    padding: 0.35rem 0.5rem;
    border: none;
    background: none;
    text-align: left;
  }

  nav button:hover {
    background: var(--bg);
  }

  nav button[aria-current] {
    background: color-mix(in srgb, var(--accent) 18%, var(--surface));
  }

  small {
    color: var(--muted);
  }

  small.trouble {
    color: var(--danger);
  }

  nav .version {
    margin-top: auto;
    padding: 0.5rem 0.5rem 0;
  }

  .picked {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 0.75rem;
  }

  /* In sight whichever group in the list was scrolled to and picked. */
  .columns .picked {
    position: sticky;
    top: 0;
    align-self: start;
    padding-top: 0.1rem;
  }

  h3 {
    margin: 0;
    font-size: 0.9rem;
  }

  .about {
    justify-self: start;
  }
</style>
