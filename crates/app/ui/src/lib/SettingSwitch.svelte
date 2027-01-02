<script lang="ts">
  // One setting that is on or off, in the Settings panel: a checkbox that
  // applies at once.
  import { switchAtOnce } from "./atOnce";

  let {
    label,
    on,
    write,
    onError = (e) => {
      throw e;
    },
  }: {
    label: string;
    /** As last pushed, if Rust keeps it. */
    on: boolean;
    write: (on: boolean) => void | Promise<unknown>;
    /** Shows a refusal in the notices. A setting that Rust keeps needs it:
     * only Rust refuses any. */
    onError?: (e: unknown) => void;
  } = $props();

  /** The checkbox keeps focus, which a click doesn't give it in WebKit on
   * macOS, so Esc still closes the panel. */
  function change(checkbox: HTMLInputElement) {
    checkbox.focus();
    const to = checkbox.checked;
    void switchAtOnce(checkbox, () => on, async () => write(to), onError);
  }
</script>

<label>
  <input type="checkbox" checked={on} onchange={(e) => change(e.currentTarget)} />
  {label}
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
</style>
