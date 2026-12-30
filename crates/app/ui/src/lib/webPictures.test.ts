import { expect, test } from "vitest";
import { textToSave } from "./savedPicture";
import { mapOf } from "./web/bench/handMade";
import { web, type Picture } from "./web/web";
import { WebPictures, type PictureFiles } from "./webPictures";

const chainOf = (n: number): Picture =>
  web(null, mapOf([1, 2, 3, 4].slice(0, n), ([[1, 2], [2, 3], [3, 4]] as [number, number][]).slice(0, n - 1), { homes: [1] }));
const [ONE, TWO, THREE] = [chainOf(2), chainOf(3), chainOf(4)];

/** Files that are written only when the test says so. */
function disk(files: Record<string, string> = {}) {
  const writes: { mapId: string; text: string; done(): void; fail(e: unknown): void }[] = [];
  const store: PictureFiles = {
    get: async (mapId) => files[mapId] ?? null,
    save: (mapId, text) =>
      new Promise<void>((resolve, fail) => {
        writes.push({ mapId, text, fail, done: () => ((files[mapId] = text), resolve()) });
      }),
  };
  return { store, writes };
}

/** Lets everything run that waits for nothing but its turn. */
const settled = () => new Promise((resolve) => setTimeout(resolve));

function pictures({ store }: ReturnType<typeof disk>) {
  const errors: string[] = [];
  const kept = new WebPictures(store);
  const keep = (mapId: string, picture: Picture) =>
    kept.keep(mapId, { picture, key: "k" }, (e) => errors.push((e as Error).message));
  return { kept, keep, errors };
}

test("a picture is saved as it is kept, and there again after a restart", async () => {
  const files = disk();
  const { kept, keep } = pictures(files);
  expect(await kept.load("a")).toBeNull();
  keep("a", ONE);
  expect(files.writes.map((w) => [w.mapId, w.text])).toEqual([["a", textToSave(ONE)]]);
  files.writes[0].done();
  await settled();
  expect(await kept.load("a")).toEqual({ picture: ONE, key: "k" });

  const { kept: after } = pictures(files);
  expect(after.get("a")).toBeNull();
  // Whatever the map is now, the picture has to be brought up to date.
  expect(await after.load("a")).toMatchObject({ picture: { cards: ONE.cards }, key: null });
  expect(await after.load("b")).toBeNull();
});

test("saves of a map are written one after the other, and only the newest of those waiting", async () => {
  const files = disk();
  const { keep } = pictures(files);
  keep("a", ONE);
  keep("a", TWO);
  keep("a", THREE);
  keep("b", TWO);
  expect(files.writes.map((w) => w.mapId)).toEqual(["a", "b"]);
  files.writes[0].done();
  await settled();
  expect(files.writes.slice(2).map((w) => [w.mapId, w.text])).toEqual([["a", textToSave(THREE)]]);
});

test("a picture that says the same in its file isn't written again", async () => {
  const files = disk();
  const { keep } = pictures(files);
  keep("a", ONE);
  files.writes[0].done();
  await settled();
  keep("a", { ...ONE, tries: 5 });
  expect(files.writes).toHaveLength(1);
  keep("a", TWO);
  expect(files.writes).toHaveLength(2);
});

test("a save that fails is told of once, until one works again, and the next picture is saved all the same", async () => {
  const files = disk();
  const { keep, errors } = pictures(files);
  const no = { kind: "Storage", message: "the disk is full" };
  keep("a", ONE);
  files.writes[0].fail(no);
  await settled();
  const told = "The picture of the map couldn't be saved, so the map may be arranged differently after a restart: the disk is full";
  expect(errors).toEqual([told]);
  keep("a", TWO);
  files.writes[1].fail(no);
  await settled();
  expect(errors).toEqual([told]);
  keep("a", TWO);
  files.writes[2].done();
  await settled();
  keep("a", ONE);
  files.writes[3].fail(no);
  await settled();
  expect(errors).toEqual([told, told]);
});

test.each(["UnknownMap", "ShutDown"])("a save that comes too late for its map (%s) is no problem to tell of", async (kind) => {
  const files = disk();
  const { keep, errors } = pictures(files);
  keep("a", ONE);
  files.writes[0].fail({ kind, message: "gone" });
  await settled();
  expect(errors).toEqual([]);
});

test("a file that can't be got counts as none", async () => {
  const kept = new WebPictures({ get: () => Promise.reject(new Error("no")), save: async () => {} });
  expect(await kept.load("a")).toBeNull();
});

test("a map that is left loses its picture, so that it starts anew if it is joined again", async () => {
  const files = disk();
  const { kept, keep } = pictures(files);
  keep("a", ONE);
  keep("b", ONE);
  keep("a", TWO);
  kept.keepOnly(["b"]);
  expect(kept.get("a")).toBeNull();
  expect(kept.get("b")).not.toBeNull();
  // What waited for the save before it isn't written any more.
  files.writes[0].done();
  await settled();
  expect(files.writes).toHaveLength(2);
  // The same picture again is written, as the file went with the map.
  keep("a", ONE);
  expect(files.writes).toHaveLength(3);
});
