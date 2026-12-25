// A reporter for Node's test runner that logs how long each test file took,
// for `scripts/e2e-shards.mjs update` to read from CI's logs.

import { basename } from "node:path";

export default async function* durations(source) {
  for await (const { type, data } of source) {
    // The last summary is of the whole run, and has no file.
    if (type === "test:summary" && data.file) {
      yield `E2E_FILE ${basename(data.file)} ${Math.round(data.duration_ms)}ms\n`;
    }
  }
}
