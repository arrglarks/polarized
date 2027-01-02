<script lang="ts">
  // Settings' group "Map view": how the main view is arranged (#447),
  // and what shows on its lines (#586).
  import { mapLayout, notificationCorner, panelSide, treeDirection } from "./arrangement";
  import { lineParts } from "./lineParts";
  import SettingSubgroup from "./SettingSubgroup.svelte";
  import SettingSelect from "./SettingSelect.svelte";
  import SettingSwitch from "./SettingSwitch.svelte";
</script>

<!-- #688 D54. -->
<SettingSelect
  choice={mapLayout}
  note={mapLayout.value === "web"
    ? "Fewer crossing lines. Other members may see the map arranged differently."
    : null}
/>
{#if mapLayout.value === "tree"}
  <SettingSelect choice={treeDirection} />
{/if}
<SettingSelect choice={panelSide} />
<SettingSelect choice={notificationCorner} />
<SettingSubgroup label="Show on lines">
  {#each Object.values(lineParts) as part (part.setting.key)}
    <SettingSwitch
      label={part.setting.label}
      on={part.value === "on"}
      write={(on) => part.pick(on ? "on" : "off")}
    />
  {/each}
</SettingSubgroup>
