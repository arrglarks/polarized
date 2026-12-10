// Texts for the signature prompts (spec #100 §4.3, §6.5). Rust works out
// which prompts to show and their candidates; this only words them.
import type { SignaturePrompt } from "./bindings";

/** The question a prompt asks. */
export function promptQuestion(prompt: SignaturePrompt): string {
  switch (prompt.question) {
    case "JumpedThrough":
      return "Which signature did you jump through?";
    case "HoleTo":
      return `Which signature is the hole to ${prompt.far_system_name}?`;
  }
}

/** A key for the connection end a prompt is about: one prompt per end. */
export function promptKey(prompt: SignaturePrompt): string {
  return `${prompt.connection}/${prompt.system_id}`;
}
