<script lang="ts">
  // PROTOTYPE (#251) variant C, "Candidate table". The possible hole types
  // are the panel's main element: a table with statics first. Class and size
  // set by hand are filters above it, so setting one visibly narrows the list.
  // One row left is the inferred type, highlighted. A connection lists the
  // possible *pairs* (this end ↔ far end), the way the rules narrow them.
  // A contradiction is the table's empty state, or a red filter.
  import { CLASSES, SIZES, type Candidate, type End, type Fact, type Scenario } from "./scenarios";

  let { s }: { s: Scenario } = $props();

  function names(e: End): string[] {
    return e.type ? [e.type.value] : e.possible.map((p) => p.type);
  }

  /** Connection: the pairs left, exactly one K162 in each. */
  const pairs = $derived.by(() => {
    if (s.kind !== "connection" || !s.far) return [];
    const out: [string, string][] = [];
    for (const a of names(s.here))
      for (const b of names(s.far))
        if ((a === "K162") !== (b === "K162")) out.push([a, b]);
    return out;
  });

  const info = (e: End, t: string): Candidate | undefined => e.possible.find((p) => p.type === t);

  /** Unclaimed: the rows. An entered or inferred type is one row. */
  const rows = $derived<Candidate[]>(
    s.here.type
      ? [{ type: s.here.type.value, to: s.here.leadsTo?.value ?? "?", size: s.here.size?.value ?? "?", static: false }]
      : s.here.possible,
  );
  const statics = $derived(rows.filter((r) => r.static));
  const others = $derived(rows.filter((r) => !r.static));

  const isOverridden = (hand: string | null, f: Fact) =>
    hand !== null && f !== null && f.source !== "hand" && f.value !== hand;
  const typeWarnings = (e: End) => e.warnings.filter((w) => w.field === "type");
</script>

