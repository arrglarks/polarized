<script lang="ts">
  // PROTOTYPE (#251) variant A, "Inline: field + chips". Today's panels,
  // extended in place: an inferred value is italic with a dotted underline
  // (never in the input itself, only as its placeholder), possible types are
  // chips under the hole type field, class and size sit side by side, and a
  // warning sits under the field it's about.
  import { CLASSES, SIZES, type End, type Fact, type Scenario } from "./scenarios";

  let { s }: { s: Scenario } = $props();

  // svelte-ignore state_referenced_locally
  let drafts = $state([
    s.here.type?.source === "entered" ? s.here.type.value : "",
    s.far?.type?.source === "entered" ? s.far.type.value : "",
  ]);
  let expanded = $state([false, false]);
  const SHOWN = 6;

  const isInferred = (f: Fact) => f?.source === "inferred";
  const warnsFor = (e: End, field: string) => e.warnings.filter((w) => w.field === field);
  const anyWarning = $derived(s.here.warnings.length > 0 || (s.far?.warnings.length ?? 0) > 0);

  /** The signature row's second line. */
  const rowParts = $derived([
          s.kind === "connection" ? s.farSystem?.name : null,
          s.here.type?.value,
          s.kind === "unclaimed" && s.here.leadsTo ? `→ ${s.here.leadsTo.value}` : null,
          s.here.size?.value,
          ].filter(Boolean));

  /** The ghost card's and the row's second line. */
  function typeLine(e: End) {
    if (e.type) return e.type.value;
    return "type ?";
  }
</script>

