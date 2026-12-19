<script lang="ts">
  // A class as a chip in its colour (#351). The text stays, so the colour is
  // never the only cue.
  import { classColour } from "./classColour";

  let {
    cls,
    text = cls ?? "?",
    title,
  }: {
    cls: string | null;
    /** What the chip says: the class, unless told otherwise. */
    text?: string;
    title?: string;
  } = $props();
</script>

<span class="class-tag" style:--class-colour={classColour(cls)} {title}>{text}</span>
