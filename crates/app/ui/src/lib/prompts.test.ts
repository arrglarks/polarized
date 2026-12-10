import { describe, expect, test } from "vitest";
import type { SignaturePrompt } from "./bindings";
import { promptKey, promptQuestion } from "./prompts";

function prompt(extra: Partial<SignaturePrompt> = {}): SignaturePrompt {
  return {
    question: "JumpedThrough",
    connection: "31000007:31000709",
    system_id: 31000709,
    far_system_id: 31000007,
    far_system_name: "J105443",
    candidates: ["ABC-123", "DEF-456"],
    ...extra,
  };
}

describe("promptQuestion", () => {
  test("after a jump with several candidates it asks which was jumped through", () => {
    expect(promptQuestion(prompt())).toBe("Which signature did you jump through?");
  });

  test("otherwise it asks which is the hole to the far system", () => {
    expect(promptQuestion(prompt({ question: "HoleTo" }))).toBe(
      "Which signature is the hole to J105443?",
    );
  });
});

test("a prompt is keyed by its connection end", () => {
  expect(promptKey(prompt())).toBe("31000007:31000709/31000709");
  expect(promptKey(prompt({ system_id: 31000007 }))).not.toBe(promptKey(prompt()));
});
