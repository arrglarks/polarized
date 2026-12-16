<script lang="ts">
  // PROTOTYPE (#251) variant B, "Facts with their source". Type, class and
  // size are one table, each value with a pill saying where it comes from
  // (entered, inferred, by hand, from the hole type, from the system). Each
  // row is edited with its own ✎. Possible types fold out of the Type row.
  // All warnings collect in one banner at the top of the panel. The
  // connection panel puts both ends side by side.
  import { CLASSES, SIZES, type End, type Fact, type Scenario, type Source } from "./scenarios";

  let { s }: { s: Scenario } = $props();

  const LABEL: Record<Source, string> = {
    entered: "entered",
    inferred: "inferred",
    hand: "by hand",
    hole: "from type",
    system: "from system",
  };

  let editing = $state<string | null>(null);
  const warnings = $derived([
    ...s.here.warnings,
    ...(s.kind === "connection" && s.far ? s.far.warnings : []),
  ]);
  const uniqueWarnings = $derived([...new Set(warnings.map((w) => w.text))]);
</script>

{#snippet pill(f: Fact)}
  {#if f}<span class="pill {f.source}">{LABEL[f.source]}</span>{/if}
{/snippet}

{#snippet overridden(hand: string | null, f: Fact)}
  {#if hand !== null && f !== null && f.source !== "hand" && hand !== f.value}
    <span class="struck" title="set by hand, overridden">{hand} by hand</span>
  {/if}
{/snippet}

{#snippet typeCell(e: End, key: string)}
  {#if e.type}
    <b class="mono">{e.type.value}</b> {@render pill(e.type)}
  {:else if e.possible.length === 0}
    <span class="muted">none fits</span>
  {:else}
    <details>
      <summary><span class="muted">?</span> · {e.possible.length} possible</summary>
      <ul class="poss">
        {#each e.possible as p (p.type)}
          <li class:static={p.static} title={p.why ?? ""}>
            <button class="mono">{p.type}</button>
            <span class="muted">→ {p.to} · {p.size}</span>
            {#if p.static}<span class="pill static">static</span>{/if}
          </li>
        {/each}
      </ul>
    </details>
  {/if}
  {#if editing === `${key}-type`}<input maxlength="8" placeholder="type" />{/if}
{/snippet}

{#snippet factRows(e: End, key: string, withClass: boolean)}
  <tr>
    <th>Type</th>
    <td>{@render typeCell(e, key)}</td>
    <td><button class="pen" onclick={() => (editing = `${key}-type`)}>✎</button></td>
  </tr>
  <tr>
    <th>Leads to</th>
    <td>
      {#if e.leadsTo}<b>{e.leadsTo.value}</b> {@render pill(e.leadsTo)}{:else}<span class="muted">?</span>{/if}
      {@render overridden(e.handClass, e.leadsTo)}
      {#if editing === `${key}-class`}
        <select><option>not known</option>{#each CLASSES as c (c)}<option selected={e.handClass === c}>{c}</option>{/each}</select>
      {/if}
    </td>
    <td>
      {#if withClass && e.leadsTo?.source !== "system"}
        <button class="pen" onclick={() => (editing = `${key}-class`)}>✎</button>
      {/if}
    </td>
  </tr>
  <tr>
    <th>Size</th>
    <td>
      {#if e.size}<b>{e.size.value}</b> {@render pill(e.size)}{:else}<span class="muted">?</span>{/if}
      {@render overridden(e.handSize, e.size)}
      {#if editing === `${key}-size`}
        <select><option>not known</option>{#each SIZES as z (z)}<option selected={e.handSize === z}>{z}</option>{/each}</select>
      {/if}
    </td>
    <td><button class="pen" onclick={() => (editing = `${key}-size`)}>✎</button></td>
  </tr>
{/snippet}

{#snippet banner()}
  {#if uniqueWarnings.length}
    <div class="banner" role="alert">
      <b>⚠ {uniqueWarnings.length === 1 ? "This doesn't add up" : `${uniqueWarnings.length} things don't add up`}</b>
      <ul>{#each uniqueWarnings as w (w)}<li>{w}</li>{/each}</ul>
    </div>
  {/if}
{/snippet}

{#snippet short(f: Fact, fallback = "?")}
  {#if f}{f.value}{#if f.source === "inferred"}<sup class="inf-mark">inf</sup>{:else if f.source === "hand"}<sup class="hand-mark">hand</sup>{/if}{:else}{fallback}{/if}
{/snippet}

<div class="stage">
  <div class="left">
    <div class="map">
      <div class="sys-card">
        <div class="badge">{s.home.class}</div>
        <div class="body"><b>{s.home.name}</b><span class="muted">{s.home.statics.join(" ")}</span></div>
      </div>
      <div class="edge" class:bad={warnings.length > 0}><span>{@render short(s.here.size, "")}</span></div>
      {#if s.kind === "unclaimed"}
        <div class="sys-card ghost">
          <div class="badge">{@render short(s.here.leadsTo)}</div>
          <div class="body">
            <span><b class="mono" style="color: var(--text)">{s.here.sig}</b> <em>unknown</em></span>
            <span>{#if s.here.type}{@render short(s.here.type)}{:else}{s.here.possible.length} possible{/if}</span>
          </div>
        </div>
      {:else if s.farSystem}
        <div class="sys-card">
          <div class="badge">{s.farSystem.class}</div>
          <div class="body"><b>{s.farSystem.name}</b></div>
        </div>
      {/if}
    </div>

    <section class="sigs">
      <h3>Signatures in {s.home.name} (3)</h3>
      <div class="other"><b class="mono">AAA-001</b> Data</div>
      <div class="row-b" class:bad={s.here.warnings.length > 0}>
        <b class="mono">{s.here.sig}</b>
        <span>Wormhole</span>
        <span class="facts">
          <span>{#if s.here.type}{@render short(s.here.type)}{:else if s.here.possible.length}{s.here.possible.length} types{:else}—{/if}</span>
          <span>→ {#if s.kind === "connection"}{s.farSystem?.name}{:else}{@render short(s.here.leadsTo)}{/if}</span>
          <span>{@render short(s.here.size)}</span>
        </span>
      </div>
      <div class="other"><b class="mono">ZZZ-999</b> ?</div>
    </section>
  </div>

  {#if s.kind === "unclaimed"}
    <aside>
      <h2><i>Unknown system</i></h2>
      <p class="muted" style="margin:0">Through <code>{s.here.sig}</code> in {s.home.name}</p>
      {@render banner()}
      <table>
        <tbody>
          {@render factRows(s.here, "h", true)}
          {#if s.far?.type}
            <tr>
              <th>Other end</th>
              <td><b class="mono">{s.far.type.value}</b> {@render pill(s.far.type)}</td>
              <td></td>
            </tr>
          {/if}
        </tbody>
      </table>
      <dl>
        <dt>First seen</dt><dd>16/12/2026, 09:12</dd>
        <dt>EOL</dt><dd>not reported</dd>
      </dl>
    </aside>
  {:else if s.far}
    <aside>
      <h2>{s.home.name} ↔ {s.farSystem?.name}</h2>
      {@render banner()}
      <table class="two">
        <thead>
          <tr><th></th><th>In {s.here.system}</th><th>In {s.far.system}</th></tr>
        </thead>
        <tbody>
          <tr><th>Sig</th><td class="mono">{s.here.sig}</td><td class="mono">{s.far.sig}</td></tr>
          <tr>
            <th>Type</th>
            <td>{@render typeCell(s.here, "h")}</td>
            <td>{@render typeCell(s.far, "f")}</td>
          </tr>
          <tr>
            <th>Size</th>
            <td>{#if s.here.size}<b>{s.here.size.value}</b> {@render pill(s.here.size)}{:else}?{/if}</td>
            <td>{#if s.far.size}<b>{s.far.size.value}</b> {@render pill(s.far.size)}{:else}?{/if}</td>
          </tr>
          <tr>
            <th>Leads to</th>
            <td>{s.far.system} {@render overridden(s.here.handClass, s.here.leadsTo)}</td>
            <td>{s.here.system}</td>
          </tr>
        </tbody>
      </table>
      <p class="muted" style="margin:0; font-size:0.8rem">✎ on a cell edits it (type, or size by hand).</p>
    </aside>
  {/if}
</div>

<style>
  table {
    border-collapse: collapse;
    width: 100%;
  }
  th {
    text-align: left;
    font-weight: normal;
    color: var(--muted);
    padding: 0.3rem 0.5rem 0.3rem 0;
    vertical-align: top;
    white-space: nowrap;
  }
  td {
    padding: 0.3rem 0.3rem 0.3rem 0;
    vertical-align: top;
    border-top: 1px solid var(--border);
  }
  .two td {
    width: 45%;
  }
  .two thead th {
    font-weight: 600;
    color: var(--text);
  }
  .pill {
    display: inline-block;
    padding: 0 6px;
    border-radius: 999px;
    font-size: 0.72rem;
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .pill.inferred {
    border-style: dashed;
    border-color: var(--accent);
    color: var(--accent);
  }
  .pill.hand {
    background: var(--bg);
  }
  .pill.static {
    border-color: var(--accent);
    color: var(--accent);
  }
  .struck {
    margin-left: 0.3rem;
    color: var(--danger);
    text-decoration: line-through;
    font-size: 0.8rem;
  }
  .pen {
    border: none;
    background: none;
    cursor: pointer;
    color: var(--muted);
  }
  details summary {
    cursor: pointer;
  }
  .poss {
    margin: 0.3rem 0 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 1px;
    max-height: 260px;
    overflow-y: auto;
  }
  .poss li {
    display: flex;
    gap: 0.4rem;
    align-items: center;
  }
  .poss button {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
    font-weight: 600;
  }
  .banner {
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--danger);
    border-left-width: 4px;
    border-radius: 6px;
    color: var(--danger);
  }
  .banner ul {
    margin: 0.2rem 0 0;
    padding-left: 1rem;
  }
  .row-b {
    display: grid;
    grid-template-columns: auto auto 1fr;
    gap: 0.5rem;
    padding: 0.25rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }
  .row-b.bad {
    border-left: 3px solid var(--danger);
    padding-left: 0.3rem;
  }
  .row-b .facts {
    display: flex;
    gap: 0.6rem;
    justify-content: end;
    color: var(--muted);
  }
  .inf-mark,
  .hand-mark {
    font-size: 0.6rem;
    margin-left: 1px;
    color: var(--accent);
  }
  .hand-mark {
    color: var(--muted);
  }
  .edge.bad {
    background: var(--danger);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.25rem 0.75rem;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
</style>
