<!--
  The disclosure menu (spec #316 §1.10, rule 18). The owner draws the toggle
  and the popover, so its own styles apply to them:

    <DisclosureMenu>
      {#snippet toggle(attrs)}<button {...attrs}>Map</button>{/snippet}
      {#snippet children(close)}<MenuPanel label="Map" …>…</MenuPanel>{/snippet}
    </DisclosureMenu>

  A top bar menu's popover is a `MenuPanel`; a signature row draws its own.

  `attrs` carries `onclick`, `aria-expanded` and `data-menu-toggle`; the
  toggle must be the menu's first element. Logic lives in `disclosure.svelte.ts`.
-->
<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";
  import { provideClosingSurface } from "./closingSurface";
  import { Disclosure } from "./disclosure.svelte";

  let {
    toggle,
    children,
  }: {
    toggle: Snippet<
      [{ onclick: () => void; "aria-expanded": boolean; "data-menu-toggle": true }]
    >;
    /** The popover, shown while open; `close` closes the menu, and says
     * whether it did (see `Disclosure.close`). */
    children: Snippet<[close: () => boolean | Promise<boolean>]>;
  } = $props();

  const menu = new Disclosure();
  provideClosingSurface(menu);
  let root = $state<HTMLDivElement>();

  const toggleButton = () => root?.firstElementChild as HTMLElement | null | undefined;

  /** A click on the toggle. WebKit on macOS doesn't focus a clicked button,
   * and Esc is only heard from inside the menu (rule 16). */
  function click() {
    toggleButton()?.focus();
    menu.toggle();
  }

  onDestroy(menu.close);
</script>

<!-- Something asking inside (a cascade removal question) marks itself
     `data-holds-open`: an outside press then leaves the menu open. -->
<svelte:document
  onpointerdown={(e) =>
    root && menu.pointerdown(e.target, root, !!root.querySelector("[data-holds-open]"))}
/>

<!-- Esc on the menu's own element only, while focus is inside it (rule 16).
     Svelte's delegated onkeydown, not a native listener, so an inner layer's
     onkeydown (a field, a question) sees the key first and can mark it handled. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="disclosure"
  bind:this={root}
  onkeydown={(e) => menu.keydown(e, toggleButton())}
>
  {@render toggle({ onclick: click, "aria-expanded": menu.open, "data-menu-toggle": true })}
  {#if menu.open}
    {@render children(menu.close)}
  {/if}
</div>

<style>
  .disclosure {
    position: relative;
  }
</style>
