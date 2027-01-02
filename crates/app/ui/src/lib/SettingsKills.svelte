<script lang="ts">
  // Settings' group "Kills": zKillboard's kills and what warns of them
  // (#504, #506, #508).
  import { commands, type KillSettings } from "./bindings";
  import { KILLS, rangeText } from "./kills";
  import SettingSubgroup from "./SettingSubgroup.svelte";
  import SettingSelect from "./SettingSelect.svelte";
  import SettingStepper from "./SettingStepper.svelte";
  import SettingSwitch from "./SettingSwitch.svelte";

  let {
    kills,
    pressRange,
    onError,
  }: {
    /** As last pushed. */
    kills: KillSettings;
    /** The warning range's − or + pressed. */
    pressRange: (by: 1 | -1) => Promise<void>;
    onError: (e: unknown) => void;
  } = $props();
</script>

<SettingSelect
  choice={{ setting: KILLS, value: kills.choice, pick: (to) => commands.setKills(to) }}
  {onError}
/>
{#if kills.choice === "ShowAndWarn"}
  <SettingStepper
    label="Warning range"
    text={rangeText(kills.warning_range)}
    atMin={kills.warning_range === 0}
    atMax={kills.warning_range === kills.max_warning_range}
    step={(by) => void pressRange(by)}
  />
  <SettingSubgroup label="Warn with">
    <div>
      <label>
        <input type="checkbox" checked disabled aria-describedby="kill-notice-why" />
        Notice on the map
      </label>
      <small id="kill-notice-why">Always on: it shows where the kill was.</small>
    </div>
    <SettingSwitch label="Sound" on={kills.sound} write={commands.setKillSound} {onError} />
    <SettingSwitch
      label="Desktop notification"
      on={kills.desktop_notification}
      write={commands.setKillNotification}
      {onError}
    />
  </SettingSubgroup>
{/if}

<style>
  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  small {
    color: var(--muted);
  }
</style>
