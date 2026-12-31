<script lang="ts">
  // Settings' group "Map view": how the main view is arranged (#447).
  import { mapLayout, notificationCorner, panelSide, treeDirection } from "./arrangement";
  import SettingSelect from "./SettingSelect.svelte";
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
