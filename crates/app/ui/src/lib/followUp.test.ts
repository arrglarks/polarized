import { describe, expect, test, vi } from "vitest";
import { FollowUp } from "./followUp.svelte";
import { OnlyOne } from "./onlyOne";

/** A command that runs until the test settles it. */
function slowCommand() {
  let resolve!: () => void;
  let reject!: (e: unknown) => void;
  const done = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { run: vi.fn(() => done), resolve, reject };
}

/** A keydown that records whether a layer marked it handled. */
function key(key: string) {
  const event = {
    key,
    defaultPrevented: false,
    preventDefault: () => (event.defaultPrevented = true),
  };
  return event;
}

describe("FollowUp", () => {
  test("asking opens the question in place of its control", () => {
    const question = new FollowUp(new OnlyOne());
    expect(question.asking).toBe(false);
    question.ask();
    expect(question.asking).toBe(true);
  });

  test("Cancel closes it without running the verb", () => {
    const question = new FollowUp(new OnlyOne());
    const verb = vi.fn(() => Promise.resolve());
    question.ask();
    question.cancel();
    expect(question.asking).toBe(false);
    expect(verb).not.toHaveBeenCalled();
  });

  test("Esc cancels it, and outer layers skip the handled key", () => {
    const question = new FollowUp(new OnlyOne());
    question.ask();
    const esc = key("Escape");
    question.keydown(esc);
    expect(question.asking).toBe(false);
    expect(esc.defaultPrevented).toBe(true);
  });

  test("other keys pass through it", () => {
    const question = new FollowUp(new OnlyOne());
    question.ask();
    const enter = key("Enter");
    question.keydown(enter);
    expect(question.asking).toBe(true);
    expect(enter.defaultPrevented).toBe(false);
  });

  test("only one is open in the window: opening another cancels the first", () => {
    const window = new OnlyOne();
    const first = new FollowUp(window);
    const second = new FollowUp(window);
    const cancelled = vi.fn();
    first.onCancel = cancelled;
    first.ask();
    second.ask();
    expect(first.asking).toBe(false);
    expect(cancelled).toHaveBeenCalledOnce();
    expect(second.asking).toBe(true);
  });

  test("answering runs the verb and closes it once the verb succeeds", async () => {
    const question = new FollowUp(new OnlyOne());
    const verb = slowCommand();
    question.ask();
    const answered = question.answer(verb.run);
    expect(question.busy).toBe(true);
    expect(question.asking).toBe(true);
    verb.resolve();
    await answered;
    expect(question.busy).toBe(false);
    expect(question.asking).toBe(false);
  });

  test("while the verb runs, Esc and Cancel do nothing and a second answer is ignored", async () => {
    const question = new FollowUp(new OnlyOne());
    const verb = slowCommand();
    question.ask();
    const answered = question.answer(verb.run);
    const esc = key("Escape");
    question.keydown(esc);
    question.cancel();
    void question.answer(verb.run);
    expect(question.asking).toBe(true);
    expect(esc.defaultPrevented).toBe(true);
    expect(verb.run).toHaveBeenCalledOnce();
    verb.resolve();
    await answered;
  });

  test("a failed verb keeps the question open with why", async () => {
    const question = new FollowUp(new OnlyOne());
    question.ask();
    await question.answer(() => Promise.reject({ kind: "Io", message: "disk full" }));
    expect(question.asking).toBe(true);
    expect(question.failure).toBe("disk full");
    question.cancel();
    question.ask();
    expect(question.failure).toBeNull();
  });

  test("when its control disappears it closes, and opening another no longer touches it", () => {
    const window = new OnlyOne();
    const first = new FollowUp(window);
    const cancelled = vi.fn();
    first.onCancel = cancelled;
    first.ask();
    first.dispose();
    expect(first.asking).toBe(false);
    new FollowUp(window).ask();
    expect(cancelled).toHaveBeenCalledOnce();
  });
});
