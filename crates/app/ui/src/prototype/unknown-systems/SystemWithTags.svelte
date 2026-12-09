<script lang="ts">
  // PROTOTYPE (#73) variant C: no node at all. The real system card gets a
  // column of "?" tabs on its right edge, one per unknown hole, each with a
  // short dangling stub. Layout is untouched.
  import type { NodeProps } from "@xyflow/svelte";
  import SystemNodeCard from "../../lib/SystemNode.svelte";
  import type { SystemNode } from "../../lib/flow";
  import type { Unknown } from "./stub";

  type Props = NodeProps<SystemNode> & {
    data: SystemNode["data"] & {
      unknowns?: Unknown[];
      open?: string | null;
      onOpen?: (key: string) => void;
    };
  };
  let props: Props = $props();
  const unknowns = $derived(props.data.unknowns ?? []);
</script>

<div class="wrap">
  <SystemNodeCard {...props} />
  {#if unknowns.length > 0}
    <div class="tabs">
      {#each unknowns.slice(0, 4) as u (u.key)}
        <button
          class="tab"
          class:open={props.data.open === u.key}
          class:eol={u.eol !== null}
          title="{u.sig_id} · {u.hole_type ?? 'type ?'}{u.leads_to ? ' → ' + u.leads_to : ''}"
          onclick={(e) => {
            e.stopPropagation();
            props.data.onOpen?.(u.key);
          }}
        >
          <span class="stub"></span>
          <span class="txt">{u.leads_to ?? "?"}</span>
        </button>
      {/each}
      {#if unknowns.length > 4}<span class="more">+{unknowns.length - 4}</span>{/if}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .tabs {
    position: absolute;
    left: 100%;
    top: 0;
    height: 64px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
  }
  .tab {
    all: unset;
    display: flex;
    align-items: center;
    height: 14px;
    cursor: pointer;
    font-size: 9px;
    font-weight: 700;
    color: var(--muted);
  }
  .stub {
    width: 12px;
    border-top: 1px dashed var(--muted);
  }
  .txt {
    min-width: 16px;
    padding: 0 3px;
    border: 1px dashed var(--muted);
    border-radius: 7px;
    text-align: center;
    line-height: 12px;
    background: var(--bg);
  }
  .tab:hover .txt,
  .tab.open .txt {
    border-style: solid;
    border-color: var(--accent);
    color: var(--accent);
  }
  .tab.eol .txt {
    color: var(--eol);
    border-color: var(--eol);
  }
  .more {
    font-size: 9px;
    color: var(--muted);
    padding-left: 14px;
  }
</style>
