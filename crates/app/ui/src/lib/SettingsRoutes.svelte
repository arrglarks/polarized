<script lang="ts">
  // Settings' group "Routes": what routes are chosen by (spec #614, L13).
  import { commands, type RouteSettings } from "./bindings";
  import { EOL, MASS, PREFERENCE, SMALLEST_HOLE } from "./routeSettings";
  import SettingSelect from "./SettingSelect.svelte";

  let {
    routes,
    onError,
  }: {
    /** What is picked, as last pushed. */
    routes: RouteSettings;
    onError: (e: unknown) => void;
  } = $props();
</script>

<SettingSelect
  choice={{ setting: PREFERENCE, value: routes.preference, pick: (to) => commands.setRoutePreference(to) }}
  {onError}
/>
<SettingSelect
  choice={{ setting: EOL, value: routes.eol, pick: (to) => commands.setRouteEol(to) }}
  {onError}
/>
<SettingSelect
  choice={{ setting: MASS, value: routes.mass, pick: (to) => commands.setRouteMass(to) }}
  {onError}
/>
<SettingSelect
  choice={{
    setting: SMALLEST_HOLE,
    value: routes.smallest_hole,
    pick: (to) => commands.setSmallestRouteHole(to),
  }}
  {onError}
/>
