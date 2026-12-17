import { describe, expect, test } from "vitest";
import { SearchAnswers } from "./systemSearch";

/** A search whose answers the test hands out by hand. */
function controlledSearch() {
  const pending = new Map<string, { resolve: (hits: string[]) => void; reject: (e: unknown) => void }>();
  const find = (query: string) =>
    new Promise<string[]>((resolve, reject) => pending.set(query, { resolve, reject }));
  return {
    find,
    answer: (query: string, hits: string[]) => pending.get(query)!.resolve(hits),
    fail: (query: string) => pending.get(query)!.reject(new Error("search failed")),
  };
}

function setup() {
  const search = controlledSearch();
  let shown: string[] = [];
  const answers = new SearchAnswers<string>(search.find, (hits) => (shown = hits));
  return { search, answers, shown: () => shown };
}

describe("SearchAnswers", () => {
  test("offers the first hit once the current query's answer arrives", async () => {
    const { search, answers, shown } = setup();
    const asked = answers.ask("jit");
    search.answer("jit", ["Jita", "Jitaw"]);
    await asked;
    expect(shown()).toEqual(["Jita", "Jitaw"]);
    expect(answers.committable()).toBe("Jita");
  });

  test("offers nothing to commit while a newer search is pending", async () => {
    const { search, answers, shown } = setup();
    const first = answers.ask("ji");
    search.answer("ji", ["Jita"]);
    await first;
    const second = answers.ask("jitaw");
    // The previous query's hits still show, but Enter mustn't take them.
    expect(shown()).toEqual(["Jita"]);
    expect(answers.committable()).toBeUndefined();
    search.answer("jitaw", ["Jitaw"]);
    await second;
    expect(answers.committable()).toBe("Jitaw");
  });

  test("an older search answering late doesn't replace the newer answer", async () => {
    const { search, answers, shown } = setup();
    const first = answers.ask("ji");
    const second = answers.ask("jitaw");
    search.answer("jitaw", ["Jitaw"]);
    await second;
    search.answer("ji", ["Jita"]);
    await first;
    expect(shown()).toEqual(["Jitaw"]);
    expect(answers.committable()).toBe("Jitaw");
  });

  test("after clearing, a search still running doesn't bring hits back", async () => {
    const { search, answers, shown } = setup();
    const running = answers.ask("jita");
    answers.clear();
    expect(shown()).toEqual([]);
    search.answer("jita", ["Jita"]);
    await running;
    expect(shown()).toEqual([]);
    expect(answers.committable()).toBeUndefined();
  });

  test("a failed search offers no hit from an earlier query and doesn't reject", async () => {
    const { search, answers, shown } = setup();
    const first = answers.ask("ji");
    search.answer("ji", ["Jita"]);
    await first;
    const second = answers.ask("jitaw");
    search.fail("jitaw");
    await expect(second).resolves.toBeUndefined();
    expect(shown()).toEqual([]);
    expect(answers.committable()).toBeUndefined();
  });

  test("before anything is asked there is nothing to commit", () => {
    const { answers } = setup();
    expect(answers.committable()).toBeUndefined();
  });
});
