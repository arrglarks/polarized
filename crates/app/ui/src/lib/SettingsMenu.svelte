<script lang="ts">
  // The top bar's Settings panel (#265): preferences of this installation
  // that no other member sees (GLOSSARY.md, Setting). What a map's members
  // share is in the Map menu. Text size, the theme (#574) and how the main
  // view is arranged (#447) apply and are kept at once. The check for new
  // versions (#474), routes (#620), zKillboard's kills (#504, #506, #508) and
  // reading EVE's logs (#541) are Rust's settings, in the `installation`
  // topic. The About dialog opens from here too (#367).
  import { mapLayout, notificationCorner, panelSide, treeDirection } from "./arrangement";
  import { pickAtOnce, switchAsAnswered, switchAtOnce } from "./atOnce";
  import {
    commands,
    type EveLogs,
    type KillsChoice,
    type KillSettings,
    type RouteSettings,
  } from "./bindings";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import { errorMessage } from "./errors";
  import { logStatusText, permissionText } from "./eveLogs";
  import { rangeText } from "./kills";
  import MenuPanel from "./MenuPanel.svelte";
  import { pressSteps } from "./pressSteps";
  import RouteChoices from "./RouteChoices.svelte";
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
  import { theme } from "./theme";

  let {
    updateCheck,
    routes,
    kills,
    eveLogs,
    onError,
    onOpenAbout,
  }: {
    /** Whether the check for new versions is on, as last pushed. */
    updateCheck: boolean;
    /** The settings routes are chosen by, as last pushed. */
    routes: RouteSettings;
    /** The settings for zKillboard's kills, as last pushed. */
    kills: KillSettings;
    /** The setting for EVE's logs, as last pushed. */
    eveLogs: EveLogs;
    onError: (e: unknown) => void;
    /** Opens the About dialog; focus goes back to `opener` after it. */
    onOpenAbout: (opener: HTMLElement) => void;
  } = $props();

  const logPermission = $derived(permissionText(eveLogs));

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

  /** A checkbox changed: `write` tells Rust, whose push then says what is
   * `pushed`. The checkbox keeps focus, as − and + do. */
  function switchTo(
    checkbox: HTMLInputElement,
    pushed: () => boolean,
    write: (on: boolean) => Promise<unknown>,
  ) {
    checkbox.focus();
    const on = checkbox.checked;
    void switchAtOnce(checkbox, pushed, () => write(on), onError);
  }

  let chooseFolder = $state<HTMLButtonElement>();
  /** Why the last change to EVE's logs was refused, such as for a folder
   * without chat logs. Shown here, as the panel covers the notices: an
   * exception to rule 9. */
  let logRefusal = $state<string | null>(null);
  const refuseLogs = (e: unknown) => (logRefusal = errorMessage(e));

  /** The checkbox for EVE's logs changed. On a Mac, ticking it can open the
   * system's dialog for picking a folder, which the user can cancel. */
  function switchLogs(checkbox: HTMLInputElement) {
    checkbox.focus();
    logRefusal = null;
    const on = checkbox.checked;
    const write = () => commands.setLogReading(on);
    void switchAsAnswered(checkbox, () => eveLogs.read, write, refuseLogs);
  }

  /** "Choose folder…" pressed: the system's dialog opens. Rust's push then
   * says what is read, and a folder without chat logs is refused. */
  async function chooseLogFolder() {
    chooseFolder?.focus();
    logRefusal = null;
    try {
      await commands.chooseLogFolder();
    } catch (e) {
      refuseLogs(e);
    }
  }

  /** The button goes with the chosen folder, so focus moves on first
   * (rule 21). */
  async function useDefaultLogFolders() {
    chooseFolder?.focus();
    logRefusal = null;
    try {
      await commands.useDefaultLogFolders();
    } catch (e) {
      refuseLogs(e);
    }
  }

  const KILLS = {
    label: "Kills from zKillboard",
    options: [
      { value: "Off", label: "Off" },
      { value: "Show", label: "Show" },
      { value: "ShowAndWarn", label: "Show and warn" },
    ],
  } as const;

  const pickKills = (choice: KillsChoice) =>
    pickAtOnce(choice, kills.choice, commands.setKills, onError);

  /** The warning range's − or + pressed. It keeps focus, as the text
   * size's do. */
  function stepRange(event: MouseEvent & { currentTarget: HTMLButtonElement }, by: 1 | -1) {
    event.currentTarget.focus();
    void pressRange(by);
  }

  const pressRange = pressSteps(
    () => kills.warning_range,
    () => kills.max_warning_range,
    commands.setWarningRange,
    (e) => onError(e),
  );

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
      <SettingChoice choice={theme} />
      <SettingChoice choice={panelSide} />
      <SettingChoice choice={notificationCorner} />
      <!-- #688 D54. -->
      <SettingChoice
        choice={mapLayout}
        note={mapLayout.value === "web"
          ? "Fewer crossing lines. Other members may see the map arranged differently."
          : null}
      />
      {#if mapLayout.value === "tree"}
        <SettingChoice choice={treeDirection} />
      {/if}
      <RouteChoices {routes} {onError} />
      <SettingChoice choice={{ setting: KILLS, value: kills.choice, pick: pickKills }} />
      {#if kills.choice === "ShowAndWarn"}
        <div class="setting" role="group" aria-label="Warning range">
          <span>Warning range</span>
          <!-- aria-disabled at the ends, as for the text size. -->
          <div class="stepper">
            <button
              aria-label="Decrease warning range"
              aria-disabled={kills.warning_range === 0}
              onclick={(e) => stepRange(e, -1)}>−</button
            >
            <output class="range" aria-live="polite">{rangeText(kills.warning_range)}</output>
            <button
              aria-label="Increase warning range"
              aria-disabled={kills.warning_range === kills.max_warning_range}
              onclick={(e) => stepRange(e, 1)}>+</button
            >
          </div>
        </div>
        <div class="warn-with" role="group" aria-label="Warn with">
          <span>Warn with</span>
          <div>
            <label class="switch">
              <input type="checkbox" checked disabled aria-describedby="kill-notice-why" />
              Notice on the map
            </label>
            <small id="kill-notice-why">Always on: it shows where the kill was.</small>
          </div>
          <label class="switch">
            <input
              type="checkbox"
              checked={kills.sound}
              onchange={(e) => switchTo(e.currentTarget, () => kills.sound, commands.setKillSound)}
            />
            Sound
          </label>
          <label class="switch">
            <input
              type="checkbox"
              checked={kills.desktop_notification}
              onchange={(e) =>
                switchTo(
                  e.currentTarget,
                  () => kills.desktop_notification,
                  commands.setKillNotification,
                )}
            />
            Desktop notification
          </label>
        </div>
      {/if}
      <div class="eve-logs">
        <label class="switch">
          <input
            type="checkbox"
            checked={eveLogs.read}
            aria-describedby="eve-logs-what eve-logs-status"
            onchange={(e) => switchLogs(e.currentTarget)}
          />
          Map jumps from EVE's logs
        </label>
        <small id="eve-logs-what">
          Reads only system changes from Local chat. CCP doesn't endorse third-party tools.
        </small>
        {#if eveLogs.status}
          <small id="eve-logs-status">
            {logStatusText(eveLogs.status)}
            {#if logPermission}<br />{logPermission}{/if}
          </small>
        {/if}
        {#if logRefusal}
          <p class="trouble" role="alert">{logRefusal}</p>
        {/if}
        <div class="folder">
          <button bind:this={chooseFolder} onclick={chooseLogFolder}>Choose folder…</button>
          {#if eveLogs.can_use_defaults}
            <button onclick={useDefaultLogFolders}>Use the default folders</button>
          {/if}
        </div>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          checked={updateCheck}
          onchange={(e) => switchTo(e.currentTarget, () => updateCheck, commands.setUpdateCheck)}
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

  /* As wide as "Own system", so − and + stay put. */
  output.range {
    min-width: 5.5rem;
  }

  .reset {
    margin-left: auto;
  }

  .warn-with,
  .eve-logs {
    display: grid;
    gap: 0.3rem;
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

  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  small {
    color: var(--muted);
  }

  .about {
    justify-self: start;
  }
</style>
