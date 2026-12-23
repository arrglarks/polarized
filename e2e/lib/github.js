// A fake GitHub for the check for new versions (#474): it serves the latest
// release's route with the tag a test chose. The app never asks the real one.

import { createServer } from "node:http";

const LATEST = "/repos/arrglarks/polarized/releases/latest";

export class FakeGitHub {
  /** Starts it, with a release tagged `tag` as the latest. */
  static async start(tag) {
    const github = new FakeGitHub();
    github.tag = tag;
    /** How many times it was asked. */
    github.asked = 0;
    github.server = createServer((request, response) => {
      const known = request.method === "GET" && request.url === LATEST;
      if (known) github.asked++;
      response.writeHead(known ? 200 : 404, { "Content-Type": "application/json" });
      response.end(known ? JSON.stringify({ tag_name: github.tag, html_url: "https://example.com/" }) : "{}");
    });
    await new Promise((done, failed) => {
      github.server.once("error", failed);
      github.server.listen(0, "127.0.0.1", done);
    });
    github.url = `http://127.0.0.1:${github.server.address().port}/`;
    return github;
  }

  /** Makes a release tagged `tag` the latest. */
  publish(tag) {
    this.tag = tag;
  }

  stop() {
    this.server.close();
    this.server.closeAllConnections();
  }
}
