<!-- PROTOTYPE, throwaway: "Log out…" and its question. -->
<script lang="ts">
  import { commands, type CharacterEntry } from "../lib/bindings";
  import { logoutQuestion } from "../lib/characters";
  import FollowUpQuestion from "../lib/FollowUpQuestion.svelte";
  let { character }: { character: CharacterEntry } = $props();
  const question = $derived(logoutQuestion(character.name));
</script>

<FollowUpQuestion
  message={question.message}
  detail={question.detail}
  verb="Log out"
  busyVerb="Logging out…"
  danger
  onConfirm={() => commands.logoutCharacter(character.character_id)}
>
  {#snippet control(ask)}
    <button class="danger" onclick={ask}>Log out…</button>
  {/snippet}
</FollowUpQuestion>

<style>
  button {
    justify-self: start;
  }
</style>
