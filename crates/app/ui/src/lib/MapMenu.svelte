<script lang="ts">
  // The top bar's Map menu (spec #316 §5, #265). First this map: its name,
  // edited in place, the shared switches "Import EVE-Scout connections" and
  // "Remove expired connections automatically" (#720), each with when it last
  // changed, Copy invite and Leave map…. Any member flips either switch for
  // everyone; Rust retires and restores the imports. Any member renames the
  // map too, except in one with an owner key: there only the owner and the
  // managers do, and the others see the name as text (ADR 0018). Switching the
  // import on applies at once; switching it off asks first (rule 10c), and has
  // no undo. Removing expired connections is the other way round: switching it
  // on asks first if Rust says that any are due. The owner of a gated map is
  // asked again before leaving, when Rust says so (#406). Then other maps:
  // create or join one.
  import { commands, type EveScoutImport, type MapEntry, type RemoveExpired } from "./bindings";
  import { switchAsAnswered, switchAtOnce } from "./atOnce";
  import { clock, useClock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import EditableField from "./EditableField.svelte";
  import { switchText } from "./eveScout";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";
  import { renameWith } from "./mapName";
  import MenuPanel from "./MenuPanel.svelte";
  import { leaveAnywayQuestion } from "./ownership";
  import { removeExpiredQuestion } from "./removeExpired";
  import { onMount, tick } from "svelte";

  let {
    map,
    eveScoutImport,
    removeExpired,
    onError,
    onInfo,
    onOpenDialog,
  }: {
    /** The active map's entry in the `maps` topic. */
    map: MapEntry;
    /** The active map's switch, `null` until its view has arrived. */
    eveScoutImport: EveScoutImport | null;
    /** The same for removing expired connections automatically. */
    removeExpired: RemoveExpired | null;
    onError: (e: unknown) => void;
    onInfo: (message: string) => void;
    /** Opens a dialog; focus goes back to `opener` after it. */
    onOpenDialog: (kind: "create" | "join", opener: HTMLElement) => void;
  } = $props();

  const id = $props.id();
  let toggleButton = $state<HTMLButtonElement>();
  let nameField = $state<HTMLDivElement>();
  let copying = $state(false);
  /** What Rust asked after Leave map, while it is asked. */
  let leaveAnyway = $state.raw<{ message: string; detail: string } | null>(null);
  let leaveAnywayAsker = $state<{ open(): void } | null>(null);

  /** What Rust asked after switching `removeExpired` on, and for which map. */
  let removeAsked = $state.raw<{ message: string; detail?: string; mapId: string } | null>(null);
  let removeAsker = $state<{ open(): void } | null>(null);

  const changed = $derived(eveScoutImport ? switchText(eveScoutImport, clock.now) : null);
  const pushedOn = () => eveScoutImport?.on ?? true;

  const removeChanged = $derived(removeExpired ? switchText(removeExpired, clock.now) : null);
  const pushedRemoveOn = () => removeExpired?.on ?? false;

  onMount(() => useClock());

  // The name field goes when this member may no longer rename the map. The
  // toggle is the control before it, and harmless to what you go on typing:
  // a space on the checkbox after it would switch EVE-Scout off.
  keepFocusWhenHidden(
    () => map.may_rename,
    () => nameField,
    () => toggleButton,
  );

  /** Writes the map's name, unless this member may no longer: some webviews
   * tell a focused field that it lost focus as it is taken away, which
   * commits it, and its draft is to be dropped. */
  async function rename(mapId: string, name: string) {
    if (map.may_rename) await commands.renameMap(mapId, name);
  }

  /** The checkbox changed: on applies at once, off asks first. */
  async function change(checkbox: HTMLInputElement, ask: () => void) {
    if (!checkbox.checked) {
      // It stays on until the question is answered.
      checkbox.checked = true;
      ask();
      return;
    }
    await switchAtOnce(checkbox, pushedOn, () => commands.setEveScoutImport(map.map_id, true), onError);
  }

  /** The checkbox for removing expired connections changed: it applies at
   * once, unless Rust says that switching it on asks first. */
  async function changeRemoveExpired(checkbox: HTMLInputElement) {
    const mapId = map.map_id;
    const on = checkbox.checked;
    let asked = null as ReturnType<typeof removeExpiredQuestion>;
    const write = async () => {
      asked = removeExpiredQuestion(await commands.setRemoveExpired(mapId, on));
      return on && !asked;
    };
    await switchAsAnswered(checkbox, pushedRemoveOn, write, onError);
    if (!asked || map.map_id !== mapId) return;
    removeAsked = { ...asked, mapId };
    await tick();
    removeAsker?.open();
  }

  async function copyInvite(button: HTMLButtonElement) {
    if (copying) return;
    button.focus();
    copying = true;
    try {
      await commands.copyInvite(map.map_id);
      onInfo(
        "Invite copied. Anyone who has it can join the map, so send it only to the people meant to.",
      );
    } catch (e) {
      onError(e);
    } finally {
      copying = false;
    }
  }

  /** Leave map's verb: Rust may ask the owner to confirm once more. */
  async function leave(mapId: string) {
    leaveAnyway = leaveAnywayQuestion(await commands.leaveMap(mapId));
  }

  /** After Leave map's question: ask again, or close the menu. */
  async function afterLeave(close: () => unknown) {
    if (!leaveAnyway) {
      close();
      return;
    }
    await tick();
    leaveAnywayAsker?.open();
  }

  /** Closes the menu, then opens the dialog: not over a name that couldn't
   * be saved, which keeps the menu open. */
  async function openDialog(kind: "create" | "join", close: () => boolean | Promise<boolean>) {
    if (toggleButton && (await close())) onOpenDialog(kind, toggleButton);
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button {...attrs} bind:this={toggleButton}>Map</button>
  {/snippet}
  {#snippet children(close)}
    {@const mapId = map.map_id}
    <MenuPanel label="Map {map.name}" name="map-panel" width="20rem">
      <section aria-label="This map">
        {#key mapId}
          {#if map.may_rename}
            <div bind:this={nameField}>
              <EditableField
                label="Map name"
                value={map.name}
                unavailable={map.arrived ? null : "It can be renamed once the map has arrived."}
                onCommit={renameWith((name) => rename(mapId, name))}
              />
            </div>
          {:else}
            <dl>
              <dt>Map name</dt>
              <dd>{map.name}</dd>
            </dl>
          {/if}
        {/key}
        <FollowUpQuestion
          message="Switch off EVE-Scout for everyone?"
          detail="Every imported connection leaves the map for all members."
          verb="Switch off for everyone"
          danger
          onConfirm={() => commands.setEveScoutImport(mapId, false)}
        >
          {#snippet control(ask)}
            <label class="switch">
              <input
                type="checkbox"
                checked={pushedOn()}
                disabled={eveScoutImport === null}
                onchange={(e) => change(e.currentTarget, ask)}
              />
              Import EVE-Scout connections
            </label>
          {/snippet}
        </FollowUpQuestion>
        {#if changed}
          <p class="changed">{changed}</p>
        {/if}
        <!-- Opened only when Rust asks, in the checkbox's place. -->
        <FollowUpQuestion
          bind:this={removeAsker}
          message={removeAsked?.message ?? ""}
          detail={removeAsked?.detail}
          verb="Remove for everyone"
          busyVerb="Removing…"
          danger
          onConfirm={() => commands.confirmRemoveExpired(removeAsked?.mapId ?? mapId)}
        >
          {#snippet control()}
            <label class="switch">
              <input
                type="checkbox"
                checked={pushedRemoveOn()}
                disabled={removeExpired === null}
                onchange={(e) => changeRemoveExpired(e.currentTarget)}
              />
              Remove expired connections automatically
            </label>
          {/snippet}
        </FollowUpQuestion>
        {#if removeChanged}
          <p class="changed">{removeChanged}</p>
        {/if}
        <div class="actions">
          <!-- aria-disabled, not disabled, while it copies: it keeps focus. -->
          <button
            onclick={(e) => copyInvite(e.currentTarget)}
            disabled={!map.arrived}
            aria-disabled={copying}
            aria-describedby={map.arrived ? undefined : `${id}-no-invite`}
          >
            {copying ? "Copying…" : "Copy invite"}
          </button>
          <FollowUpQuestion
            message="Leave {map.name}?"
            detail="You'll need a new invite to rejoin."
            verb="Leave map"
            busyVerb="Leaving…"
            danger
            onConfirm={() => leave(mapId)}
            onAnswered={() => afterLeave(close)}
            fallback={toggleButton}
          >
            {#snippet control(ask)}
              <button class="danger" onclick={ask}>Leave map…</button>
            {/snippet}
          </FollowUpQuestion>
          <!-- Opened only when Rust asks, in Leave map's place. -->
          <FollowUpQuestion
            bind:this={leaveAnywayAsker}
            message={leaveAnyway?.message ?? ""}
            detail={leaveAnyway?.detail}
            verb="Leave anyway"
            busyVerb="Leaving…"
            danger
            onConfirm={() => commands.leaveMapAnyway(mapId)}
            onAnswered={close}
            fallback={toggleButton}
          >
            {#snippet control()}{/snippet}
          </FollowUpQuestion>
        </div>
        {#if !map.arrived}
          <p class="why" id="{id}-no-invite">You can invite others once the map has arrived.</p>
        {/if}
      </section>
      <section aria-label="Other maps">
        <div class="actions">
          <button onclick={() => openDialog("create", close)}>Create a map…</button>
          <button onclick={() => openDialog("join", close)}>Join a map…</button>
        </div>
      </section>
    </MenuPanel>
  {/snippet}
</DisclosureMenu>

<style>
  /* The name as text, looking as the field in its place does. */
  dl {
    display: grid;
    gap: 0.2rem;
    margin: 0;
  }

  dt {
    color: var(--muted);
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  dd {
    margin: 0;
    padding: 0.3rem calc(0.5rem + 1px);
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .changed {
    margin: -0.25rem 0 0 1.6rem;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .why {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
</style>