{#snippet val(f: Fact, fallback = "?")}
  {#if f === null}{fallback}{:else if f.source === "inferred"}<i class="inf" title="inferred">{f.value}</i>{:else}{f.value}{/if}
{/snippet}

{#snippet chips(e: End, i: number)}
  {#if e.type === null && e.possible.length > 0}
    <div class="chips">
      <span class="muted">{e.possible.length} possible:</span>
      {#each expanded[i] ? e.possible : e.possible.slice(0, SHOWN) as p (p.type)}
        <button
          type="button"
          class="chip"
          class:static={p.static}
          title={p.why ?? `${p.type} → ${p.to}, ${p.size}${p.static ? ", static" : ""}`}
          onclick={() => (drafts[i] = p.type)}
        >
          {#if p.static}★{/if}{p.type}
        </button>
      {/each}
      {#if e.possible.length > SHOWN && !expanded[i]}
        <button type="button" class="more" onclick={() => (expanded[i] = true)}>
          +{e.possible.length - SHOWN} more
        </button>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet classSize(e: End, withClass: boolean)}
  <div class="cs">
    {#if withClass}
      <label>
        Class
        <select
          disabled={e.leadsTo?.source === "hole" || e.leadsTo?.source === "system"}
          class:inf-sel={isInferred(e.leadsTo) && e.handClass === null}
        >
          {#if e.leadsTo?.source === "hole" || e.leadsTo?.source === "system"}
            <option>{e.leadsTo.value}</option>
          {:else}
            <option selected={e.handClass === null}>
              {isInferred(e.leadsTo) ? e.leadsTo?.value : "not known"}
            </option>
            {#each CLASSES as cl (cl)}<option selected={e.handClass === cl}>{cl}</option>{/each}
          {/if}
        </select>
      </label>
    {/if}
    <label>
      Size
      <select
        disabled={e.size?.source === "hole"}
        class:inf-sel={isInferred(e.size) && e.handSize === null}
      >
        {#if e.size?.source === "hole"}
          <option>{e.size.value}</option>
        {:else}
          <option selected={e.handSize === null}>
            {isInferred(e.size) ? e.size?.value : "not known"}
          </option>
          {#each SIZES as sz (sz)}<option selected={e.handSize === sz}>{sz}</option>{/each}
        {/if}
      </select>
    </label>
  </div>
  {#each [...warnsFor(e, "class"), ...warnsFor(e, "size")] as w (w.text)}
    <p class="warn" role="alert">
      ⚠ {w.text}
      <button type="button" class="link">Clear {w.field === "class" ? e.handClass : e.handSize}</button>
    </p>
  {/each}
{/snippet}

{#snippet typeField(e: End, i: number)}
  <label>
    Type
    <input
      bind:value={drafts[i]}
      maxlength="8"
      placeholder={e.type?.source === "inferred" ? e.type.value : ""}
      class:inf-ph={e.type?.source === "inferred"}
    />
  </label>
{/snippet}

<div class="stage">
  <div class="left">
    <div class="map">
      <div class="sys-card">
        <div class="badge">{s.home.class}</div>
        <div class="body"><b>{s.home.name}</b><span class="muted">{s.home.statics.join(" ")}</span></div>
      </div>
      <div class="edge">
        <span>
          {#if anyWarning}<b class="warn-mark">⚠</b>{/if}
          {@render val(s.here.size, "")}
        </span>
      </div>
      {#if s.kind === "unclaimed"}
        <div class="sys-card ghost">
          <div class="badge">{@render val(s.here.leadsTo)}</div>
          <div class="body">
            <span><b class="mono" style="color: var(--text)">{s.here.sig}</b> <em>unknown</em></span>
            <span>
              {#if isInferred(s.here.type)}{@render val(s.here.type)}{:else}{typeLine(s.here)}{/if}
              {#if s.here.leadsTo}→ {@render val(s.here.leadsTo)}{/if}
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
      <div class="row-a">
        <div class="line">
          <b class="mono">{s.here.sig}</b>
          <span class="grow">Wormhole</span>
          {#if s.here.warnings.length}<span class="warn-mark" title={s.here.warnings.map((w) => w.text).join("\n")}>⚠</span>{/if}
          <button class="leads">Leads to</button>
          <span class="muted">✎ ×</span>
        </div>
        <!-- Verdict (#251): only what's known, plain, no "inferred" mark;
             nothing for what isn't known ("type ?", "22 possible"). -->
        {#if rowParts.length}<div class="muted">{rowParts.join(" · ").replace(" · →", " →")}</div>{/if}
      </div>
      <div class="other"><b class="mono">ZZZ-999</b> ?</div>
    </section>
  </div>

  {#if s.kind === "unclaimed"}
    <aside>
      <h2><i>Unknown system</i></h2>
      <p class="muted" style="margin:0">Through <code>{s.here.sig}</code> in {s.home.name}</p>
      <form class="hole" onsubmit={(e) => e.preventDefault()}>
        {@render typeField(s.here, 0)}
        <button>Save</button>
      </form>
      {@render chips(s.here, 0)}
      {#each warnsFor(s.here, "type") as w (w.text)}<p class="warn" role="alert">⚠ {w.text}</p>{/each}
      {#if s.far?.type}
        <p class="far">Its other end, in the unknown system: {@render val(s.far.type)}{#if s.far.size}, {@render val(s.far.size)}{/if}</p>
      {/if}
      {@render classSize(s.here, true)}
      <dl>
        <dt>First seen</dt><dd>16/12/2026, 09:12</dd>
        <dt>EOL</dt><dd>not reported</dd>
        <dt>Mass</dt><dd>not reported</dd>
      </dl>
    </aside>
  {:else if s.far}
    <aside>
      <h2>{s.home.name} ↔ {s.farSystem?.name}</h2>
      {#each [s.here, s.far] as e, i (i)}
        <form class="end" onsubmit={(ev) => ev.preventDefault()}>
          <h3>In {e.system}</h3>
          <div class="hole">
            <label>Sig <select><option>{e.sig}</option></select></label>
            {@render typeField(e, i)}
            <button>Save</button>
          </div>
          {@render chips(e, i)}
          {#each warnsFor(e, "type") as w (w.text)}<p class="warn" role="alert">⚠ {w.text}</p>{/each}
          <p class="facts">
            {#if e.type}16h · 2B kg · jump {@render val(e.size)}{:else}size {@render val(e.size)}{/if}
            · to {@render val(e.leadsTo)}
          </p>
          {@render classSize(e, false)}
        </form>
      {/each}
    </aside>
  {/if}
</div>

<style>
  .inf {
    text-decoration: underline dotted;
    text-underline-offset: 3px;
  }
  .inf-sel {
    font-style: italic;
  }
  .inf-ph::placeholder {
    font-style: italic;
    color: var(--muted);
  }
  .row-a {
    padding: 0.25rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }
  .line {
    display: flex;
    gap: 0.4rem;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .leads {
    border: none;
    background: none;
    color: var(--accent);
    font-size: 0.85rem;
  }
  .warn-mark {
    color: var(--danger);
  }
  .hole {
    display: flex;
    align-items: end;
    gap: 0.4rem;
  }
  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.85rem;
  }
  input {
    width: 7.5rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    font-size: 0.85rem;
  }
  .chip {
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: 0.8rem;
    cursor: pointer;
  }
  .chip.static {
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 700;
  }
  .more,
  .link {
    border: none;
    background: none;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
    padding: 0;
    font-size: 0.85rem;
  }
  .cs {
    display: flex;
    gap: 0.6rem;
  }
  .warn {
    margin: 0;
    color: var(--danger);
    font-size: 0.85rem;
  }
  .far {
    margin: 0;
  }
  .facts {
    margin: 0.3rem 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .end {
    display: grid;
    gap: 0.35rem;
    padding-bottom: 0.6rem;
    border-bottom: 1px solid var(--border);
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
