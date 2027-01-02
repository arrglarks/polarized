#!/usr/bin/env node
// Posts a published release's notes to Discord, through a channel's webhook,
// and pings @everyone.
//
//   scripts/announce-release.mjs <tag>             posts them
//   scripts/announce-release.mjs <tag> --dry-run   prints the message instead
//
// Needs `gh`, logged in, and the webhook's URL in DISCORD_WEBHOOK_URL. Run by
// .github/workflows/announce-release.yml.

import { execFile } from "node:child_process";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);

// Discord's limits. The one for a message counts its embeds' titles too.
export const MAX_TITLE = 256;
export const MAX_EMBED = 4096;
export const MAX_MESSAGE = 6000;

/** The website's accent colour, as a bar beside the notes. */
const COLOR = 0x2878c8;

/** Release notes in GitHub's Markdown, as Discord shows them best. */
export function toDiscord(notes, repoUrl) {
  return (
    notes
      .replace(/\r\n/g, "\n")
      // How to download and install it, the same in every release.
      .replace(/^Polarized \S+ for Linux .*\n*/m, "")
      .replace(/^> \[!([A-Z])([A-Z]+)\][ \t]*$/gm, (_, first, rest) => `> **${first}${rest.toLowerCase()}**`)
      // Code, links and bare URLs come first, so that a # in them stays.
      .replace(/`[^`\n]*`|\[[^\]\n]*\]\([^)\n]*\)|https?:\/\/\S+|(?<!\w)#(\d+)\b/g, (match, issue) =>
        issue ? `[#${issue}](${repoUrl}/issues/${issue})` : match,
      )
      .trim()
  );
}

/**
 * The notes in parts of at most `maxPart` characters, `maxTotal` together,
 * split before a `##` heading, or between lines in a section that is too long
 * for one part. `cut` says whether some of the notes didn't fit.
 */
export function split(notes, maxPart, maxTotal) {
  const blocks = notes
    .split(/(?<=\n)(?=## )/)
    .flatMap((section) => (section.length <= maxPart ? [section] : section.split(/(?<=\n)/)));
  const parts = [];
  let total = 0;
  for (const block of blocks) {
    if (block.length > maxPart || total + block.length > maxTotal) return { parts, cut: true };
    if (parts.length && parts.at(-1).length + block.length <= maxPart) parts[parts.length - 1] += block;
    else parts.push(block);
    total += block.length;
  }
  return { parts, cut: false };
}

/** The webhook message for a release, as GitHub's API describes it. */
export function announcement(release) {
  const url = release.html_url;
  const title = (release.name || release.tag_name).slice(0, MAX_TITLE);
  const more = `\n\n**[Read the rest on GitHub](${url})**`;
  const notes = toDiscord(release.body ?? "", url.replace(/\/releases\/.*/, ""));
  const { parts, cut } = split(notes, MAX_EMBED - more.length, MAX_MESSAGE - title.length - more.length);
  const texts = parts.map((part) => part.trim()).filter(Boolean);
  if (!texts.length) texts.push("");
  if (cut) texts.push((texts.pop() + more).trim());
  return {
    content: "@everyone",
    embeds: texts.map((description, i) => ({ ...(i === 0 && { title, url }), description, color: COLOR })),
    allowed_mentions: { parse: ["everyone"] },
  };
}

async function main() {
  const args = process.argv.slice(2);
  const dryRun = args.includes("--dry-run");
  const [tag, ...rest] = args.filter((arg) => arg !== "--dry-run");
  if (!tag || tag.startsWith("-") || rest.length) throw new Error("usage: announce-release.mjs <tag> [--dry-run]");
  const webhook = process.env.DISCORD_WEBHOOK_URL;
  if (!dryRun && !webhook) throw new Error("DISCORD_WEBHOOK_URL is not set: store the webhook's URL as a repo secret");

  // Doesn't find drafts, so their notes can't get out early.
  const { stdout } = await run("gh", ["api", `repos/{owner}/{repo}/releases/tags/${encodeURIComponent(tag)}`]);
  const message = announcement(JSON.parse(stdout));
  if (dryRun) return console.log(JSON.stringify(message, null, 2));

  // With `wait`, Discord also reports a message that it failed to save.
  const response = await fetch(`${webhook.trim()}?wait=true`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(message),
  });
  if (!response.ok) throw new Error(`Discord answered ${response.status}: ${await response.text()}`);
  console.log(`Announced ${tag}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main().catch((error) => {
    console.error(`announce-release: ${error.message}`);
    process.exitCode = 1;
  });
}
