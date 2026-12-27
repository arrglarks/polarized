<!--
  A wormhole end's hole type field (#311): the editable field, suggesting
  the hole types whose code starts with what you type. Rust ranks them
  (`search_hole_types`): the end's possible hole types first, statics
  marked ★, then every other known type in code order. A code not on the
  list commits as typed, since static data may have gaps.
-->
<script lang="ts">
  import { commands, type HoleTypeEnd, type MapId } from "./bindings";
  import EditableField from "./EditableField.svelte";

  type Match = { value: string; isStatic: boolean };

  let {
    label,
    labelHidden = false,
    mapId,
    end,
    value,
    placeholder,
    onCommit,
    editing = $bindable(false),
  }: {
    label: string;
    /** Keeps the label for assistive technology only. */
    labelHidden?: boolean;
    mapId: MapId;
    /** The end whose type this is: what the suggestions fit. */
    end: HoleTypeEnd;
    /** The entered type; `null` shows as empty. */
    value: string | null;
    /** An inferred type, shown until you type. */
    placeholder?: string;
    onCommit: (code: string) => Promise<unknown>;
    /** Whether it is being edited, so its panel's swap can wait. */
    editing?: boolean;
  } = $props();

  let field = $state<EditableField<Match>>();

  async function suggest(prefix: string): Promise<Match[]> {
    const found = await commands.searchHoleTypes(mapId, end, prefix);
    return found.map((p) => ({ value: p.code, isStatic: p.is_static }));
  }

  /** Puts `code` in place of what you typed and commits it once: a
   * possible-type chip clicked over typed text (rule 8). */
  export function replace(code: string): Promise<void> {
    return field?.replace(code) ?? Promise.resolve();
  }
</script>

<EditableField
  {label}
  {labelHidden}
  {value}
  maxlength={8}
  {placeholder}
  {onCommit}
  {suggest}
  bind:editing
  bind:this={field}
>
  {#snippet option(m: Match)}
    <span class="match"
      >{m.value}{#if m.isStatic}<span class="static" role="img" aria-label="static">★</span
        >{/if}</span
    >
  {/snippet}
</EditableField>

<style>
  .match {
    display: inline-flex;
    gap: 0.2rem;
    font-family: ui-monospace, monospace;
  }

  /* ★ leads, as on the chips; it is read after the code. */
  .static {
    order: -1;
    color: var(--accent);
    font-weight: 700;
  }
</style>
