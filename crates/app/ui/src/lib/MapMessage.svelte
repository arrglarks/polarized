<script lang="ts">
  // What the member is told while the map takes long to arrange (#688 D29).
  // It is on the page before there is a message, so that each is announced
  // as it comes, and lets clicks through, as the map stays usable.
  let { text }: { text: string | null } = $props();
</script>

<p class="message" aria-live="polite">{text ?? ""}</p>

<style>
  p.message {
    margin: 0;
    max-width: 100%;
    color: var(--muted);
    pointer-events: none;
  }

  p.message:not(:empty) {
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }
</style>
