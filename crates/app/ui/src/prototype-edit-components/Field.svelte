<script lang="ts">
  // PROTOTYPE (#299): the editable field. Edits in place: Enter (or
  // Cmd/Ctrl+Enter when multi-line) or leaving commits, Esc puts the old
  // value back, a failed commit keeps your text, a peer's change shows as a
  // note over your edit.
  let {
    label,
    value,
    multiline = false,
    placeholder = "",
    onCommit,
    onEditing,
    log,
  }: {
    label: string;
    value: string;
    multiline?: boolean;
    placeholder?: string;
    onCommit: (v: string) => Promise<string | null>;
    onEditing?: (on: boolean) => void;
    log: (s: string) => void;
  } = $props();

  let focused = $state(false);
  let base = $state(""); // the value when you started editing
  let draft = $state("");
  let error = $state<string | null>(null);
  let peer = $state<string | null>(null);
  let busy = $state(false);
  const uid = `f${Math.random().toString(36).slice(2, 8)}`;
  let el = $state<HTMLInputElement | HTMLTextAreaElement>();

  const dirty = $derived(draft !== base);
  // Editing = you're in it, or a failed commit is still holding your text.
  const editing = $derived(focused || error !== null);

  $effect(() => onEditing?.(editing && dirty));

  // A push arrives.
  $effect.pre(() => {
    const v = value;
    if (!editing) {
      base = v;
      draft = v;
      peer = null;
    } else if (v !== base) {
      if (draft === base) {
        base = v;
        draft = v;
      } else {
        peer = v;
      }
    }
  });

  async function commit(how: string) {
    if (!dirty || busy) return;
    busy = true;
    const err = await onCommit(draft);
    busy = false;
    if (err) {
      error = err;
      log(`${label}: commit (${how}) refused, kept your text`);
    } else {
      log(`${label}: committed "${draft}" (${how})`);
      base = draft;
      error = null;
      peer = null;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (dirty) {
        draft = base;
        error = null;
        peer = null;
        log(`${label}: Esc put the old value back`);
        e.stopPropagation();
        e.preventDefault();
      } else {
        log(`${label}: Esc passed up (unchanged)`);
      }
      return;
    }
    if (e.key === "Enter") {
      if (multiline && !(e.metaKey || e.ctrlKey)) return;
      e.preventDefault();
      commit(multiline ? "Cmd/Ctrl+Enter" : "Enter");
    }
  }

  function useTheirs() {
    if (peer === null) return;
    base = peer;
    draft = peer;
    peer = null;
    error = null;
    log(`${label}: used the peer's value`);
    el?.focus();
  }
</script>

<div class="field" class:dirty class:error={!!error}>
<label class="lab">
  <span class="label">{label}</span>
  {#if multiline}
    <textarea
      bind:this={el}
      bind:value={draft}
      aria-describedby="{uid}-note {uid}-err"
      rows="3"
      {placeholder}
      onfocus={() => (focused = true)}
      onblur={() => {
        focused = false;
        commit("left the field");
      }}
      {onkeydown}
    ></textarea>
  {:else}
    <input
      bind:this={el}
      bind:value={draft}
      aria-describedby="{uid}-note {uid}-err"
      {placeholder}
      onfocus={() => (focused = true)}
      onblur={() => {
        focused = false;
        commit("left the field");
      }}
      {onkeydown}
    />
  {/if}
</label>
  {#if peer !== null}
    <span class="note" id="{uid}-note" role="status">
      A peer changed this to “{peer}”.
      <button type="button" class="link" onmousedown={(e) => e.preventDefault()} onclick={useTheirs}>
        Use theirs
      </button>
    </span>
  {/if}
  {#if error}
    <span class="err" id="{uid}-err" role="alert">{error}</span>
  {/if}
</div>
