<!-- PROTOTYPE, throwaway: the Characters button, with a variant as its menu. -->
<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import DisclosureMenu from "../lib/DisclosureMenu.svelte";
  import CharactersIcon from "./CharactersIcon.svelte";
  import { Model, troubled } from "./model.svelte";
  import { params } from "./params.svelte";
  import VariantA from "./VariantA.svelte";
  import VariantB from "./VariantB.svelte";
  import VariantC from "./VariantC.svelte";

  const model = new Model();
  let pickedCharacter = $state("");
  let pickedGroup = $state("");
  let button = $state<HTMLButtonElement>();

  // It starts open, as that is what there is to see.
  onMount(async () => {
    await tick();
    setTimeout(() => button?.getAttribute("aria-expanded") === "false" && button.click(), 50);
  });

  // One that has just logged in is picked.
  $effect(() => {
    if (model.arrived !== null) pickedCharacter = String(model.arrived);
  });

  /** "Opens on: one that needs attention". */
  function opening() {
    if (params.opens !== "trouble") return;
    untrack(() => {
      const wrong = model.list.find(troubled);
      if (wrong) [pickedCharacter, pickedGroup] = [String(wrong.character_id), "logins"];
      else if (model.unused.length > 0) pickedGroup = model.unused[0].map_id;
    });
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button
      {...attrs}
      bind:this={button}
      onclick={() => {
        if (!attrs["aria-expanded"]) opening();
        attrs.onclick();
      }}
      aria-label="Characters: {model.health.text}"
      title="Characters: {model.health.text}"
    >
      <CharactersIcon icon={params.icon} level={model.health.level} />
    </button>
  {/snippet}
  {#snippet children()}
    {#if params.variant === "A"}
      <VariantA {model} bind:picked={pickedCharacter} />
    {:else if params.variant === "B"}
      <VariantB {model} bind:picked={pickedGroup} />
    {:else}
      <VariantC {model} />
    {/if}
  {/snippet}
</DisclosureMenu>

<style>
  button {
    padding-inline: 0.5rem;
  }
</style>
