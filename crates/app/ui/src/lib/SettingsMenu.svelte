<script lang="ts">
  // The top bar's Settings panel (#265): preferences of this installation
  // that no other member sees (GLOSSARY.md, Setting). What a map's members
  // share is in the Map menu. The settings are in named groups (#766), which
  // `GroupedPanel` draws.
  // Text size, the theme and how the main view is arranged are the UI's own.
  // The others are Rust's, in the `installation` topic. The About dialog
  // opens from here too (#367).
  import { onMount } from "svelte";
  import { commands, type EveLogs, type KillSettings, type RouteSettings } from "./bindings";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import GroupedPanel from "./GroupedPanel.svelte";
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
    <GroupedPanel
      label="Settings"
      name="settings-panel"
      {groups}
      {picked}
      onPick={(group) => (picked = group)}
      note={version && `Version ${version}`}
    >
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
    </GroupedPanel>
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

  .about {
    justify-self: start;
  }
</style>
