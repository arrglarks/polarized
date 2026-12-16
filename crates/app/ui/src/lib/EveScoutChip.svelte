<!--
  The header's EVE-Scout credit chip (spec #131 §12.4): the dog logo and
  how fresh the feed is, linking to eve-scout.com. Danger when the feed
  isn't reached, with the last failure in the tooltip. Never a toast. A
  click opens the site in the system's default browser (#283). On a
  map with the import off it reads "off", grey, with no age.
-->
<script lang="ts">
  // Pre-shrunk copies of the logo: WebKitGTK shrinks the full-size PNG to
  // 16px with a cheap filter and pixelates it (#267), while WKWebView doesn't.
  import dog16 from "../assets/eve-scout-dog-16.png";
  import dog32 from "../assets/eve-scout-dog-32.png";
  import dog48 from "../assets/eve-scout-dog-48.png";
  import type { EveScoutFeed } from "./bindings";
  import { clock } from "./clock.svelte";
  import {
    EVE_SCOUT_WEBSITE,
    eveScoutDanger,
    eveScoutHelp,
    eveScoutText,
    openEveScout,
  } from "./eveScout";

  let {
    feed,
    importOn = true,
    onError,
  }: {
    feed: EveScoutFeed;
    importOn?: boolean;
    onError: (e: unknown) => void;
  } = $props();
</script>

<a
  class="chip"
  class:danger={eveScoutDanger(feed, importOn)}
  data-kind={importOn ? feed.state.kind : "Off"}
  href={EVE_SCOUT_WEBSITE}
  onclick={(e) => openEveScout(e, onError)}
  title={eveScoutHelp(feed.state, importOn)}
>
  <img src={dog16} srcset="{dog16} 1x, {dog32} 2x, {dog48} 3x" alt="" />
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
