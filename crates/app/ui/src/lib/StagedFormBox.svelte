<!--
  The staged form box (spec #316 §1.5; ADR 0016 rules 3, 19): a titled box
  that creates something whose fields must be set together. It applies
  nothing until its verb is pressed. Opening it focuses its first field;
  Enter in a single-line field presses the verb; Esc clears a field you've
  typed in, and from an empty one cancels. After Cancel or a success, focus
  goes back to `opener`. A refusal keeps what you typed and shows the error
  under the fields, tied to the field it is about, which takes focus.
  Logic lives in `stagedForm.svelte.ts`.
-->
<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";
  import { StagedForm } from "./stagedForm.svelte";

  let {
    title,
    verb,
    opener,
    onApply,
    onClose,
    errorField,
    children,
  }: {
    title: string;
    /** The verb on the primary button, such as "Add". */
    verb: string;
    /** The button that opened the box: focus goes back to it. */
    opener: HTMLElement | undefined;
    /** Applies the form; a rejection keeps it open with the error. */
    onApply: () => Promise<unknown>;
    /** Takes the box away, after Cancel or a success. */
    onClose: () => void;
    /** The `name` of the field a refusal is about; the first field if not given. */
    errorField?: string;
    /** The fields, each a labelled `input`, `select` or `textarea`. */
    children: Snippet;
  } = $props();

  const id = $props.id();
  let box = $state<HTMLFormElement>();

  async function close() {
    onClose();
    await tick();
    opener?.focus();
  }

  // svelte-ignore state_referenced_locally
  const staged = new StagedForm(() => onApply(), { done: close, cancel: close });

  function fields(): HTMLElement[] {
    return [...(box?.querySelectorAll<HTMLElement>("input, select, textarea") ?? [])];
  }

  /** The field a refusal is about. */
  function failedField(): HTMLElement | undefined {
    const all = fields();
    return all.find((f) => errorField && f.getAttribute("name") === errorField) ?? all[0];
  }

  onMount(() => {
    fields()[0]?.focus();
  });

  // Ties the error to its field while it shows, and moves focus there.
  $effect(() => {
    if (staged.failure === null) return;
    const field = failedField();
    if (!field) return;
    field.setAttribute("aria-describedby", `${id}-error`);
    field.setAttribute("aria-invalid", "true");
    field.focus();
    return () => {
      field.removeAttribute("aria-describedby");
      field.removeAttribute("aria-invalid");
    };
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    staged.submit();
  }
</script>

<!-- The keys belong to its fields; the form only gathers them (rule 19). -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
  class="staged"
  aria-labelledby="{id}-title"
  novalidate
  bind:this={box}
  onsubmit={submit}
  onkeydown={staged.keydown}
>
  <p class="title" id="{id}-title">{title}</p>
  <div class="fields">
    {@render children()}
  </div>
  {#if staged.failure !== null}
    <p class="failure" id="{id}-error" role="alert">{staged.failure}</p>
  {/if}
  <div class="buttons">
    <button type="button" onclick={() => staged.cancel()}>Cancel</button>
    <button type="submit" class="primary" disabled={staged.busy}>{verb}</button>
  </div>
</form>

<style>
  /* Variant B of the prototype (#299). */
  .staged {
    display: grid;
    gap: 0.45rem;
    margin: 0.3rem 0;
    padding: 0.6rem;
    border: 1px solid var(--accent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 6%, var(--surface));
  }

  .title {
    margin: 0;
    font-weight: 600;
    font-size: 0.9rem;
  }

  .fields {
    display: grid;
    gap: 0.3rem;
  }

  .fields :global(label) {
    display: grid;
    gap: 0.15rem;
    font-size: 0.85rem;
  }

  .fields :global(input),
  .fields :global(select),
  .fields :global(textarea) {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: inherit;
  }

  .fields :global([aria-invalid="true"]) {
    border-color: var(--danger);
  }

  .failure {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.4rem;
  }
</style>
