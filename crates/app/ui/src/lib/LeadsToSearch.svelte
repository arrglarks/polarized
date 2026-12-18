<script lang="ts">
  // "Leads to" (spec #100 §5; spec #316 §17): names the system a wormhole
  // signature leads to, with the system search labelled "Leads to". Rust
  // claims it onto the one connection there whose end is open, or adds a
  // new hole. With several open ends, a follow-up question asks which, in
  // the search's place: each hole and "A new hole" are list options, and
  // picking one answers it; Esc or Cancel returns to the search. On a
  // founding signature (spec #100 §8), naming another system or "Unknown"
  // previews the cascade removal of its connection instead: its question
  // (spec #316 §13) takes the search's place, and its verb writes it.
  import { commands, type ConnectionPick, type LeadsTo, type MapId, type SystemHit } from "./bindings";
  import { clock } from "./clock.svelte";
  import type { Focusable } from "./focusFallback";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { FollowUp } from "./followUp.svelte";
  import { holeChoices, whichHoleQuestion, type HoleChoice } from "./leadsTo";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    mapId,
    system,
    sigId,
    founding = false,
    run,
    onDone,
    fallback,
  }: {
    mapId: MapId;
    /** The system the signature is in. */
    system: number;
    sigId: string;
    /** The signature founded its connection: it can be set back to
     * "Unknown" here too. */
    founding?: boolean;
    /** Runs an edit, showing its error if it fails. */
    run: (edit: () => Promise<unknown>) => Promise<unknown>;
    /** Called once the signature leads somewhere, or its correction is
     * confirmed. */
    onDone?: () => void;
    /** Where focus goes once the search has closed after an answer. */
    fallback?: () => Focusable | null | undefined;
  } = $props();

  /** The named system and its open holes, while the question asks which. */
  let choosing = $state<{ target: SystemHit; choices: HoleChoice[] } | null>(null);
  const which = new FollowUp();
  let follow = $state<ReturnType<typeof FollowUpQuestion>>();
  /** What the last option picked did: only a claim closes the search. A
   * correction's removal question opens in the search's place instead. */
  let chosen: LeadsTo["kind"] | null = null;

  const afterwards: Focusable = {
    get isConnected() {
      return !!fallback?.()?.isConnected;
    },
    focus: (options) => fallback?.()?.focus(options),
  };

  function leadTo(target: SystemHit, pick: ConnectionPick) {
    return commands.leadTo(mapId, system, sigId, target.id, pick);
  }

  /** A pick in the search. A founding signature's correction opens its
   * removal question, through Rust's preview. */
  async function name(target: SystemHit) {
    const answer: { outcome?: LeadsTo } = {};
    await run(async () => {
      answer.outcome = await leadTo(target, { kind: "Decide" });
    });
    const outcome = answer.outcome;
    if (outcome?.kind === "Choose") ask(target, outcome.connections);
    else if (outcome?.kind === "Done") onDone?.();
  }

  function ask(target: SystemHit, holes: Parameters<typeof holeChoices>[0]) {
    choosing = { target, choices: holeChoices(holes, clock.now) };
    follow?.open();
  }

  /** A list option: answers the question with that hole. If the holes
   * changed meanwhile, it stays open with the new ones. */
  async function choose(pick: ConnectionPick) {
    const target = choosing?.target;
    if (!target) return;
    const outcome = await leadTo(target, pick);
    chosen = outcome.kind;
    if (outcome.kind === "Choose") {
      choosing = { target, choices: holeChoices(outcome.connections, clock.now) };
      throw new Error(`The open holes to ${target.name} changed. Pick again.`);
    }
  }

  /** Only a founding signature offers it: it previews its correction,
   * whose question opens in the search's place. */
  function unknown() {
    run(() => commands.leadToUnknown(mapId, system, sigId));
  }
</script>

<RemovalQuestion
  trigger={{ kind: "LeadsTo", system, sig_id: sigId }}
  {fallback}
  onAnswered={onDone}
>
  {#snippet control()}
    <!-- While it asks which hole, a Leads to menu stays open on an outside
         press: the user may be looking at the holes on the map. -->
    <div class="which" data-holds-open={which.asking || undefined}>
      <FollowUpQuestion
        bind:this={follow}
        question={which}
        message={choosing ? whichHoleQuestion(choosing.target.name) : ""}
        onAnswered={() => chosen === "Done" && onDone?.()}
        fallback={afterwards}
      >
        {#snippet control()}
          <SystemSearch
            label="Leads to"
            quickPicks
            search={(q) => commands.searchLeadsTo(mapId, system, q)}
            onPick={name}
          />
          {#if founding}
            <button class="unknown" onclick={unknown}>Unknown</button>
          {/if}
        {/snippet}
        {#snippet answers(answer)}
          <div class="options" role="listbox" aria-label="Holes">
            {#each choosing?.choices ?? [] as choice, i (i)}
              <button
                type="button"
                class="option"
                role="option"
                aria-selected="false"
                onclick={() => answer(() => choose(choice.pick))}>{choice.label}</button
              >
            {/each}
          </div>
        {/snippet}
      </FollowUpQuestion>
    </div>
  {/snippet}
</RemovalQuestion>

<style>
  .which {
    display: contents;
  }

  .unknown {
    justify-self: start;
  }
</style>