{#snippet filters(e: End, withClass: boolean)}
  <div class="filters">
    {#if withClass}
      <label class:bad={isOverridden(e.handClass, e.leadsTo)}>
        Class
        <select>
          <option selected={e.handClass === null}>any</option>
          {#each CLASSES as c (c)}<option selected={e.handClass === c}>{c}</option>{/each}
        </select>
      </label>
    {/if}
    <label class:bad={isOverridden(e.handSize, e.size)}>
      Size
      <select>
        <option selected={e.handSize === null}>any</option>
        {#each SIZES as z (z)}<option selected={e.handSize === z}>{z}</option>{/each}
      </select>
    </label>
    <span class="muted agree">
      {#if e.leadsTo && e.leadsTo.source !== "hand"}all lead to <b>{e.leadsTo.value}</b>{/if}
      {#if e.size && e.size.source !== "hand"}· all <b>{e.size.value}</b>{/if}
    </span>
  </div>
  {#each e.warnings.filter((w) => w.kind === "overridden") as w (w.text)}
    <p class="warn" role="alert">⚠ {w.text} The hand-set filter is ignored.</p>
  {/each}
{/snippet}

{#snippet row(r: Candidate, only: boolean, entered: boolean)}
  <tr class:only class:static={r.static}>
    <td class="mono"><b>{r.type}</b></td>
    <td>{r.to}</td>
    <td>{r.size}</td>
    <td class="tag">
      {#if entered}<span class="muted">entered</span>
      {:else if only}<span class="inf">inferred</span>
      {:else if r.static}<span class="st" title={r.why ?? ""}>static</span>{/if}
    </td>
    <td>{#if !entered}<button class="use">Use</button>{/if}</td>
  </tr>
{/snippet}

<div class="stage">
  <div class="left">
    <div class="map">
      <div class="sys-card">
        <div class="badge">{s.home.class}</div>
        <div class="body"><b>{s.home.name}</b><span class="muted">{s.home.statics.join(" ")}</span></div>
      </div>
      <div class="edge"><span>{s.here.size?.value ?? ""}{#if s.here.warnings.length} ⚠{/if}</span></div>
      {#if s.kind === "unclaimed"}
        <div class="sys-card ghost">
          <div class="badge">{s.here.leadsTo?.value ?? "?"}</div>
          <div class="body">
            <span><b class="mono" style="color: var(--text)">{s.here.sig}</b> <em>unknown</em></span>
            <span class="mono">
              {#if s.here.type}{s.here.type.value}{#if s.here.type.source === "inferred"}&nbsp;◆{/if}
              {:else}{rows.slice(0, 2).map((r) => r.type).join(" / ")}{#if rows.length > 2}&nbsp;+{rows.length - 2}{/if}{/if}
            </span>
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
      <div class="row-c">
        <div><b class="mono">{s.here.sig}</b> Wormhole {#if s.here.warnings.length}<span class="warn">⚠</span>{/if}</div>
        <div class="muted mono small">
          {#if s.kind === "connection"}{s.farSystem?.name} · {/if}
          {#if s.here.type}{s.here.type.value}{#if s.here.type.source === "inferred"} ◆{/if}
          {:else if s.here.possible.length}{s.here.possible.slice(0, 3).map((p) => (p.static ? "★" : "") + p.type).join(" · ")}{#if s.here.possible.length > 3} +{s.here.possible.length - 3}{/if}
          {:else}none fits{/if}
        </div>
      </div>
      <div class="other"><b class="mono">ZZZ-999</b> ?</div>
      <p class="muted small">◆ inferred · ★ static</p>
    </section>
  </div>

  {#if s.kind === "unclaimed"}
    <aside>
      <h2><i>Unknown system</i></h2>
      <p class="muted" style="margin:0">Through <code>{s.here.sig}</code> in {s.home.name}</p>
      {@render filters(s.here, true)}
      <table>
        <thead><tr><th>Type</th><th>To</th><th>Size</th><th></th><th></th></tr></thead>
        {#if rows.length === 0}
          <tbody><tr><td colspan="5" class="empty">⚠ {typeWarnings(s.here)[0]?.text ?? "No hole type fits."}</td></tr></tbody>
        {/if}
        {#if statics.length}
          <tbody>
            <tr class="group"><td colspan="5">Statics of {s.home.name}</td></tr>
            {#each statics as r (r.type)}{@render row(r, rows.length === 1, s.here.type?.source === "entered")}{/each}
          </tbody>
        {/if}
        {#if others.length}
          <tbody>
            {#if statics.length}<tr class="group"><td colspan="5">Others</td></tr>{/if}
            {#each others as r (r.type)}{@render row(r, rows.length === 1, s.here.type?.source === "entered")}{/each}
          </tbody>
        {/if}
      </table>
      {#if s.here.type?.source === "entered"}<button class="link">Change type</button>{/if}
      {#if s.far?.type}
        <p style="margin:0">Other end: <b class="mono">{s.far.type.value}</b> <span class="inf">inferred</span>{#if s.far.size} · {s.far.size.value}{/if}</p>
      {/if}
    </aside>
  {:else if s.far}
    <aside>
      <h2>{s.home.name} ↔ {s.farSystem?.name}</h2>
      {@render filters(s.here, false)}
      <h3>Possible pairs</h3>
      <table>
        <thead><tr><th>In {s.here.system}</th><th></th><th>In {s.far.system}</th><th>Size</th><th></th></tr></thead>
        <tbody>
          {#if pairs.length === 0}
            <tr><td colspan="5" class="empty">⚠ {typeWarnings(s.here)[0]?.text ?? "No pair fits."}</td></tr>
          {/if}
          {#each pairs as [a, b] (a + b)}
            {@const st = info(s.here, a)?.static || info(s.far, b)?.static}
            <tr class:only={pairs.length === 1} class:static={st}>
              <td class="mono">
                <b>{a}</b>
                {#if s.here.type?.source === "entered"}<span class="muted small">entered</span>{/if}
              </td>
              <td class="muted">↔</td>
              <td class="mono">
                <b>{b}</b>
                {#if s.far.type?.source === "entered"}<span class="muted small">entered</span>{/if}
              </td>
              <td>{s.here.size?.value ?? "?"}</td>
              <td class="tag">
                {#if pairs.length === 1}<span class="inf">inferred</span>{:else if st}<span class="st">static</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#each s.here.warnings.filter((w) => w.kind === "overridden") as w (w.text)}
        <p class="warn">⚠ {w.text}</p>
      {/each}
      <p class="muted small" style="margin:0">Click a side of a pair to enter that type. Size by hand: the filter above.</p>
    </aside>
  {/if}
</div>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.88rem;
  }
  th {
    text-align: left;
    font-weight: normal;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
    padding: 0.2rem 0.3rem;
  }
  td {
    padding: 0.2rem 0.3rem;
  }
  tr.group td {
    padding-top: 0.5rem;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  tr.static td:first-child {
    color: var(--accent);
  }
  tr.only {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    outline: 1px dashed var(--accent);
  }
  .tag {
    font-size: 0.75rem;
  }
  .inf {
    color: var(--accent);
    font-style: italic;
    font-size: 0.8rem;
  }
  .st {
    color: var(--accent);
  }
  .use {
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.75rem;
    padding: 0 6px;
    cursor: pointer;
  }
  .empty {
    padding: 0.8rem 0.3rem;
    color: var(--danger);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.5rem;
  }
  .filters label {
    display: grid;
    gap: 0.15rem;
    font-size: 0.8rem;
  }
  .filters label.bad select {
    border-color: var(--danger);
    color: var(--danger);
    text-decoration: line-through;
  }
  .agree {
    font-size: 0.8rem;
  }
  .warn {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }
  .row-c {
    padding: 0.25rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }
  .small {
    font-size: 0.8rem;
  }
  .link {
    justify-self: start;
    border: none;
    background: none;
    color: var(--accent);
    text-decoration: underline;
    padding: 0;
  }
</style>
