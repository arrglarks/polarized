<script lang="ts">
  // The About dialog (#367), opened from Settings: the version, the license,
  // CCP's notice and the links, then the long texts, folded. It only shows
  // information, so it may be modal (ADR 0016 rule 2), and Close is its only
  // button. Rust compiles the texts in from the repo's own files.
  import { onMount } from "svelte";
  import { commands, type About } from "./bindings";
  import { CommandRunner } from "./commandRunner.svelte";
  import DialogFrame from "./DialogFrame.svelte";
  import { DialogShell } from "./dialogShell.svelte";
  import type { Focusable } from "./focusFallback";

  let { opener, onClose }: { opener: Focusable | null; onClose: () => void } = $props();

  const shell = new DialogShell({
    get opener() {
      return opener;
    },
    onClose: () => onClose(),
  });

  let about = $state.raw<About | null>(null);
  let closeButton: HTMLButtonElement;
  // Loading the texts or opening a link. Its error shows here: a notice
  // would be behind the modal. Not the shell's command, so Close and Esc
  // work meanwhile: neither changes anything (rule 20 is for edits).
  const command = new CommandRunner();

  onMount(() => {
    void command.run(async () => (about = await commands.getAbout()));
  });

  // After the frame's own effect, which opens the dialog.
  $effect(() => closeButton.focus());

  /** A click on a link. The webview won't follow it: Rust opens its own copy
   * of the address in the system's default browser. */
  function follow(event: MouseEvent, open: () => Promise<unknown>) {
    event.preventDefault();
    void command.run(open);
  }
</script>

<DialogFrame title="About Polarized" width="42rem" {shell}>
  <div class="about">
    <div class="about-text">
      {#if about}
        <p>Polarized <span class="version">{about.version}</span></p>
        <p>
          MIT License. It covers Polarized's own code only. CCP's data and images stay under
          CCP's Developer License Agreement, which allows non-commercial use only.
        </p>
        <p class="ccp">{about.ccp_notice}</p>
        <p class="links">
          <a href={about.repository} onclick={(e) => follow(e, () => commands.openRepository())}
            >Source code</a
          >
          <a href={about.issues} onclick={(e) => follow(e, () => commands.openIssueTracker())}
            >Issue tracker</a
          >
        </p>
      {/if}
      {#if command.failure}
        <p class="error" role="alert">{command.failure}</p>
      {/if}
      {#if about}
        <details>
          <summary>License text</summary>
          <pre>{about.license}</pre>
        </details>
        <details>
          <summary>Third-party notices</summary>
          <pre>{about.third_party_notices}</pre>
        </details>
      {/if}
    </div>
    <div class="actions">
      <button bind:this={closeButton} onclick={shell.dismiss}>Close</button>
    </div>
  </div>
</DialogFrame>

<style>
  /* The text scrolls, and the heading and Close stay in view: what the
     window leaves after the dialog's margins and padding, and its heading. */
  .about {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 7rem - 8px);
  }

  .about-text {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.75rem;
    min-height: 0;
    overflow-y: auto;
    overflow-wrap: anywhere;
    /* Room for the focus ring, which the scrolling box would cut off. */
    margin: 0 -4px;
    padding: 4px;
  }

  p {
    margin: 0;
  }

  a {
    color: var(--accent);
  }

  .ccp {
    color: var(--muted);
    font-size: 0.85rem;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1rem;
  }

  .error {
    color: var(--danger);
    font-size: 0.85rem;
  }

  summary {
    cursor: pointer;
  }

  pre {
    margin: 0.5rem 0 0;
    font-size: 0.75rem;
    white-space: pre-wrap;
  }
</style>
