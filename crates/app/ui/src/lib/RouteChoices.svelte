<script lang="ts">
  // The settings routes are chosen by, in the Settings panel (spec #614,
  // L13).
  import { pickAtOnce } from "./atOnce";
  import { commands, type RouteSettings } from "./bindings";
  import { EOL, MASS, PREFERENCE, SMALLEST_HOLE } from "./routeSettings";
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
<SettingChoice
  choice={{
    setting: EOL,
    value: routes.eol,
    pick: (to) => pickAtOnce(to, routes.eol, commands.setRouteEol, onError),
  }}
/>
<SettingChoice
  choice={{
    setting: MASS,
    value: routes.mass,
    pick: (to) => pickAtOnce(to, routes.mass, commands.setRouteMass, onError),
  }}
/>
<SettingChoice
  choice={{
    setting: SMALLEST_HOLE,
    value: routes.smallest_hole,
    pick: (to) => pickAtOnce(to, routes.smallest_hole, commands.setSmallestRouteHole, onError),
  }}
/>
