<script lang="ts">
  // PROTOTYPE (#181) B: creating or joining as steps. A gated map can't be
  // finished without at least one character that passes and has its gate
  // login, so you never land on a gated map you can't sync.
  import CharCheck from "../CharCheck.svelte";
  import Dialog from "../Dialog.svelte";
  import PolicyList from "../PolicyList.svelte";
  import PolicyPicker from "../PolicyPicker.svelte";
  import {
    ANONYMITY_WARNING,
    createMap,
    gateLogin,
    inviteKind,
    JOIN_POLICY,
    joinMap,
    ownGate,
    policyNames,
    proto,
    type Policy,
  } from "../state.svelte";

  let { mode, onClose }: { mode: "create" | "join"; onClose: () => void } = $props();

  let name = $state("");
  let invite = $state("");
  let gated = $state(true);
  let picked = $state<Policy>([]);
  let chosen = $state<number[]>([]);
  let loggingIn = $state<number | null>(null);
  let understood = $state(false);
  let step = $state(0);

  const policy = $derived(mode === "join" ? JOIN_POLICY : picked);
  const isGated = $derived(mode === "join" ? inviteKind(invite) === "gated" : gated);

  type Step = "name" | "invite" | "access" | "policy" | "chars" | "confirm";
  const steps = $derived<Step[]>(
    mode === "create"
      ? isGated
        ? ["name", "policy", "chars", "confirm"]
        : ["name"]
      : isGated
        ? ["invite", "access", "chars", "confirm"]
        : ["invite"],
  );
  const LABEL: Record<Step, string> = {
    name: "Name",
    invite: "Invite",
    access: "Who can join",
    policy: "Who can join",
    chars: "Your characters",
    confirm: "Check",
  };
  const at = $derived(steps[Math.min(step, steps.length - 1)]);
  const last = $derived(step >= steps.length - 1);

  const ready = $derived(chosen.filter((id) => proto.chars.find((c) => c.id === id)?.gateLogin));
  const canNext = $derived.by(() => {
    switch (at) {
      case "name":
        return name.trim() !== "";
      case "invite":
        return inviteKind(invite) !== null;
      case "policy":
        return picked.length > 0;
      case "access":
        return true;
      case "chars":
        return ready.length > 0 && ready.length === chosen.length;
      case "confirm":
        return understood;
    }
  });

  async function login(id: number) {
    loggingIn = id;
    await gateLogin(id);
    loggingIn = null;
  }

  function finish() {
    if (mode === "create") createMap(name.trim(), isGated ? picked : null, isGated ? chosen : []);
    else joinMap(invite, isGated ? chosen : []);
    onClose();
  }
</script>

<Dialog title={mode === "create" ? "Create a map" : "Join a map"} width="36rem" {onClose}>
  {#if steps.length > 1}
    <ol class="steps">
      {#each steps as s, i (s)}
        <li class:done={i < step} class:at={i === step}>{LABEL[s]}</li>
      {/each}
    </ol>
  {/if}

  {#if at === "name"}
    <label class="field">
      Name
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={name} autofocus />
    </label>
    <label class="toggle">
      <input type="checkbox" bind:checked={gated} />
      <span>
        <b>Gate this map</b> on corporation and alliance membership
        <span class="help">Only characters in corps and alliances you choose can join, and anyone who leaves them loses access.</span>
      </span>
    </label>
  {:else if at === "invite"}
    <label class="field">
      Invite
      <!-- svelte-ignore a11y_autofocus -->
      <textarea bind:value={invite} autofocus rows="4" spellcheck="false" placeholder="polarized:…"></textarea>
    </label>
    <p class="help">Prototype: paste anything. Text with “open” in it is an ungated invite.</p>
  {:else if at === "policy"}
    <p class="help" style="margin-top:0">Which corps and alliances may join {name}?</p>
    <PolicyPicker bind:policy={picked} />
    <p class="help">Fixed for the map's life. To change it later, you move to a new map.</p>
  {:else if at === "access"}
    <p><b>Rift Night Ops is gated.</b> Only characters in these can join:</p>
    <PolicyList {policy} />
    <p class="warning">{ANONYMITY_WARNING}</p>
  {:else if at === "chars"}
    <p class="help" style="margin-top:0">
      Choose who you'll be on this map. Each one needs a <b>gate login</b>: a second EVE login that
      only proves who it is to members, with no access to your character.
    </p>
    <ul class="chars">
      {#each proto.chars as c (c.id)}
        {@const g = ownGate(c, policy)}
        {@const ok = g.kind === "passes" || g.kind === "grace"}
        <li class:off={!ok}>
          <label>
            <input
              type="checkbox"
              disabled={!ok}
              checked={chosen.includes(c.id)}
              onchange={(e) =>
                (chosen = e.currentTarget.checked ? [...chosen, c.id] : chosen.filter((x) => x !== c.id))}
            />
            <b>{c.name}</b>
          </label>
          <CharCheck {c} {policy} />
          <span class="gl">
            {#if !ok}
              —
            {:else if c.gateLogin}
              gate login ✓
            {:else if chosen.includes(c.id)}
              <button class="primary" disabled={loggingIn !== null} onclick={() => login(c.id)}>
                {loggingIn === c.id ? "In your browser…" : "Gate login"}
              </button>
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {:else if at === "confirm"}
    <dl>
      <dt>Map</dt>
      <dd>{mode === "create" ? name : "Rift Night Ops"}</dd>
      <dt>Who can join</dt>
      <dd>{policyNames(policy).join(", ")}</dd>
      <dt>You're shown as</dt>
      <dd>{chosen.map((id) => proto.chars.find((c) => c.id === id)!.name).join(", ")}</dd>
    </dl>
    <label class="toggle warning">
      <input type="checkbox" bind:checked={understood} />
      <span>{ANONYMITY_WARNING} I understand.</span>
    </label>
  {/if}

  <div class="actions">
    <button type="button" onclick={onClose}>Cancel</button>
    <span class="grow"></span>
    {#if step > 0}<button onclick={() => step--}>Back</button>{/if}
    {#if last}
      <button class="primary" disabled={!canNext} onclick={finish}>{mode === "create" ? "Create" : "Join"}</button>
    {:else}
      <button class="primary" disabled={!canNext} onclick={() => step++}>Next</button>
    {/if}
  </div>
</Dialog>

<style>
  .steps {
    display: flex;
    gap: 0.25rem;
    margin: -0.25rem 0 1rem;
    padding: 0;
    list-style: none;
    counter-reset: s;
    font-size: 0.8rem;
  }
  .steps li {
    flex: 1;
    padding: 0.25rem 0.4rem;
    border-bottom: 3px solid var(--border);
    color: var(--muted);
    counter-increment: s;
  }
  .steps li::before {
    content: counter(s) ". ";
  }
  .steps li.done {
    border-color: var(--accent);
  }
  .steps li.at {
    border-color: var(--accent);
    color: var(--text);
    font-weight: 600;
  }
  .toggle {
    display: flex;
    gap: 0.5rem;
    align-items: start;
  }
  .toggle .help {
    display: block;
  }
  .chars {
    display: grid;
    gap: 0.5rem;
    margin: 0.5rem 0 0;
    padding: 0;
    list-style: none;
  }
  .chars li {
    display: grid;
    grid-template-columns: 9rem 1fr auto;
    align-items: center;
    gap: 0.5rem;
  }
  .chars li.off {
    opacity: 0.65;
  }
  .gl {
    font-size: 0.85rem;
    color: var(--accent);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.3rem 1rem;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
</style>
