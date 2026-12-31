<script lang="ts">
  // Settings' group "EVE's logs": reading them, and from where (#541, #554).
  import { switchAsAnswered } from "./atOnce";
  import { commands, type EveLogs } from "./bindings";
  import { errorMessage } from "./errors";
  import { logStatusText, logTrouble, permissionText } from "./eveLogs";

  let {
    eveLogs,
    refusal = $bindable(),
  }: {
    /** As last pushed. */
    eveLogs: EveLogs;
    /** Why the last change was refused, such as for a folder without chat
     * logs. Shown here, as the panel covers the notices: an exception to
     * rule 9. */
    refusal: string | null;
  } = $props();

  const permission = $derived(permissionText(eveLogs));
  let chooseFolder = $state<HTMLButtonElement>();
  const refuse = (e: unknown) => (refusal = errorMessage(e));

  /** The checkbox changed. On a Mac, ticking it can open the system's dialog
   * for picking a folder, which the user can cancel. */
  function change(checkbox: HTMLInputElement) {
    checkbox.focus();
    refusal = null;
    const on = checkbox.checked;
    const write = () => commands.setLogReading(on);
    void switchAsAnswered(checkbox, () => eveLogs.read, write, refuse);
  }

  /** "Choose folder…" pressed: the system's dialog opens. Rust's push then
   * says what is read, and a folder without chat logs is refused. */
  async function choose() {
    chooseFolder?.focus();
    refusal = null;
    try {
      await commands.chooseLogFolder();
    } catch (e) {
      refuse(e);
    }
  }

  /** The button goes with the chosen folder, so focus moves on first
   * (rule 21). */
  async function useDefaults() {
    chooseFolder?.focus();
    refusal = null;
    try {
      await commands.useDefaultLogFolders();
    } catch (e) {
      refuse(e);
    }
  }
</script>

<div class="eve-logs">
  <label>
    <input
      type="checkbox"
      checked={eveLogs.read}
      aria-describedby="eve-logs-what eve-logs-status"
      onchange={(e) => change(e.currentTarget)}
    />
    Map jumps from EVE's logs
  </label>
  <small id="eve-logs-what">
    Reads only system changes from Local chat. CCP doesn't endorse third-party tools.
  </small>
  {#if eveLogs.status}
    <small id="eve-logs-status" class:trouble={logTrouble(eveLogs.status) !== null}>
      {logStatusText(eveLogs.status)}
      {#if permission}<br />{permission}{/if}
    </small>
  {/if}
  {#if refusal}
    <p class="trouble" role="alert">{refusal}</p>
  {/if}
  <div class="folder">
    <button bind:this={chooseFolder} onclick={choose}>Choose folder…</button>
    {#if eveLogs.can_use_defaults}
      <button onclick={useDefaults}>Use the default folders</button>
    {/if}
  </div>
</div>

<style>
  .eve-logs {
    display: grid;
    gap: 0.5rem;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  small {
    color: var(--muted);
  }

  .trouble {
    margin: 0;
    color: var(--danger);
  }

  .folder {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
</style>
