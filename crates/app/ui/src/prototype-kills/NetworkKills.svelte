<script lang="ts">
  // PROTOTYPE (#390): zKillboard's feed in the Network menu. Variant B takes
  // EVE-Scout's section over too (`scout` is its state).
  import { feedText, openLink, proto } from "./kills.svelte";
  let { scout }: { scout: string } = $props();
  const look = $derived(proto.looks.network);
  const t = $derived(feedText());
  const SITE = "https://zkillboard.com/";
  const mine = $derived(["reading", "catching", "failing", "blocked"].includes(proto.feed));
</script>

{#if look === "A"}
  <section aria-label="zKillboard">
    <h2>zKillboard</h2>
    <p class:trouble={t.danger}>{t.state}</p>
    <p class="muted">{t.help}</p>
    <p><a href={SITE} onclick={(e) => openLink(e, SITE)}>Open zkillboard.com</a></p>
  </section>
{:else if look === "B"}
  <section aria-label="Feeds">
    <h2>Feeds</h2>
    <dl>
      <dt><a href="https://eve-scout.com/" onclick={(e) => openLink(e, "https://eve-scout.com/")}>EVE-Scout</a></dt><dd>{scout}</dd>
      <dt><a href={SITE} onclick={(e) => openLink(e, SITE)}>zKillboard</a></dt><dd class:trouble={t.danger}>{t.state}</dd>
    </dl>
    {#if t.danger || !proto.show}<p class="muted">{t.help}</p>{/if}
  </section>
{:else}
  <section aria-label="Kills">
    <h2>Kills</h2>
    <p class="path" class:dim={!proto.show}>
      <a href={SITE} onclick={(e) => openLink(e, SITE)}>zKillboard</a>
      <span class:trouble={t.danger}>{t.danger ? "✕" : "→"}</span>
      {#if proto.show && !mine}<span class="hop">{proto.feed === "taking" ? "nobody" : "a member"}</span> →{/if}
      <span class="hop you">you</span>
      {#if proto.show && mine && !t.danger}→ <span class="hop">other members</span>{/if}
    </p>
    <p class:trouble={t.danger}>{t.state}</p>
    {#if t.danger || !proto.show}<p class="muted">{t.help}</p>{/if}
  </section>
{/if}

<style>
  p, dl { margin: 0; }
  a { color: var(--accent); }
  .muted { color: var(--muted); }
  .trouble { color: var(--danger); }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.35rem 1rem; }
  dd { margin: 0; text-align: right; }
  .path { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
  .path.dim { opacity: 0.5; }
  .hop { padding: 0 0.5rem; border: 1px solid var(--border); border-radius: 999px; font-size: 0.85rem; }
  .you { border-color: var(--accent); }
</style>
