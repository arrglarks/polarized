<!--
  Shows a signature's kind as an icon and, pressed, offers every kind by
  name (#350). It is one of the window's disclosure menus, but a real menu
  that takes focus (ADR 0016, Exceptions): see `KindMenu.svelte`.
-->
<script lang="ts">
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import KindIcon from "./KindIcon.svelte";
  import KindMenu from "./KindMenu.svelte";
  import type { SignatureKind } from "./signatureKind";

  let {
    label,
    kind,
    named = false,
    onPick,
  }: {
    /** What it picks, such as "Kind of ABC-123". */
    label: string;
    kind: SignatureKind;
    /** Shows the kind's name beside the icon, as a form's field. */
    named?: boolean;
    /** Another kind was picked; picking the one shown does nothing. */
    onPick: (kind: SignatureKind) => void;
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
    </button>
  {/snippet}
  {#snippet children(close)}
    <KindMenu {label} current={kind} toggle={button} onPick={(k) => pick(k, close)} {close} />
  {/snippet}
</DisclosureMenu>

<style>
  .kind-toggle {
    padding: 0.15rem;
    border-color: transparent;
    background: none;
  }

  .kind-toggle:hover {
    border-color: var(--border);
  }

  .kind-toggle.named {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    width: 100%;
    padding: 0.3rem 0.5rem;
    border-color: var(--border);
    background: var(--bg);
  }
</style>
