<!--
  Shows a signature's kind as an icon and, pressed, offers every kind by
  name (#350). It is one of the window's disclosure menus, but a real menu
  that takes focus (ADR 0016, Exceptions): see `KindMenu.svelte`. What is
  put inside it, such as a row's sig ID, shows after the icon as part of the
  same button (#364).
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import KindIcon from "./KindIcon.svelte";
  import KindMenu from "./KindMenu.svelte";
  import type { SignatureKind } from "./signatureKind";

  let {
    label,
    kind,
    named = false,
    onPick,
    // Renamed: the menu's own `children` snippet below would shadow it.
    children: beside,
  }: {
    /** What it picks, such as "Kind of ABC-123". */
    label: string;
    kind: SignatureKind;
    /** Shows the kind's name beside the icon, as a form's field. */
    named?: boolean;
    /** Another kind was picked; picking the one shown does nothing. */
    onPick: (kind: SignatureKind) => void;
    /** Shown after the icon, inside the button. `label` must say it too:
     * the button's accessible name replaces it. */
    children?: Snippet;
  } = $props();

  let button = $state<HTMLButtonElement>();

  function pick(picked: SignatureKind, close: () => void) {
    close();
    button?.focus();
    if (picked.name !== kind.name) onPick(picked);
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button
      {...attrs}
      bind:this={button}
      type="button"
      class={["kind-toggle", { named }]}
      aria-haspopup="menu"
      aria-label="{label}: {kind.name}"
      title={named ? undefined : kind.name}
    >
      <KindIcon kind={kind.name} />
      {#if named}{kind.name}{/if}
      {@render beside?.()}
    </button>
  {/snippet}
  {#snippet children(close)}
    <KindMenu {label} current={kind} toggle={button} onPick={(k) => pick(k, close)} {close} />
  {/snippet}
</DisclosureMenu>

<style>
  .kind-toggle {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.15rem;
    border-color: transparent;
    background: none;
  }

  .kind-toggle:hover {
    border-color: var(--border);
  }

  .kind-toggle.named {
    gap: 0.5rem;
    width: 100%;
    padding: 0.3rem 0.5rem;
    border-color: var(--border);
    background: var(--bg);
  }
</style>
