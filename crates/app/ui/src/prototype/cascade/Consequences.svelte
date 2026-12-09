<script lang="ts">
  // PROTOTYPE (#67): what a cascade takes, in words. Shared by A and B.
  import type { Preview } from "./mock";
  import { plural } from "./state.svelte";

  let { preview: p, compact = false }: { preview: Preview; compact?: boolean } =
    $props();
</script>

<ul class:compact>
  {#if p.systems.length > 0}
    <li>
      <span class="what">{plural(p.systems.length, "system")}:</span>
      {#each p.systems as s, i (s.id)}
        <span class="sys"
          >{s.name}{#if s.label}&nbsp;“{s.label}”{/if}&nbsp;<small>{s.class}</small
          ></span
        >{i < p.systems.length - 1 ? ", " : ""}
      {/each}
    </li>
  {/if}
  <li>
    <span class="what">{plural(p.connections.length, "connection")}</span>
    {#if p.systems.length > 0}
      and the
      {plural(
        p.systems.reduce((n, s) => n + s.signatures, 0),
        "signature",
      )} scanned in those systems
    {/if}
  </li>
  {#each p.lonely_pins as pin (pin)}
    <li class="keep">◆ {pin} stays, pinned, with no connections left.</li>
  {/each}
  {#each p.characters as c (c.name)}
    <li class="warn">
      ⚠ {c.ours ? "Your character" : ""}
      {c.name} is in {c.system} right now.
    </li>
  {/each}
</ul>

<style>
  ul {
    display: grid;
    gap: 0.2rem;
    margin: 0;
    padding-left: 1rem;
  }
  ul.compact {
    font-size: 0.85rem;
  }
  .what {
    font-weight: 600;
  }
  .sys {
    white-space: nowrap;
  }
  small {
    color: var(--muted);
  }
  .keep {
    list-style: none;
    margin-left: -1rem;
    color: var(--muted);
  }
  .warn {
    list-style: none;
    margin-left: -1rem;
    color: var(--eol);
  }
</style>
