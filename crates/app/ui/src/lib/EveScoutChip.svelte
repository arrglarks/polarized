<!--
  The header's EVE-Scout credit chip (spec #131 §12.4): the dog logo and
  how fresh the feed is, linking to eve-scout.com. Danger when the feed
  isn't reached, with the last failure in the tooltip. Never a toast. On a
  map with the import off it reads "off", grey, with no age.
-->
<script lang="ts">
  import dog from "../assets/eve-scout-dog.png";
  import type { EveScoutFeed } from "./bindings";
  import { clock } from "./clock.svelte";
  import { eveScoutDanger, eveScoutHelp, eveScoutText } from "./eveScout";

  let { feed, importOn = true }: { feed: EveScoutFeed; importOn?: boolean } =
    $props();
</script>

<a
  class="chip"
  class:danger={eveScoutDanger(feed, importOn)}
  data-kind={importOn ? feed.state.kind : "Off"}
  href="https://www.eve-scout.com/"
  target="_blank"
  rel="noreferrer"
  title={eveScoutHelp(feed.state, importOn)}
>
  <img src={dog} alt="" />
  {eveScoutText(feed.state, clock.now, importOn)}
</a>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    font-size: 0.8rem;
    color: var(--muted);
    border: 1px solid var(--border);
    border-radius: 999px;
    text-decoration: none;
    white-space: nowrap;
  }

  .chip.danger {
    color: var(--danger);
    border-color: var(--danger);
  }

  img {
    width: 16px;
    height: 16px;
  }
</style>
