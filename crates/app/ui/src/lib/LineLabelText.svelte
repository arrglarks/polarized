<script lang="ts">
  // The text of a line's label on the map (`lineLabel`), for a connection
  // and the line to an unknown system alike: the ⚠, then the size, in the
  // inferred style when inferred (#258, #259), then the rest.
  import type { LineText } from "./wormhole";

  let { label }: { label: LineText } = $props();
</script>

{#if label.sig}<span class="proto-sig">{label.sig.sig}</span>{#if label.sig.back}<span class="proto-back">{" "}↩{label.sig.back}</span>{/if}{#if label.mark !== "" || label.size !== null || label.rest !== ""}{" · "}{/if}{/if}{#if label.mark !== ""}<span class="warn-mark">{label.mark}</span>{#if label.size !== null || label.rest !== ""}{" "}{/if}{/if}{#if label.size !== null}<span
    class:inferred={label.size.inferred}>{label.size.text}</span
  >{#if label.rest !== ""}{" · "}{/if}{/if}{label.rest}

<style>
  /* PROTOTYPE #805 */
  .proto-sig {
    font-family: ui-monospace, monospace;
    font-weight: 700;
    color: var(--text);
  }

  .proto-back {
    font-family: ui-monospace, monospace;
    color: var(--muted);
    font-weight: 400;
  }

  .warn-mark {
    color: var(--danger);
  }

  /* An inferred size: italic with a dotted underline. */
  .inferred {
    font-style: italic;
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }
</style>
