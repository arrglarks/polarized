import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_EMBED, MAX_MESSAGE, announcement, split, toDiscord } from "./announce-release.mjs";

const REPO = "https://github.com/arrglarks/polarized";
const release = (body) => ({
  name: "Polarized 1.2.0",
  tag_name: "v1.2.0",
  html_url: `${REPO}/releases/tag/v1.2.0`,
  body,
});
const size = ({ embeds }) => embeds.reduce((sum, e) => sum + (e.title ?? "").length + e.description.length, 0);

test("issue numbers become links, except in code, links and URLs", () => {
  assert.equal(
    toDiscord("Fixed. (#12, #345)", REPO),
    `Fixed. ([#12](${REPO}/issues/12), [#345](${REPO}/issues/345))`,
  );
  const untouched = "`#12` [see #12](https://example.com/#12) https://example.com/#12 a#12";
  assert.equal(toDiscord(untouched, REPO), untouched);
});

test("GitHub's alert markers become bold words", () => {
  assert.equal(toDiscord("> [!IMPORTANT]\r\n> Update.\r\n", REPO), "> **Important**\n> Update.");
});

test("the paragraph about installing is left out", () => {
  const notes = "> Update.\n\nPolarized 1.2.0 for Linux (x86_64) and macOS. See the README.\n\n## Fixes\n\n- One";
  assert.equal(toDiscord(notes, REPO), "> Update.\n\n## Fixes\n\n- One");
});

test("short notes make one embed, titled with a link to the release", () => {
  const { embeds } = announcement(release("## Fixes\n\n- One"));
  assert.equal(embeds.length, 1);
  assert.equal(embeds[0].title, "Polarized 1.2.0");
  assert.equal(embeds[0].url, `${REPO}/releases/tag/v1.2.0`);
  assert.equal(embeds[0].description, "## Fixes\n\n- One");
});

test("everyone is pinged", () => {
  const { content, allowed_mentions } = announcement(release("- One"));
  assert.equal(content, "@everyone");
  // Without this, Discord shows the mention but notifies nobody.
  assert.deepEqual(allowed_mentions, { parse: ["everyone"] });
});

test("longer notes are split at a heading", () => {
  const first = `## New\n\n${"a".repeat(3000)}`;
  const second = `## Fixes\n\n${"b".repeat(2000)}`;
  const message = announcement(release(`${first}\n\n${second}`));
  assert.deepEqual(message.embeds.map((e) => e.description), [first, second]);
  assert.equal(message.embeds[1].title, undefined);
});

test("notes too long for a message are cut after a section, with a link to the rest", () => {
  const section = (name) => `## ${name}\n\n${"a".repeat(2500)}`;
  const message = announcement(release(["One", "Two", "Three"].map(section).join("\n\n")));
  assert.equal(message.embeds.length, 2);
  assert.ok(message.embeds[1].description.startsWith("## Two"));
  assert.ok(message.embeds[1].description.endsWith(`**[Read the rest on GitHub](${REPO}/releases/tag/v1.2.0)**`));
  assert.ok(size(message) <= MAX_MESSAGE);
});

test("a section too long for an embed is split between lines", () => {
  const message = announcement(release(`## New\n\n${`- ${"a".repeat(97)}\n`.repeat(90)}`));
  assert.ok(message.embeds.length > 1);
  assert.ok(message.embeds.every((e) => e.description.length <= MAX_EMBED));
  assert.ok(size(message) <= MAX_MESSAGE);
  assert.match(message.embeds.at(-1).description, /a{97}\n\n\*\*\[Read the rest/);
});

test("splitting loses nothing when all of it fits", () => {
  const notes = "intro\n\n## One\n\n- a\n- b\n\n## Two\n\n- c\n";
  const { parts, cut } = split(notes, 20, 100);
  assert.equal(parts.join(""), notes);
  assert.equal(cut, false);
});

test("empty notes, or a single endless line, still make a message", () => {
  assert.equal(announcement(release(null)).embeds[0].title, "Polarized 1.2.0");
  assert.match(announcement(release("a".repeat(7000))).embeds[0].description, /^\*\*\[Read the rest/);
});
