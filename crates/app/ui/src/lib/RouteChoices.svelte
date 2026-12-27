<script lang="ts">
  // The settings routes are chosen by, in the Settings panel (spec #614,
  // L13).
  import { pickAtOnce } from "./atOnce";
  import { commands, type RouteSettings } from "./bindings";
  import { PREFERENCE } from "./routeSettings";
  import SettingChoice from "./SettingChoice.svelte";

  let {
    routes,
    onError,
  }: {
    /** What is picked, as last pushed. */
    routes: RouteSettings;
    onError: (e: unknown) => void;
  } = $props();
</script>

<SettingChoice
  choice={{
    setting: PREFERENCE,
    value: routes.preference,
    pick: (to) => pickAtOnce(to, routes.preference, commands.setRoutePreference, onError),
  }}
/>
