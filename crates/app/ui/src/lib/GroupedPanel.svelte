<!--
  A top bar menu's popover with its contents in named groups, one showing at
  a time (#766, #796, #803): the list of them on the left, each with its
  current state, and the picked one's contents on the right. Settings, the
  Network menu and the Characters menu, whose groups are the characters, use
  it. Put it in a DisclosureMenu's `children`.

  Picking a group is not a layer: Esc closes the whole menu (ADR 0016 rule 17).
-->
<script lang="ts" generics="Id extends string">
  import type { Snippet } from "svelte";
  import { keepFocusAfter } from "./leavingControl.svelte";
  import MenuPanel from "./MenuPanel.svelte";
  import type { PanelGroup } from "./panelGroups";

  let {
    label,
    name,
    groups,
    picked,
    onPick,
    note,
    listsOne = true,
    warnings,
    below,
    children,
  }: {
    /** The menu's name, over the list: "Settings". */
    label: string;
    /** Which menu it is, as a class: "settings-panel". */
    name: string;
    groups: readonly PanelGroup<Id>[];
    /** The group that shows: one of `groups`, if there are any. */
    picked: Id;
    onPick: (group: Id) => void;
    /** Small and muted, below the list. */
    note?: string | null;
    /** Whether there is a list with fewer than two groups, too. Without one,
     * the only group's contents are under its title, or under the menu's name
     * if there is none. */
    listsOne?: boolean;
    /** What is wrong with no group in particular, in orange: above both
     * columns. With this, a panel without the width for them says only how
     * many things need attention until asked what. */
    warnings?: readonly string[];
    /** Below the list, whichever group is picked, or else below the contents. */
    below?: Snippet;
    /** The picked group's contents. */
    children: Snippet;
  } = $props();

  const shown = $derived(groups.find((g) => g.id === picked));
  const heading = $derived(shown?.heading ?? shown?.title ?? label);
  const listed = $derived(listsOne || groups.length > 1);
  /** Each closed group with something wrong, which the select can't show. */
  const troubled = $derived(
    groups.flatMap(({ id, title, value }) =>
      value?.trouble && id !== picked ? [{ text: `${title}: ${value.text}`, mild: value.mild }] : [],
    ),
  );
  const general = $derived((warnings ?? []).map((text) => ({ text, mild: true })));
  const ids = $derived(groups.map((g) => g.id).join());

  /** Whether there is the width for the list beside the contents.
   * Without it, a select of the groups is above them instead. */
  let columns = $state(true);
  let split = $state<HTMLElement>();
  const inPanel = (selector: string) => split?.querySelector<HTMLElement>(selector);
  const inList = () => inPanel(".groups select, .groups [aria-current]");
  const inBelow = () => inPanel(".below button");
  /** How many lines say what is wrong. */
  const wrongCount = $derived(general.length + troubled.length);

  // Focus stays in the part of the panel it is in. What goes in the contents
  // while the same group is picked is up to them.
  // The list or select, and what is below it, are drawn anew when the window
  // gets narrower or wider, or when a list is needed or no longer is. A group
  // can go with focus on it, and so can what is wrong.
  const redrawn = () => [columns, listed, ids, wrongCount];
  // First, as it is in `.groups` too.
  keepFocusAfter(redrawn, () => inPanel(".below"), () => inBelow() ?? inList());
  keepFocusAfter(
    redrawn,
    () => inPanel(".groups") ?? inPanel(".wrong"),
    () => inList() ?? inBelow(),
  );
  // A group can go with focus in its contents.
  keepFocusAfter(
    () => [ids, picked],
    () => inPanel(".picked"),
    () => inList() ?? inBelow(),
  );

  /** It keeps focus, which a click doesn't give it in WebKit on macOS, so Esc
   * still closes the panel. */
  function pick(control: HTMLElement, group: Id) {
    control.focus();
    onPick(group);
  }
</script>

{#snippet noteText()}
  {#if note}<small class="note">{note}</small>{/if}
{/snippet}

{#snippet belowList()}
  {#if below}<div class="below">{@render below()}</div>{/if}
{/snippet}

{#snippet lines(wrong: { text: string; mild?: boolean }[])}
  {#each wrong as { text, mild }, i (i)}
    <small class="trouble" class:mild>{text}</small>
  {/each}
{/snippet}

<!-- Without columns. -->
{#snippet briefly(wrong: { text: string; mild?: boolean }[])}
  {#if warnings && (wrong.length > 1 || general.length > 0)}
    <details class="wrong">
      <summary class="trouble" class:mild={wrong.every((w) => w.mild)}>
        {wrong.length === 1 ? "1 needs" : `${wrong.length} need`} attention
      </summary>
      {@render lines(wrong)}
    </details>
  {:else}
    {@render lines(wrong)}
  {/if}
{/snippet}

<MenuPanel {label} {name} width={listed ? "37rem" : undefined}>
  <div
    class="spare-width"
    bind:clientWidth={null, (width) => (columns = (width ?? 0) > 0)}
  ></div>
  {#if columns}{@render lines(general)}{/if}
  <div class="split" class:columns={columns && listed} bind:this={split}>
    {#if !listed}
      {#if !columns}{@render briefly(general)}{/if}
      <h2>{heading}</h2>
    {:else if columns}
      <nav class="groups" aria-label="{label} groups">
        <h2>{label}</h2>
        {#each groups as { id, title, value } (id)}
          <button
            aria-current={id === picked ? "true" : undefined}
            onclick={(e) => pick(e.currentTarget, id)}
          >
            {title}
            {#if value}
              <small class:trouble={value.trouble} class:mild={value.mild}>{value.text}</small>
            {/if}
          </button>
        {/each}
        {@render belowList()}
        {@render noteText()}
      </nav>
    {:else}
      <div class="groups">
        <div class="heading">
          <h2>{label}</h2>
          {@render noteText()}
        </div>
        <select
          aria-label="{label} group"
          value={picked}
          onchange={(e) => pick(e.currentTarget, e.currentTarget.value as Id)}
        >
          <!-- What is wrong can be too long for it: that is in the group, or
               below while the group is closed. -->
          {#each groups as { id, title, value } (id)}
            <option value={id}>{value && !value.trouble ? `${title} (${value.text})` : title}</option>
          {/each}
        </select>
        {@render briefly([...general, ...troubled])}
        {@render belowList()}
      </div>
    {/if}
    <div class="picked" role="group" aria-label={heading}>
      <!-- The select has the title already, and the room is the contents'. -->
      {#if columns && listed}<h3>{heading}</h3>{/if}
      {@render children()}
    </div>
    {#if !listed}{@render belowList()}{/if}
  </div>
</MenuPanel>

<style>
  /* What the window has over the least that two columns need. Not measured on
     the panel: its scrollbar can come and go with the columns, and would then
     have them come and go too. */
  .spare-width {
    position: fixed;
    left: 0;
    width: calc(100vw - 32rem);
  }

  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.75rem;
  }

  .split.columns {
    grid-template-columns: 11rem minmax(0, 1fr);
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0 0.75rem;
  }

  .groups select {
    padding: 0.3rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  nav.groups {
    gap: 0.15rem;
    padding-right: 0.75rem;
    border-right: 1px solid var(--border);
  }

  nav h2 {
    padding: 0.1rem 0.5rem 0.4rem;
  }

  nav button {
    display: grid;
    padding: 0.35rem 0.5rem;
    border: none;
    background: none;
    text-align: left;
  }

  nav button:hover {
    background: var(--bg);
  }

  nav button[aria-current] {
    background: color-mix(in srgb, var(--accent) 18%, var(--surface));
  }

  small {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }

  .trouble.mild {
    color: var(--eol-4h);
  }

  .wrong small {
    display: block;
    margin-top: 0.25rem;
  }

  summary {
    font-size: 0.9rem;
  }

  nav .below {
    padding-top: 0.4rem;
  }

  nav .note {
    margin-top: auto;
    padding: 0.5rem 0.5rem 0;
  }

  .picked {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 0.75rem;
  }

  /* In sight whichever group in the list was scrolled to and picked. */
  .columns .picked {
    position: sticky;
    top: 0;
    align-self: start;
    padding-top: 0.1rem;
  }

  h3 {
    margin: 0;
    font-size: 0.9rem;
  }
</style>
