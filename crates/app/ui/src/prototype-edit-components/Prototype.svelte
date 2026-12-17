<script lang="ts">
  // PROTOTYPE (#299), throwaway: never merged to main.
  // The shared edit components from the decisions on map #263, in a mock of
  // the app: editable field, staged form box, action with its argument,
  // follow-up question (inline confirmation, RemovalBar), undo toast, dialog
  // shell, disclosure menu, button and choice styles. Three variants differ
  // in how the components look and where a question appears; the behaviour
  // is the same in all three. Nothing is persisted.
  import { tick } from "svelte";
  import Field from "./Field.svelte";
  import Ask from "./Ask.svelte";
  import Switcher from "./Switcher.svelte";

  // ── Variants ──────────────────────────────────────────────────────────
  const variants = [
    { key: "A", name: "Plain fields · question under its control · toast bottom-centre" },
    { key: "B", name: "Quiet fields · question replaces its control · toast by the panel" },
    { key: "C", name: "Labels beside fields · question as a bar atop its surface · toast top" },
  ];
  let variant = $state(new URLSearchParams(location.search).get("variant") ?? "A");
  function setVariant(k: string) {
    variant = k;
    const u = new URL(location.href);
    u.searchParams.set("variant", k);
    history.replaceState(null, "", u);
  }

  // ── The mock map ──────────────────────────────────────────────────────
  type Sig = { id: string; group: string; type: string; claimedBy?: string };
  type Sys = { id: string; name: string; label: string; notes: string; pinned: boolean; sigs: Sig[] };
  let systems = $state<Sys[]>([
    {
      id: "jita",
      name: "Jita",
      label: "staging",
      notes: "",
      pinned: true,
      sigs: [
        { id: "ABC-123", group: "Wormhole", type: "K162", claimedBy: "J123456" },
        { id: "DEF-456", group: "Data", type: "" },
        { id: "GHI-789", group: "Relic", type: "" },
      ],
    },
    { id: "j123456", name: "J123456", label: "", notes: "C3, static HS", pinned: false, sigs: [] },
    { id: "amarr", name: "Amarr", label: "", notes: "", pinned: true, sigs: [] },
  ]);
  let conn = $state({ life: "", mass: "", collapsed: false, hole: "ABC-123" });
  let mapName = $state("Wormhole Ops");
  let scoutOn = $state(true);
  let chars = $state([
    { name: "Arrg Larks", on: true },
    { name: "Alt Larks", on: false },
  ]);

  let selected = $state<string | null>("jita");
  const sys = $derived(systems.find((s) => s.id === selected) ?? null);

  // ── Prototype controls and readout ────────────────────────────────────
  let failNext = $state(false);
  let logLines = $state<string[]>([]);
  let focusName = $state("body");
  let announce = $state("");
  const log = (s: string) => (logLines = [`${new Date().toLocaleTimeString()} ${s}`, ...logLines].slice(0, 60));

  // Every map write goes through here, so "next write fails" works anywhere.
  async function write(desc: string, apply: () => void): Promise<string | null> {
    await new Promise((r) => setTimeout(r, 120));
    if (failNext) {
      failNext = false;
      log(`✗ write refused: ${desc}`);
      return "Couldn't save: the map refused the change (simulated).";
    }
    apply();
    log(`✓ wrote ${desc}`);
    return null;
  }

  let notice = $state<string | null>(null);

  // ── Jump while editing (rule 6) ───────────────────────────────────────
  let editing = $state<Record<string, boolean>>({});
  const anyEditing = $derived(Object.values(editing).some(Boolean));
  let pendingSelect = $state<string | null>(null);
  const setEditing = (key: string) => (on: boolean) => (editing[key] = on);
  $effect(() => {
    if (!anyEditing && pendingSelect) {
      log(`panel swapped to ${pendingSelect} now the edit has ended`);
      selected = pendingSelect;
      pendingSelect = null;
    }
  });
  function jump() {
    const to = selected === "amarr" ? "jita" : "amarr";
    log(`your character jumped: Rust selection → ${to}`);
    if (anyEditing) {
      pendingSelect = to;
      log("panel waits: a field is being edited");
    } else selected = to;
  }
  function peerEditsLabel() {
    const s = systems.find((x) => x.id === "jita")!;
    s.label = s.label === "peer-label" ? "peer-label-2" : "peer-label";
    log(`peer pushed Jita label = "${s.label}"`);
  }

  // ── Focus (rule 14) ───────────────────────────────────────────────────
  async function focusFirst(...cands: (Element | null | undefined | (() => Element | null))[]) {
    await tick();
    for (const c of cands) {
      const el = typeof c === "function" ? c() : c;
      if (el && el.isConnected) {
        (el as HTMLElement).focus();
        return;
      }
    }
  }
  const byId = (id: string) => () => document.getElementById(id);

  // ── Undo toast (one slot) ─────────────────────────────────────────────
  let undo = $state<{ message: string; restore: () => void } | null>(null);
  let remaining = $state(0);
  let hover = $state(false);
  let focusIn = $state(false);
  function offerUndo(message: string, restore: () => void) {
    if (undo) log(`undo slot replaced ("${undo.message}" dropped)`);
    undo = { message, restore };
    remaining = 15;
    announce = message;
  }
  $effect(() => {
    if (!undo) return;
    const t = setInterval(() => {
      if (hover || focusIn) return;
      remaining = Math.max(0, remaining - 0.25);
      if (remaining === 0) {
        log(`toast timed out, undo record dropped`);
        undo = null;
      }
    }, 250);
    return () => clearInterval(t);
  });
  function runUndo(how: string) {
    if (!undo) return;
    undo.restore();
    log(`↶ undid "${undo.message}" (${how})`);
    announce = `Undone: ${undo.message}`;
    undo = null;
  }
  function dismissToast() {
    log("toast dismissed, record dropped");
    undo = null;
  }

  // ── Window shortcuts with the one filter (rule 16) ────────────────────
  function ignoreShortcut(e: KeyboardEvent): string | null {
    const t = e.target as HTMLElement;
    if (e.defaultPrevented) return "already handled";
    if (t.closest("input, textarea, select, [contenteditable]")) return "target is a field";
    if (t.closest(".nokey")) return "inside .nokey";
    if (document.querySelector("dialog[open]")) return "a modal dialog is open";
    return null;
  }
  function onWindowKey(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && (e.key === "z" || e.key === "Z") && !e.shiftKey) {
      const why = ignoreShortcut(e);
      if (why) return log(`Cmd/Ctrl+Z left to the field (${why})`);
      e.preventDefault();
      if (undo) runUndo("Cmd/Ctrl+Z");
      else log("Cmd/Ctrl+Z: no toast, nothing to undo");
    }
    if (mod && e.key === "v") {
      const why = ignoreShortcut(e);
      log(why ? `paste ignored (${why})` : "paste → would go to the map");
    }
  }

  // ── Follow-up questions: one at a time ────────────────────────────────
  type AskKey = string;
  let ask = $state<AskKey | null>(null);
  let askOpener: HTMLElement | null = null;
  let askFallback: (() => Element | null)[] = [];
  let removalChoice = $state(0);
  function openAsk(key: AskKey, e: Event, ...fallback: (() => Element | null)[]) {
    if (ask) log(`question "${ask}" cancelled: another opened`);
    ask = key;
    askOpener = e.currentTarget as HTMLElement;
    askFallback = fallback;
    removalChoice = 0;
    log(`question opened: ${key}`);
  }
  function closeAsk(how: string, ...override: (() => Element | null)[]) {
    log(`question ${ask}: ${how}`);
    ask = null;
    focusFirst(...override, askOpener, ...askFallback);
  }

  // ── Menus (disclosures) ───────────────────────────────────────────────
  let openMenu = $state<string | null>(null);
  function toggleMenu(m: string) {
    if (openMenu && openMenu !== m) closeMenu(false);
    openMenu = openMenu === m ? null : m;
  }
  function closeMenu(refocus: boolean) {
    const m = openMenu;
    if (!m) return;
    // A field being edited in the menu (Rename) commits on close.
    const a = document.activeElement as HTMLElement | null;
    if (a?.closest(`#menu-${m}`)) a.blur();
    if (ask && document.getElementById(`menu-${m}`)?.querySelector(".ask")) {
      log(`question ${ask}: cancelled (its control went away)`);
      ask = null;
    }
    openMenu = null;
    if (refocus) focusFirst(byId(`toggle-${m}`));
  }
  function menuKey(m: string) {
    return (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        log(`Esc closed the ${m} menu`);
        closeMenu(true);
      }
    };
  }
  function onWindowPointer(e: PointerEvent) {
    if (openMenu && !(e.target as HTMLElement).closest(".menuwrap")) closeMenu(false);
  }

  // ── Panel ─────────────────────────────────────────────────────────────
  function closePanel(how: string) {
    const id = selected;
    log(`panel closed (${how}), selection cleared`);
    selected = null;
    focusFirst(byId(`card-${id}`), byId("canvas"));
  }
  function panelKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      closePanel("Esc");
    }
  }
  function cardKey(id: string) {
    return (e: KeyboardEvent) => {
      if (e.key === "Escape" && selected === id) {
        e.stopPropagation();
        closePanel("Esc on its card");
      }
    };
  }

  // ── Signatures ────────────────────────────────────────────────────────
  async function setGroup(s: Sys, sig: Sig, el: HTMLSelectElement) {
    const old = sig.group;
    const v = el.value;
    const err = await write(`${sig.id} group = ${v}`, () => (sig.group = v));
    if (err) {
      el.value = old;
      notice = err;
    }
  }
  async function removeSig(s: Sys, sig: Sig, e: Event) {
    if (sig.claimedBy) return openAsk(`removal:${sig.id}`, e, byId(`sigs-${s.id}`));
    const i = s.sigs.indexOf(sig);
    const err = await write(`delete ${sig.id}`, () => s.sigs.splice(i, 1));
    if (err) return (notice = err);
    const copy = $state.snapshot(sig);
    offerUndo(`Deleted signature ${sig.id}`, () => s.sigs.splice(i, 0, copy));
    focusFirst(
      byId(`rm-${s.sigs[i]?.id}`),
      byId(`rm-${s.sigs[i - 1]?.id}`),
      byId(`sigs-${s.id}`),
    );
  }
  const removalOptions = [
    { chip: "Both sides", q: "Remove 3 systems?", d: "Removes J123456, its two neighbours and the connection.", verb: "Remove" },
    { chip: "Keep J123456", q: "Remove the connection?", d: "J123456 stays on the map, unconnected.", verb: "Remove" },
    { chip: "Keep the hole", q: "Set ABC-123 back to unknown?", d: "The connection becomes an Unknown system.", verb: "Set back to unknown" },
  ];
  async function confirmRemoval(s: Sys, sig: Sig) {
    const o = removalOptions[removalChoice];
    const i = s.sigs.indexOf(sig);
    const err = await write(`removal of ${sig.id}: ${o.chip} (one call)`, () => s.sigs.splice(i, 1));
    if (err) return (notice = err);
    const copy = $state.snapshot(sig);
    offerUndo(o.verb === "Remove" ? (removalChoice === 0 ? "Removed 3 systems" : "Removed the connection") : `Set ${sig.id} back to unknown`, () => s.sigs.splice(i, 0, copy));
    closeAsk("confirmed", byId(`rm-${s.sigs[i]?.id}`), byId(`sigs-${s.id}`));
  }

  // Staged form: Add signature
  let adding = $state(false);
  let addOpener: HTMLElement | null = null;
  let add = $state({ id: "", group: "Wormhole", type: "" });
  let addError = $state<string | null>(null);
  let addBusy = $state(false);
  function openAdd(e: Event) {
    addOpener = e.currentTarget as HTMLElement;
    add = { id: "", group: "Wormhole", type: "" };
    addError = null;
    adding = true;
    focusFirst(byId("add-id"));
  }
  function cancelAdd(how: string) {
    log(`Add signature cancelled (${how})`);
    adding = false;
    focusFirst(addOpener);
  }
  async function submitAdd(s: Sys) {
    if (addBusy) return;
    const id = add.id.trim().toUpperCase();
    if (!/^[A-Z]{3}-\d{3}$/.test(id)) {
      addError = "An ID looks like ABC-123.";
      return focusFirst(byId("add-id"));
    }
    if (s.sigs.some((x) => x.id === id)) {
      addError = `${s.name} already has ${id}. Edit it on its row.`;
      log(`Add refused: ${id} exists (no silent overwrite)`);
      return focusFirst(byId("add-id"));
    }
    addBusy = true;
    const err = await write(`add ${id} (${add.group}${add.type ? ", " + add.type : ""}) in one call`, () =>
      s.sigs.push({ id, group: add.group, type: add.type }),
    );
    addBusy = false;
    if (err) {
      addError = err;
      return focusFirst(byId("add-id"));
    }
    announce = `Added signature ${id}`;
    adding = false;
    focusFirst(addOpener);
  }
  function stagedKey(e: KeyboardEvent) {
    const t = e.target as HTMLInputElement;
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      if (t.tagName === "INPUT" && t.value) {
        t.value = "";
        t.dispatchEvent(new Event("input"));
        log("Esc cleared the field (its old value is empty)");
      } else cancelAdd("Esc on an empty field");
    }
    if (e.key === "Enter" && t.tagName !== "BUTTON") {
      e.preventDefault();
      submitAdd(sys!);
    }
  }

  // ── Connection ────────────────────────────────────────────────────────
  async function report(kind: string) {
    const before = $state.snapshot(conn);
    const set: Record<string, () => void> = {
      "EOL 4h": () => (conn.life = "EOL 4h"),
      "EOL 1h": () => (conn.life = "EOL 1h"),
      "Mass reduced": () => (conn.mass = "mass reduced"),
      "Mass critical": () => (conn.mass = "mass critical"),
      Collapsed: () => (conn.collapsed = true),
    };
    const err = await write(`Jita → J123456: ${kind}`, set[kind]);
    if (err) return (notice = err);
    const restore = () => Object.assign(conn, before);
    if (kind === "Collapsed") offerUndo("Marked Jita → J123456 collapsed", restore);
    else if (kind.startsWith("Mass")) offerUndo(`Reported Jita → J123456 ${kind.toLowerCase()}`, restore);
  }
  let whichHole = $state("ABC-123");
  async function keepHole() {
    const before = conn.hole;
    const v = whichHole;
    const err = await write(`conflict: keep ${v}`, () => (conn.hole = v));
    if (err) return (notice = err);
    offerUndo(`Kept ${v} as the hole to J123456`, () => (conn.hole = before));
  }
  async function togglePin(s: Sys) {
    const was = s.pinned;
    const err = await write(`${s.name} pinned = ${!was}`, () => (s.pinned = !was));
    if (err) return (notice = err);
    if (was) offerUndo(`Unpinned ${s.name}`, () => (s.pinned = true));
  }

  // ── Busy commands ─────────────────────────────────────────────────────
  let copying = $state(false);
  async function copyInvite() {
    copying = true;
    await new Promise((r) => setTimeout(r, 1200));
    copying = false;
    announce = "Invite copied";
    log("invite copied");
  }

  // ── Dialog shell: Create a map ────────────────────────────────────────
  let dialogEl = $state<HTMLDialogElement>();
  let dlg = $state({ name: "", policy: "Anyone with the invite", busy: false, error: "" });
  let dlgOpener: string = "toggle-map";
  function openCreate(openerId: string) {
    dlgOpener = openerId;
    closeMenu(false);
    dlg = { name: "", policy: "Anyone with the invite", busy: false, error: "" };
    dialogEl?.showModal();
    focusFirst(byId("dlg-name"));
  }
  function closeDialog(how: string) {
    log(`Create dialog closed (${how})`);
    dialogEl?.close();
    focusFirst(byId(dlgOpener), byId("toggle-map"));
  }
  async function submitCreate() {
    if (!dlg.name.trim()) {
      dlg.error = "Give the map a name.";
      return focusFirst(byId("dlg-name"));
    }
    dlg.busy = true;
    dlg.error = "";
    await new Promise((r) => setTimeout(r, 1500));
    if (failNext) {
      failNext = false;
      dlg.busy = false;
      dlg.error = "Couldn't create the map: the relay didn't answer (simulated).";
      log("Create failed; dialog stays open with the error");
      return focusFirst(byId("dlg-name"));
    }
    log(`created map "${dlg.name}"`);
    dlg.busy = false;
    closeDialog("created");
  }

  // ── Style sheet controls ──────────────────────────────────────────────
  let sheetBusy = $state(false);
  let sheetChip = $state(0);
  let sheetOption = $state(0);
