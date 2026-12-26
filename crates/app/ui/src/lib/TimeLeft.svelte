<script lang="ts">
  // The time a popup has left (ADR 0016 rule 14): a line along its bottom
  // edge that shrinks to nothing over `ms`, paused while the countdown is
  // held. The popup is positioned and hides its overflow.
  let { ms, held }: { ms: number; held: boolean } = $props();
</script>

<div class="time" class:held style:animation-duration="{ms}ms"></div>

<style>
  .time {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    width: 100%;
    background: var(--accent);
    transform-origin: left;
    animation-name: run-out;
    animation-timing-function: linear;
    animation-fill-mode: forwards;
  }

  .time.held {
    animation-play-state: paused;
  }

  @keyframes run-out {
    to {
      transform: scaleX(0);
    }
  }
</style>
