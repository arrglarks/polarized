<!--
  The kind picker's open menu (#350): every kind with its icon and name.
  Opening it moves focus to the current kind; the arrow keys, Home and End
  move focus and pick nothing; Enter, Space or a click picks. Focus goes
  back to the toggle when the menu closes with focus in it.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { canvas, firstOf, FocusFallback, nearestContainer } from "./focusFallback";
  import KindIcon from "./KindIcon.svelte";
  import { menuMove } from "./menuKeys";
  import { markHandled } from "./shortcuts";
  import { KINDS, type SignatureKind } from "./signatureKind";

  let {
    label,
    current,
    toggle,
    onPick,
    close,
  }: {
    /** The menu's accessible name. */
    label: string;
    current: SignatureKind;
    /** The button that opened it. */
    toggle: HTMLElement | undefined;
    onPick: (kind: SignatureKind) => void;
    close: () => void;
  } = $props();

  let menu: HTMLElement;

  const items = () => [...menu.querySelectorAll<HTMLElement>("[role=menuitemradio]")];

  onMount(() => {
    items()[KINDS.findIndex((k) => k.name === current.name)]?.focus();
    const fallback = new FocusFallback();
    const container = toggle && nearestContainer(toggle);
    fallback.leaving(menu, {
      opener: toggle,
      openerContainer: firstOf(
        () => container,
        () => canvas(),
      ),
    });
    return () => void tick().then(() => fallback.settle());
  });

  function keydown(event: KeyboardEvent) {
    if (event.key === "Tab") {
      // Tab leaves the menu, going on from its toggle.
      toggle?.focus();
      close();
      return;
    }
    const all = items();
    const to = menuMove(event, all.indexOf(document.activeElement as HTMLElement), all.length);
    if (to === null) return;
    markHandled(event);
    all[to].focus();
  }
</script>

<div
  class="options kinds"
  role="menu"
  tabindex="-1"
  aria-label={label}
  bind:this={menu}
  onkeydown={keydown}
>
  {#each KINDS as kind (kind.name)}
    <button
      type="button"
      class="option kind"
      role="menuitemradio"
      aria-checked={kind.name === current.name}
      tabindex="-1"
      onclick={() => onPick(kind)}
    >
      <KindIcon kind={kind.name} />
      {kind.name}
    </button>
  {/each}
</div>

<style>
  /* In a signature's row, a line of its own under the row, as Leads to's. */
  .kinds {
    order: 1;
    flex-basis: 100%;
  }

  .kind {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.9rem;
  }

  /* The current kind's ✓ goes last, so the icons stay in line. */
  .kind::before {
    order: 1;
    margin-left: auto;
  }

  /* The menu moves focus itself, which WebKit may not count as
     :focus-visible, so the ring shows on any focus: it says where the arrow
     keys are. The list clips what is outside it, so it goes inside. */
  .kind:focus {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
</style>
