<script lang="ts">
  // The top bar's Network menu (#265), in groups as Settings is (#796,
  // `GroupedPanel`): the active map's peers; who gets into a gated map; and
  // Tor, EVE-Scout's feed and zKillboard's (#500), as status only, but for
  // the links to both. Its button's colour says how all of them are
  // (`networkHealth`). A gated map's peers also show each peer's gate
  // characters as this member last checked them. Its Access group has its
  // access policy and who this member is shown as (ADR 0014), and, for a map
  // with an owner key, its owner, managers and ACL, which the owner and
  // managers edit here (ADR 0018, `AclSection`), and the owner's controls
  // for its managers and ownership (`OwnershipControls`, #406).
  import { onMount } from "svelte";
  // Pre-shrunk copies of the logo: WebKitGTK shrinks the full-size PNG with
  // a cheap filter and pixelates it (#267), while WKWebView doesn't.
  import dog16 from "../assets/eve-scout-dog-16.png";
  import dog32 from "../assets/eve-scout-dog-32.png";
  import dog48 from "../assets/eve-scout-dog-48.png";
  import {
    commands,
    events,
    type ActiveMapPeers,
    type EveScoutFeed,
    type EveScoutImport,
    type Kills,
    type MapEntry,
    type TorState,
  } from "./bindings";
  import { clock, useClock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import EveScoutBadge from "./EveScoutBadge.svelte";
  import {
    EVE_SCOUT_WEBSITE,
    eveScoutDanger,
    eveScoutHelp,
    eveScoutText,
    openEveScout,
    SHOW_EVE_SCOUT_LOGO,
  } from "./eveScout";
  import { feedsTrouble } from "./feeds";
  import AclSection from "./AclSection.svelte";
  import { kindLabel, policyNameText } from "./gated";
  import GroupedPanel from "./GroupedPanel.svelte";
  import { networkHealth } from "./network";
  import NetworkButton from "./NetworkButton.svelte";
  import { type NetworkGroupId, networkGroups } from "./networkGroups";
  import OwnershipControls from "./OwnershipControls.svelte";
  import { shownGroup } from "./panelGroups";
  import {
    affiliationText,
    gateStandingText,
    mapRefusalText,
    peerStateText,
    shownAsText,
    syncedText,
    torHelp,
    torText,
  } from "./sharing";
  import { subscribe } from "./topic";
  import {
    killFeedHelp,
    killFeedText,
    openZkillboard,
    ZKILLBOARD_WEBSITE,
  } from "./zkillboard";

  let {
    tor,
    map,
    feed,
    eveScoutImport,
    onError,
  }: {
    tor: TorState;
    /** The active map's entry in the `maps` topic, `null` with no maps. */
    map: MapEntry | null;
    feed: EveScoutFeed;
    /** The active map's switch, `null` until its view has arrived. */
    eveScoutImport: EveScoutImport | null;
    onError: (e: unknown) => void;
  } = $props();

  let peers = $state.raw<ActiveMapPeers | null>(null);
  let kills = $state.raw<Kills | null>(null);

  const current = $derived(map && peers?.map_id === map.map_id ? peers : null);
  const list = $derived(current?.peers ?? []);
  const gate = $derived(current?.gate ?? null);
  const ownership = $derived(current?.ownership ?? null);
  const killFeed = $derived(kills?.feed ?? null);
  // EVE-Scout's feed only counts for a map known to import it.
  const feedCounts = $derived(eveScoutImport?.on ?? false);
  const health = $derived(networkHealth(tor, map, feed, feedCounts, killFeed));
  const feeds = $derived(feedsTrouble(eveScoutDanger(feed, feedCounts), killFeed));
  const importOn = $derived(eveScoutImport?.on ?? true);

  /** The group picked last, which shows while it is there, also when the menu
   * opens again. */
  let picked = $state<NetworkGroupId>("peers");
  const groups = $derived(networkGroups({ tor, map, gate, ownership, feeds }));
  const shown = $derived(shownGroup(groups, picked));

  onMount(() => {
    const stop = subscribe(
      events.activeMapPeers,
      commands.getActiveMapPeers,
      (v) => (peers = v),
      onError,
    );
    const stopKills = subscribe(events.kills, commands.getKills, (v) => (kills = v), onError);
    const stopClock = useClock();
    return () => {
      stop();
      stopKills();
      stopClock();
    };
  });
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <NetworkButton {health} {attrs} />
  {/snippet}
  {#snippet children()}
    <GroupedPanel
      label="Network"
      name="network-panel"
      {groups}
      picked={shown}
      onPick={(group) => (picked = group)}
    >
      {#if map && shown === "peers"}
        {#if map.refusal}
          <p class="trouble">{mapRefusalText(map.refusal)}</p>
        {/if}
        {#if list.length === 0}
          <p class="muted">
            Nobody else is on this map yet. Copy an invite in the Map menu and
            send it privately to the people you map with.
          </p>
        {:else}
          <ul class="peer-list">
            {#each list as peer (peer.address)}
              <li data-state={peer.state.kind}>
                <span class="address" title={peer.address}>{peer.short_address}</span>
                <span
                  class="state"
                  class:trouble={peer.state.kind === "Refused" || peer.state.kind === "Dropped"}
                >
                  {peerStateText(peer.state, clock.now)}
                </span>
                <span class="synced">{syncedText(peer.synced_at, clock.now)}</span>
                {#if peer.characters.length > 0}
                  <ul class="gate-characters" aria-label="Gate characters">
                    {#each peer.characters as c (c.character_id)}
                      <li class="gate-character" data-gate={c.gate.kind}>
                        <span class="name" class:struck={c.left_out}>
                          {c.name ?? `#${c.character_id}`}
                        </span>
                        <span class="affiliation">{affiliationText(c)}</span>
                        <span class="standing" class:trouble={c.left_out}>
                          {gateStandingText(c.gate, clock.now)}
                        </span>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {:else if shown === "integrations"}
        <div class="integrations">
          <section class="tor" data-kind={tor.kind} aria-label="Tor">
            <h4>Tor</h4>
            <p class="tor-state" class:trouble={tor.kind === "Failed"}>{torText(tor, clock.now)}</p>
            <p class="muted">{torHelp(tor)}</p>
          </section>
          <section class="eve-scout" data-kind={importOn ? feed.state.kind : "Off"} aria-label="EVE-Scout">
            <h4>
              {#if SHOW_EVE_SCOUT_LOGO}
                <img src={dog16} srcset="{dog16} 1x, {dog32} 2x, {dog48} 3x" alt="" />
                EVE-Scout
              {:else}
                <EveScoutBadge />
              {/if}
            </h4>
            <p class:trouble={eveScoutDanger(feed, importOn)}>
              {eveScoutText(feed.state, clock.now, map && importOn)}
            </p>
            <p class="muted">{eveScoutHelp(feed.state, importOn)}</p>
            <p>
              <a href={EVE_SCOUT_WEBSITE} onclick={(e) => openEveScout(e, onError)}>Open eve-scout.com</a>
            </p>
          </section>
          {#if killFeed}
            {@const help = killFeedHelp(killFeed.state, clock.now)}
            <section class="zkillboard" data-kind={killFeed.state.kind} aria-label="zKillboard">
              <h4>zKillboard</h4>
              <p class:trouble={killFeed.danger}>{killFeedText(killFeed.state, clock.now)}</p>
              {#if help}<p class="muted">{help}</p>{/if}
              <p>
                <a href={ZKILLBOARD_WEBSITE} onclick={(e) => openZkillboard(e, onError)}>Open zkillboard.com</a>
              </p>
            </section>
          {/if}
        </div>
      {/if}
      {#if map?.gated}
        <!-- Hidden, not gone, while another group shows: a character being
             added, a refusal or a question in it is there on the way back. -->
        {#key map.map_id}
          <div class="access" hidden={shown !== "access"}>
            {#if gate}
              <section class="gate" aria-label="Access policy">
                <p><b>Gated:</b> members must be in</p>
                <ul class="policy">
                  {#each gate.policy as entry (`${entry.kind}:${entry.id}`)}
                    <li><span class="kind">{kindLabel(entry.kind)}</span> {policyNameText(entry)}</li>
                  {/each}
                </ul>
                <p class="muted shown-as">{shownAsText(gate.shown_as)}</p>
              </section>
              {#if gate.acl}
                <AclSection mapId={map.map_id} acl={gate.acl} {onError} />
              {/if}
            {/if}
            {#if ownership}
              <OwnershipControls mapId={map.map_id} controls={ownership} {onError} />
            {/if}
          </div>
        {/key}
      {/if}
    </GroupedPanel>
  {/snippet}
</DisclosureMenu>

<style>
  .tor[data-kind="Ready"] .tor-state {
    color: var(--accent);
  }

  .access:not([hidden]),
  .integrations,
  .integrations section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }

  .integrations {
    gap: 0.75rem;
  }

  .integrations section + section {
    padding-top: 0.75rem;
    border-top: 1px solid var(--border);
  }

  h4 {
    margin: 0;
    font-size: 0.9rem;
  }

  .eve-scout h4 {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  img {
    width: 1.1rem;
    height: 1.1rem;
  }

  a {
    color: var(--accent);
  }

  ul {
    display: grid;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: 0.75rem;
  }

  .address {
    font-family: ui-monospace, monospace;
    font-weight: 600;
  }

  .state {
    text-align: right;
  }

  .synced {
    grid-column: 1 / span 2;
    color: var(--muted);
    font-size: 0.85rem;
  }

  li[data-state="Connected"] .state {
    color: var(--accent);
  }

  .gate {
    display: grid;
    gap: 0.25rem;
    font-size: 0.9rem;
  }

  .policy {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
  }

  .policy li {
    display: block;
  }

  .kind {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .gate-characters {
    grid-column: 1 / span 2;
    gap: 0.2rem;
    margin-left: 1rem;
    font-size: 0.85rem;
  }

  .gate-character {
    grid-template-columns: minmax(6rem, auto) 1fr;
  }

  .gate-character .standing {
    grid-column: 2;
    color: var(--muted);
  }

  .gate-character .standing.trouble {
    color: var(--danger);
  }

  .gate-character[data-gate="Grace"] .standing {
    color: var(--eol-4h);
  }

  .struck {
    color: var(--danger);
    text-decoration: line-through;
  }

  .affiliation {
    color: var(--muted);
  }

  .trouble {
    color: var(--danger);
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--muted);
  }
</style>