</script>

<svelte:window onkeydown={onWindowKey} onpointerdown={onWindowPointer} />
<svelte:document
  onfocusin={(e) => {
    const t = e.target as HTMLElement;
    focusName = `${t.tagName.toLowerCase()}${t.id ? "#" + t.id : ""}${t.getAttribute("aria-label") ? ` "${t.getAttribute("aria-label")}"` : t.textContent?.trim() ? ` "${t.textContent.trim().slice(0, 30)}"` : ""}`;
  }}
  onfocusout={() =>
    setTimeout(() => {
      if (document.activeElement === document.body) focusName = "⚠ body";
    })}
/>

<div class="proto v-{variant}">
  <div class="app">
    <!-- ── Header with three disclosure menus ── -->
    <header>
      <strong>Polarized</strong>
      <div class="menuwrap" onkeydown={menuKey("map")} role="presentation">
        <button id="toggle-map" aria-expanded={openMenu === "map"} aria-controls="menu-map" onclick={() => toggleMenu("map")}>
          {mapName} ▾
        </button>
        {#if openMenu === "map"}
          <div class="menu" id="menu-map">
            <Field label="Map name" value={mapName} {log} onEditing={setEditing("rename")} onCommit={(v) => write(`map name = "${v}"`, () => (mapName = v))} />
            <hr />
            <button class="item" id="mi-create" onclick={() => openCreate("toggle-map")}>Create a map…</button>
            <button class="item" onclick={() => openCreate("toggle-map")}>Join a map…</button>
            <hr />
            <div class="asks-at">
              <p class="small">EVE-Scout import: <strong>{scoutOn ? "on" : "off"}</strong></p>
              {#if !(variant === "B" && ask === "scout")}
                {#if scoutOn}
                  <button id="scout-toggle" onclick={(e) => openAsk("scout", e)}>Switch off…</button>
                {:else}
                  <button id="scout-toggle" onclick={() => write("EVE-Scout on", () => (scoutOn = true))}>Switch on</button>
                {/if}
              {/if}
              {#if ask === "scout"}
                <Ask
                  message="Switch off EVE-Scout for everyone?"
                  detail="Every member's map loses its EVE-Scout connections."
                  actions={[{ label: "Switch off for everyone", danger: true, run: async () => { await write("EVE-Scout off", () => (scoutOn = false)); closeAsk("confirmed", byId("scout-toggle")); } }]}
                  onCancel={() => closeAsk("cancelled")}
                />
              {/if}
            </div>
          </div>
        {/if}
      </div>

      <div class="menuwrap" onkeydown={menuKey("peers")} role="presentation">
        <button id="toggle-peers" aria-expanded={openMenu === "peers"} onclick={() => toggleMenu("peers")}>Peers ▾</button>
        {#if openMenu === "peers"}
          <div class="menu" id="menu-peers">
            <ul class="plain"><li>● Arrg Larks (you)</li><li>● Kestrel</li><li>○ Vex (away)</li></ul>
            <button onclick={copyInvite} disabled={copying}>{copying ? "Copying…" : "Copy invite"}</button>
            <hr />
            <div class="asks-at">
              {#if !(variant === "B" && ask === "leave")}
                <button class="danger" onclick={(e) => openAsk("leave", e)}>Leave map…</button>
              {/if}
              {#if ask === "leave"}
                <Ask
                  message="Leave {mapName}? You'll need a new invite to rejoin."
                  actions={[{ label: "Leave map", danger: true, run: () => { log("left the map (stub)"); closeAsk("confirmed", byId("toggle-peers")); } }]}
                  onCancel={() => closeAsk("cancelled", byId("toggle-peers"))}
                />
              {/if}
            </div>
          </div>
        {/if}
      </div>

      <div class="menuwrap" onkeydown={menuKey("chars")} role="presentation">
        <button id="toggle-chars" aria-expanded={openMenu === "chars"} onclick={() => toggleMenu("chars")}>Characters ▾</button>
        {#if openMenu === "chars"}
          <div class="menu" id="menu-chars">
            {#each chars as c, ci (c.name)}
              <div class="asks-at charrow">
                <div class="row">
                  <span class="grow">{c.name} <span class="muted">· {c.on ? "on" : "off"}</span></span>
                  {#if !(variant === "B" && (ask === `share:${c.name}` || ask === `logout:${c.name}`))}
                    {#if c.on}
                      <button id="sw-{ci}" onclick={() => write(`${c.name} off`, () => (c.on = false))}>Switch off</button>
                    {:else}
                      <button id="sw-{ci}" onclick={(e) => openAsk(`share:${c.name}`, e)}>Switch on</button>
                    {/if}
                    <button class="danger" id="lo-{ci}" onclick={(e) => openAsk(`logout:${c.name}`, e)}>Log out…</button>
                  {/if}
                </div>
                {#if ask === `share:${c.name}`}
                  <Ask
                    message="Switch on {c.name} here too?"
                    detail="Peers on both your maps will see these characters are one player's. That can't be taken back."
                    actions={[{ label: "Switch on", run: async () => { await write(`${c.name} on`, () => (c.on = true)); closeAsk("answered", byId(`sw-${ci}`)); } }]}
                    onCancel={() => closeAsk("cancelled")}
                  />
                {/if}
                {#if ask === `logout:${c.name}`}
                  <Ask
                    message="Log out {c.name}? You'll need to log in through EVE again."
                    actions={[{ label: "Log out", danger: true, run: () => { const i = chars.indexOf(c); chars.splice(i, 1); closeAsk("confirmed", byId(`lo-${i}`), byId("login")); } }]}
                    onCancel={() => closeAsk("cancelled")}
                  />
                {/if}
              </div>
            {/each}
            <button id="login" class="link">Log in a character…</button>
          </div>
        {/if}
      </div>
      <span class="grow"></span>
      {#if pendingSelect}<span class="pending">↪ jumped to {pendingSelect}; panel swaps when you finish editing</span>{/if}
    </header>

    <div class="body">
      <!-- ── Canvas with focusable cards ── -->
      <main id="canvas" tabindex="-1" class="canvas">
        {#each systems as s (s.id)}
          <button
            id="card-{s.id}"
            class="card"
            class:sel={selected === s.id}
            aria-pressed={selected === s.id}
            onclick={() => {
              selected = s.id;
              log(`selected ${s.name} (card)`);
            }}
            onkeydown={cardKey(s.id)}
          >
            <strong>{s.name}</strong>{#if s.label}<span class="muted"> · {s.label}</span>{/if}
            {#if s.pinned}<span title="Pinned"> 📌</span>{/if}
          </button>
        {/each}
        <p class="hint">Tab to a card; Enter/Space opens it. Esc on a card or in its panel closes the panel.</p>
      </main>

      <!-- ── Panel ── -->
      {#if sys}
        {#key sys.id}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <aside class="panel" onkeydown={panelKey} role="region" aria-label="{sys.name} panel">
            <header class="ph">
              <h2>{sys.name}</h2>
              <button class="icon" aria-label="Close" onclick={() => closePanel("×")}>×</button>
            </header>

            <Field label="Label" value={sys.label} {log} onEditing={setEditing(`label-${sys.id}`)} onCommit={(v) => write(`${sys.name} label = "${v}"`, () => (sys.label = v))} />
            <Field label="Notes" multiline value={sys.notes} {log} onEditing={setEditing(`notes-${sys.id}`)} onCommit={(v) => write(`${sys.name} notes`, () => (sys.notes = v))} />

            <div class="row">
              <button onclick={() => togglePin(sys)}>{sys.pinned ? "Unpin" : "Pin"}</button>
              <span class="muted small">{sys.pinned ? "Pinned to the view" : "Shown while connected"}</span>
            </div>

            <section>
              <h3 id="sigs-{sys.id}" tabindex="-1">Signatures</h3>
              {#if sys.sigs.length === 0}<p class="muted small">No signatures yet.</p>{/if}
              <ul class="sigs">
                {#each sys.sigs as sig (sig.id)}
                  <li class="asks-at">
                    <div class="sigrow">
                      <code>{sig.id}</code>
                      <select aria-label="Group of {sig.id}" value={sig.group} onchange={(e) => setGroup(sys, sig, e.currentTarget)}>
                        {#each ["Wormhole", "Data", "Relic", "Gas", "Combat"] as g (g)}<option>{g}</option>{/each}
                      </select>
                      <span class="sigtype">
                        <Field label="Type" value={sig.type} placeholder="—" {log} onEditing={setEditing(`type-${sig.id}`)} onCommit={(v) => write(`${sig.id} type = "${v}"`, () => (sig.type = v))} />
                      </span>
                      {#if !(variant === "B" && ask === `removal:${sig.id}`)}
                        <button id="rm-{sig.id}" class="icon danger-icon" aria-label="Remove {sig.id}" onclick={(e) => removeSig(sys, sig, e)}>×</button>
                      {/if}
                    </div>
                    {#if sig.claimedBy}<p class="muted small claimed">Leads to {sig.claimedBy}</p>{/if}
                    {#if ask === `removal:${sig.id}`}
                      <Ask
                        message={removalOptions[removalChoice].q}
                        detail={removalOptions[removalChoice].d}
                        chips={removalOptions.map((o) => o.chip)}
                        bind:chosen={removalChoice}
                        actions={[{ label: removalOptions[removalChoice].verb, danger: true, run: () => confirmRemoval(sys, sig) }]}
                        onCancel={() => closeAsk("cancelled")}
                      />
                    {/if}
                  </li>
                {/each}
              </ul>

              {#if adding}
                <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                <form class="staged" onkeydown={stagedKey} onsubmit={(e) => { e.preventDefault(); submitAdd(sys); }} aria-label="Add signature">
                  <p class="staged-title">Add signature</p>
                  <label>ID <input id="add-id" bind:value={add.id} placeholder="ABC-123" aria-invalid={!!addError} aria-describedby="add-err" /></label>
                  <label>Group
                    <select bind:value={add.group}>{#each ["Wormhole", "Data", "Relic", "Gas", "Combat"] as g (g)}<option>{g}</option>{/each}</select>
                  </label>
                  <label>Type <input bind:value={add.type} placeholder="optional" /></label>
                  {#if addError}<p class="err" id="add-err" role="alert">{addError}</p>{/if}
                  <div class="row end">
                    <button type="button" onclick={() => cancelAdd("Cancel")}>Cancel</button>
                    <button type="submit" class="primary" disabled={addBusy}>Add</button>
                  </div>
                </form>
              {:else}
                <button id="add-open" onclick={openAdd}>Add signature</button>
              {/if}
            </section>

            {#if sys.id === "jita"}
              <section>
                <h3>Connection to J123456</h3>
                <p class="small">
                  {#if conn.collapsed}<strong class="dangertext">Collapsed</strong>
                  {:else}{conn.life || "Fresh"}{conn.mass ? ` · ${conn.mass}` : ""}{/if}
                  {#if conn.life && !conn.collapsed}
                    · <button class="link" onclick={() => write("Clear EOL", () => (conn.life = ""))}>Clear EOL</button>
                  {/if}
                </p>
                <div class="report" role="group" aria-labelledby="report-lbl">
                  <span id="report-lbl" class="small muted">Report</span>
                  {#each ["EOL 4h", "EOL 1h", "Mass reduced", "Mass critical"] as k (k)}
                    <button disabled={conn.collapsed} onclick={() => report(k)}>{k}</button>
                  {/each}
                  <button class="danger" disabled={conn.collapsed} aria-describedby="collapsed-why" onclick={() => report("Collapsed")}>Collapsed</button>
                  {#if conn.collapsed}<span id="collapsed-why" class="small muted">Already collapsed.</span>{/if}
                </div>

                <div class="argument" role="group" aria-label="Fix the conflict">
                  <span class="small">Two signatures claim this hole.</span>
                  <label class="small">Which hole
                    <select bind:value={whichHole}><option>ABC-123</option><option>XYZ-777</option></select>
                  </label>
                  <button onclick={keepHole}>Keep</button>
                  <span class="small muted">now: {conn.hole}</span>
                </div>
              </section>
            {/if}
          </aside>
        {/key}
      {/if}
    </div>

    <!-- ── Notice for refused at-once changes (rule 9 of #278) ── -->
    {#if notice}
      <div class="notice" role="alert">
        {notice}
        <button class="icon" aria-label="Dismiss" onclick={() => (notice = null)}>×</button>
      </div>
    {/if}

    <!-- ── Undo toast ── -->
    {#if undo}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="toast"
        onmouseenter={() => (hover = true)}
        onmouseleave={() => (hover = false)}
        onfocusin={() => (focusIn = true)}
        onfocusout={() => (focusIn = false)}
        onkeydown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            dismissToast();
          }
        }}
      >
        <span>{undo.message}</span>
        <button onclick={() => runUndo("Undo button")}>Undo</button>
        <button class="icon" aria-label="Dismiss" onclick={dismissToast}>×</button>
        <span class="timer" style="width: {(remaining / 15) * 100}%"></span>
      </div>
    {/if}
    <div class="sr" aria-live="polite">{announce}</div>

    <!-- ── Dialog shell ── -->
    <dialog
      bind:this={dialogEl}
      class="nokey"
      oncancel={(e) => {
        e.preventDefault();
        if (dlg.busy) return log("Esc ignored: the command is running");
        closeDialog("Esc");
      }}
    >
      <form
        onsubmit={(e) => {
          e.preventDefault();
          submitCreate();
        }}
      >
        <h2>Create a map</h2>
        <label>Name <input id="dlg-name" bind:value={dlg.name} disabled={dlg.busy} aria-describedby="dlg-err" /></label>
        <fieldset>
          <legend>Who can join</legend>
          <div class="options" role="listbox" aria-label="Who can join">
            {#each ["Anyone with the invite", "Only my corporation", "Only my alliance"] as p (p)}
              <button type="button" role="option" aria-selected={dlg.policy === p} class="option" disabled={dlg.busy} onclick={() => (dlg.policy = p)}>{p}</button>
            {/each}
          </div>
        </fieldset>
        {#if dlg.error}<p class="err" id="dlg-err" role="alert">{dlg.error}</p>{/if}
        <div class="row end">
          <button type="button" disabled={dlg.busy} onclick={() => closeDialog("Cancel")}>Cancel</button>
          <button type="submit" class="primary" disabled={dlg.busy}>{dlg.busy ? "Creating…" : "Create"}</button>
        </div>
      </form>
    </dialog>
  </div>

  <!-- ── Prototype drawer: controls, state, style sheet ── -->
  <aside class="drawer nokey" aria-label="Prototype controls">
    <h2>PROTOTYPE #299</h2>
    <p class="small">Variant <strong>{variant}</strong>: {variants.find((v) => v.key === variant)?.name}</p>

    <h3>Simulate</h3>
    <label class="check"><input type="checkbox" bind:checked={failNext} /> Next write fails</label>
    <button onclick={peerEditsLabel}>A peer changes Jita's label</button>
    <button onclick={jump}>Your character jumps</button>

    <h3>State</h3>
    <dl>
      <dt>Focus</dt><dd class:warn={focusName.startsWith("⚠")}>{focusName}</dd>
      <dt>Selected</dt><dd>{selected ?? "none"}{pendingSelect ? ` (→ ${pendingSelect} pending)` : ""}</dd>
      <dt>Editing</dt><dd>{Object.entries(editing).filter(([, v]) => v).map(([k]) => k).join(", ") || "nothing"}</dd>
      <dt>Undo slot</dt><dd>{undo ? `${undo.message} (${Math.ceil(remaining)}s${hover || focusIn ? ", paused" : ""})` : "empty"}</dd>
      <dt>Question</dt><dd>{ask ?? "none"}</dd>
      <dt>Menu</dt><dd>{openMenu ?? "none"}</dd>
    </dl>

    <h3>Log</h3>
    <ol class="log">{#each logLines as l, i (i)}<li>{l}</li>{/each}</ol>

    <h3>Style sheet</h3>
    <div class="sheet">
      <div class="row wrap">
        <button class="primary">Create</button>
        <button>Copy invite</button>
        <button class="danger">Leave map…</button>
        <button class="link">Clear EOL</button>
        <button class="icon" aria-label="Close">×</button>
        <button class="icon" aria-label="Edit ABC-123">✎</button>
      </div>
      <div class="row wrap">
        <button disabled={sheetBusy} onclick={() => { sheetBusy = true; setTimeout(() => (sheetBusy = false), 1500); }}>{sheetBusy ? "Joining…" : "Join"}</button>
        <button disabled aria-describedby="why">Log in for gating</button>
        <span id="why" class="small muted">Switch on a character first.</span>
      </div>
      <p class="small muted">Chips (pick one)</p>
      <div class="row wrap" role="radiogroup" aria-label="Chips">
        {#each ["★ C247", "★ D845", "K162", "+4 more"] as c, i (c)}
          <button class="chip" role="radio" aria-checked={sheetChip === i} onclick={() => (sheetChip = i)}>{c}</button>
        {/each}
      </div>
      <p class="small muted">List options</p>
      <div class="options" role="listbox" aria-label="List options">
        {#each ["J123456 · C3", "J654321 · C5", "A new hole"] as o, i (o)}
          <button class="option" role="option" aria-selected={sheetOption === i} onclick={() => (sheetOption = i)}>{o}</button>
        {/each}
      </div>
    </div>
  </aside>

  <Switcher {variants} current={variant} onChange={setVariant} />
</div>

<style>
  /* ── Prototype chrome ── */
  .proto {
    display: grid;
    grid-template-columns: 1fr 320px;
    height: 100%;
  }
  .app {
    position: relative;
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
  }
  .drawer {
    overflow-y: auto;
    padding: 0.5rem 0.75rem 4rem;
    border-left: 4px solid #ff2d8a;
    background: var(--surface);
    font-size: 0.85rem;
  }
  .drawer h2 { color: #ff2d8a; font-size: 1rem; margin: 0.3rem 0; }
  .drawer h3 { margin: 0.8rem 0 0.3rem; font-size: 0.85rem; }
  .drawer > button { display: block; margin: 0.25rem 0; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.15rem 0.5rem; margin: 0; }
  dt { color: var(--muted); }
  dd { margin: 0; word-break: break-word; }
  dd.warn { color: var(--danger); font-weight: 700; }
  .log { margin: 0; padding-left: 1rem; max-height: 14rem; overflow-y: auto; font-family: ui-monospace, monospace; font-size: 0.72rem; }
  .check { display: flex; gap: 0.4rem; align-items: center; }

  /* ── App mock ── */
  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.4rem 0.75rem;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
  }
  .grow { flex: 1; }
  .pending { color: var(--eol-4h); font-size: 0.85rem; }
  .body { display: grid; grid-template-columns: 1fr 360px; min-height: 0; }
  .canvas { position: relative; padding: 2rem; display: flex; flex-wrap: wrap; gap: 1.5rem; align-content: start; outline: none; }
  .card { min-width: 9rem; padding: 0.6rem 0.8rem; text-align: left; border-radius: 10px; }
  .card.sel { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent); }
  .hint { flex-basis: 100%; color: var(--muted); font-size: 0.85rem; }
  .menuwrap { position: relative; }
  .menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 20;
    display: grid;
    gap: 0.4rem;
    min-width: 18rem;
    padding: 0.6rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.18);
  }
  .item { text-align: left; border: none; }
  .item:hover { background: var(--bg); }
  hr { border: none; border-top: 1px solid var(--border); margin: 0.2rem 0; width: 100%; }
  .plain { list-style: none; margin: 0; padding: 0; font-size: 0.9rem; }
  .charrow { display: grid; gap: 0.3rem; }
  .panel {
    position: relative;
    display: grid;
    align-content: start;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    overflow-y: auto;
  }
  .ph { display: flex; align-items: center; padding: 0; border: none; }
  .ph h2 { flex: 1; margin: 0; font-size: 1.15rem; }
  h3 { margin: 0 0 0.3rem; font-size: 0.9rem; outline: none; }
  section { display: grid; gap: 0.4rem; justify-items: start; }
  section > ul, section > form, section > .argument { justify-self: stretch; }
  .row { display: flex; gap: 0.5rem; align-items: center; }
  .row.end { justify-content: flex-end; }
  .row.wrap { flex-wrap: wrap; margin: 0.3rem 0; }
  .small { font-size: 0.85rem; margin: 0; }
  .muted { color: var(--muted); }
  .dangertext { color: var(--danger); }
  .sigs { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.35rem; }
  .sigrow { display: grid; grid-template-columns: 5rem 6.5rem 1fr auto; gap: 0.35rem; align-items: center; }
  .sigtype :global(.field .label) { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  .claimed { margin-left: 0.2rem; }
  .report { display: flex; flex-wrap: wrap; gap: 0.35rem; align-items: center; }
  .argument {
    display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center;
    padding: 0.4rem 0.5rem; border: 1px dashed var(--border); border-radius: 8px;
  }
  .staged {
    display: grid;
    gap: 0.45rem;
    padding: 0.6rem;
    border: 1px solid var(--accent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 6%, var(--surface));
  }
  .staged-title { margin: 0; font-weight: 600; font-size: 0.9rem; }
  .staged label { display: grid; gap: 0.15rem; font-size: 0.85rem; }
  input, select { padding: 0.3rem 0.5rem; border: 1px solid var(--border); border-radius: 6px; background: var(--bg); }
  .err { color: var(--danger); font-size: 0.85rem; margin: 0; }

  .notice {
    position: absolute; left: 1rem; bottom: 1rem; z-index: 30;
    display: flex; gap: 0.5rem; align-items: center;
    padding: 0.5rem 0.75rem; border: 1px solid var(--danger); border-radius: 8px; background: var(--surface);
  }

  .toast {
    position: absolute;
    z-index: 40;
    display: flex;
    gap: 0.6rem;
    align-items: center;
    padding: 0.55rem 0.6rem 0.55rem 0.9rem;
    border-radius: 8px;
    background: var(--text);
    color: var(--bg);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.25);
    overflow: hidden;
  }
  .toast button { background: transparent; color: inherit; border-color: color-mix(in srgb, var(--bg) 40%, transparent); }
  .toast .icon { border: none; }
  .timer { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--accent); transition: width 0.25s linear; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }

  dialog { border: 1px solid var(--border); border-radius: 10px; background: var(--surface); color: var(--text); min-width: 24rem; }
  dialog form { display: grid; gap: 0.6rem; }
  dialog h2 { margin: 0; font-size: 1.1rem; }
  dialog label { display: grid; gap: 0.2rem; }
  fieldset { border: none; padding: 0; margin: 0; }
  legend { font-size: 0.9rem; margin-bottom: 0.2rem; }

  /* ── The shared styles (would live in app.css) ── */
  :global(.proto button.danger) { border-color: var(--danger); color: var(--danger); }
  :global(.proto button.link) { border: none; padding: 0; background: none; color: var(--accent); text-decoration: underline; }
  :global(.proto button.icon) { border: none; padding: 0 0.4rem; font-size: 1.15rem; background: none; }
  :global(.proto button.danger-icon) { color: var(--danger); }
  :global(.proto button:focus-visible), :global(.proto input:focus-visible), :global(.proto select:focus-visible), :global(.proto textarea:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  :global(.proto .chip) { border-radius: 999px; padding: 0.15rem 0.65rem; font-size: 0.85rem; }
  :global(.proto .chip[aria-checked="true"]) { background: color-mix(in srgb, var(--accent) 18%, var(--surface)); border-color: var(--accent); }
  :global(.proto .options) { display: grid; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
  :global(.proto .option) { border: none; border-radius: 0; text-align: left; padding: 0.35rem 0.6rem; }
  :global(.proto .option + .option) { border-top: 1px solid var(--border); }
  :global(.proto .option[aria-selected="true"]) { background: color-mix(in srgb, var(--accent) 18%, var(--surface)); }
  :global(.proto .option[aria-selected="true"])::before { content: "✓ "; }

  /* Field */
  :global(.proto .field) { display: grid; gap: 0.2rem; font-size: 0.9rem; }
  :global(.proto .field .lab) { display: contents; }
  :global(.proto .field input), :global(.proto .field textarea) { width: 100%; resize: vertical; }
  :global(.proto .field.dirty input), :global(.proto .field.dirty textarea) { border-color: var(--eol-4h); }
  :global(.proto .field.error input), :global(.proto .field.error textarea) { border-color: var(--danger); }
  :global(.proto .field .note) { font-size: 0.8rem; color: var(--eol-4h); }
  :global(.proto .field .err) { font-size: 0.8rem; color: var(--danger); }

  /* Follow-up question */
  :global(.proto .asks-at) { position: static; }
  :global(.proto .ask) {
    display: grid;
    gap: 0.4rem;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--danger);
    border-radius: 8px;
    background: var(--surface);
    font-size: 0.88rem;
  }
  :global(.proto .ask .msg) { margin: 0; font-weight: 600; }
  :global(.proto .ask .detail) { margin: 0; color: var(--muted); }
  :global(.proto .ask .chips) { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  :global(.proto .ask .row) { justify-content: flex-end; }

  /* ── Variant A: plain fields, question under its control, toast bottom-centre ── */
  .v-A .toast { left: 50%; bottom: 4.5rem; transform: translateX(-50%); }

  /* ── Variant B: quiet fields, question replaces its control, toast by the panel ── */
  :global(.v-B .field input), :global(.v-B .field textarea) { border-color: transparent; background: transparent; }
  :global(.v-B .field input:hover), :global(.v-B .field textarea:hover) { border-color: var(--border); }
  :global(.v-B .field input:focus), :global(.v-B .field textarea:focus) { border-color: var(--accent); background: var(--bg); }
  :global(.v-B .field .label) { color: var(--muted); font-size: 0.78rem; text-transform: uppercase; letter-spacing: 0.04em; }
  :global(.v-B .ask) { border-style: dashed; }
  .v-B .toast { right: calc(360px + 1rem); bottom: 4.5rem; }

  /* ── Variant C: labels beside fields, question as a bar atop its surface, toast top ── */
  :global(.v-C .field) { grid-template-columns: 5.5rem 1fr; align-items: baseline; }
  :global(.v-C .field .note), :global(.v-C .field .err) { grid-column: 2; }
  :global(.v-C .sigtype .field) { grid-template-columns: 1fr; }
  :global(.v-C .ask) {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 25;
    border-width: 0 0 2px;
    border-radius: 0;
    box-shadow: 0 4px 12px rgb(0 0 0 / 0.15);
  }
  :global(.v-C .ask .row) { justify-content: flex-start; }
  .v-C .toast { left: 50%; top: 3.2rem; transform: translateX(-50%); }
</style>
