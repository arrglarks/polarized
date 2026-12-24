<script lang="ts">
  // The top bar's Settings panel (#265): preferences of this installation
  // that no other member sees (GLOSSARY.md, Setting). What a map's members
  // share is in the Map menu. Text size, and how the main view is arranged
  // (#447), apply and are kept at once. The check for new versions (#474)
  // is Rust's setting, in the `installation` topic. The About dialog opens
  // from here too (#367).
  import { notificationCorner, panelSide, treeDirection } from "./arrangement";
  import { switchAtOnce } from "./atOnce";
  import { commands } from "./bindings";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import MenuPanel from "./MenuPanel.svelte";
  import SettingChoice from "./SettingChoice.svelte";
  import {
    applyTextSize,
    DEFAULT_TEXT_SIZE,
    loadTextSize,
    MAX_TEXT_SIZE,
    MIN_TEXT_SIZE,
    saveTextSize,
    stepTextSize,
  } from "./textSize";

  import SettingsKills from "../prototype-kills/SettingsKills.svelte"; // PROTOTYPE (#390)

  let {
    updateCheck,
    onError,
    onOpenAbout,
  }: {
    /** Whether the check for new versions is on, as last pushed. */
    updateCheck: boolean;
    onError: (e: unknown) => void;
    /** Opens the About dialog; focus goes back to `opener` after it. */
    onOpenAbout: (opener: HTMLElement) => void;
  } = $props();

  let gear = $state<HTMLButtonElement>();
  let size = $state(loadTextSize());
  let larger = $state<HTMLButtonElement>();

  function setSize(next: number) {
    if (next === size) return;
    size = next;
    applyTextSize(size);
    saveTextSize(size);
  }

  /** − or + pressed. It keeps focus, which a click doesn't give a button in
   * WebKit on macOS, so Esc still closes the panel. */
  function step(event: MouseEvent & { currentTarget: HTMLButtonElement }, direction: 1 | -1) {
    event.currentTarget.focus();
    setSize(stepTextSize(size, direction));
  }

  /** Back to 100%. The button goes with it, so focus moves on first (rule 21). */
  function reset() {
    larger?.focus();
    setSize(DEFAULT_TEXT_SIZE);
  }

  /** The checkbox changed. It keeps focus, as − and + do. */
  function switchUpdateCheck(checkbox: HTMLInputElement) {
    checkbox.focus();
    const on = checkbox.checked;
    void switchAtOnce(checkbox, () => updateCheck, () => commands.setUpdateCheck(on), onError);
  }

  /** Closes the panel, then opens the dialog. */
  async function openAbout(close: () => boolean | Promise<boolean>) {
    if (gear && (await close())) onOpenAbout(gear);
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button {...attrs} bind:this={gear} class="gear" aria-label="Open settings" title="Settings">
      <!-- Lucide's "settings" (see THIRD_PARTY_NOTICES). -->
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path
          d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"
        />
        <circle cx="12" cy="12" r="3" />
      </svg>
    </button>
  {/snippet}
  {#snippet children(close)}
    <MenuPanel label="Settings" name="settings-panel" width="18rem">
      <h2>Settings</h2>
      <div class="setting" role="group" aria-label="Text size">
        <span>Text size</span>
        <!-- aria-disabled, not disabled, at the ends of the range: the press
             that gets there keeps focus on its button. -->
        <div class="stepper">
          <button
            aria-label="Decrease text size"
            aria-disabled={size === MIN_TEXT_SIZE}
            onclick={(e) => step(e, -1)}>−</button
          >
          <output aria-live="polite">{size}%</output>
          <button
            bind:this={larger}
            aria-label="Increase text size"
            aria-disabled={size === MAX_TEXT_SIZE}
            onclick={(e) => step(e, 1)}>+</button
          >
        </div>
        {#if size !== DEFAULT_TEXT_SIZE}
          <button class="reset" onclick={reset}>Reset to {DEFAULT_TEXT_SIZE}%</button>
        {/if}
      </div>
      <SettingChoice choice={panelSide} />
      <SettingChoice choice={notificationCorner} />
      <SettingChoice choice={treeDirection} />
      <SettingsKills />
      <label class="switch">
        <input
          type="checkbox"
          checked={updateCheck}
          onchange={(e) => switchUpdateCheck(e.currentTarget)}
        />
        Check for new versions
      </label>
      <button class="about" onclick={() => openAbout(close)}>About Polarized…</button>
    </MenuPanel>
  {/snippet}
</DisclosureMenu>

<style>
  .gear {
    padding-inline: 0.5rem;
  }

  svg {
    display: block;
    width: 1.2rem;
    height: 1.2rem;
  }

  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .stepper button[aria-disabled="true"] {
    opacity: 0.5;
    cursor: default;
  }

  output {
    min-width: 3.2rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .reset {
    margin-left: auto;
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .about {
    justify-self: start;
  }
</style>
