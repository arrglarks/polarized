<script lang="ts">
  // "EVE-Scout" as a text badge, shown while `SHOW_EVE_SCOUT_LOGO` is off
  // (#378). It takes its size from the text around it.
  let { title }: { title?: string } = $props();
</script>

<span class="eve-scout-badge" {title}>EVE-Scout</span>

<style>
  .eve-scout-badge {
    display: inline-block;
    padding: 0.1em 0.5em;
    border-radius: 0.4em;
    background: var(--es);
    /* White in both themes, as --es is the same in both. */
    color: #ffffff;
    font-weight: 700;
    line-height: 1.3;
    white-space: nowrap;
  }
</style>
