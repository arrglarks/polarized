// The harness's own start of tauri-driver (e2e/lib/driver.js), when a port
// it picked is taken (#515).

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createServer } from "node:net";
import { test } from "node:test";
import { freePorts, startDriver, stopDriver } from "../lib/driver.js";

/** Takes `port` until `close()`: connections open, and nothing answers. */
async function occupy(port) {
  const sockets = new Set();
  const server = createServer((socket) => {
    sockets.add(socket);
    socket.on("error", () => {});
  });
  await new Promise((done, fail) => {
    server.once("error", fail);
    server.listen(port, "127.0.0.1", done);
  });
  return {
    close() {
      server.close();
      for (const socket of sockets) socket.destroy();
    },
  };
}

/** The command lines of running drivers that were given one of `ports`. */
async function driversOn(ports) {
  const running = await new Promise((done) =>
    execFile("pgrep", ["-af", "^[^ ]*(tauri-driver|WebKitWebDriver) --"], (_, stdout) => done(stdout)),
  );
  return running.split("\n").filter((line) => ports.some((port) => line.includes(String(port))));
}

/**
 * Has the driver start with `taken` of its first two ports occupied, or the
 * same port twice, and checks that it does so on others.
 */
function recovers(title, { taken = [], same = false }) {
  test(title, async () => {
    const picked = [];
    const occupied = [];
    const pickPorts = async () => {
      const ports = await freePorts();
      if (picked.length === 0) {
        if (same) ports[1] = ports[0];
        for (const which of taken) occupied.push(await occupy(ports[which]));
      }
      picked.push(ports);
      return ports;
    };
    try {
      const started = Date.now();
      const driver = await startDriver(process.env, { pickPorts });
      try {
        assert.ok(Date.now() - started < 15000, "it waited for a driver that couldn't start");
        assert.ok(picked.length > 1, "it never tried other ports");
        assert.deepEqual([driver.port, driver.nativePort], picked.at(-1));
        assert.deepEqual(await driversOn(picked[0]), []);
        const response = await fetch(`http://127.0.0.1:${driver.port}/status`);
        assert.ok(response.ok);
      } finally {
        await stopDriver(driver);
      }
      assert.deepEqual(await driversOn(picked.flat()), []);
    } finally {
      for (const occupant of occupied) occupant.close();
    }
  });
}

recovers("the driver starts on other ports when its own is taken", { taken: [0] });
recovers("the driver starts on other ports when WebKitWebDriver's is taken", { taken: [1] });
recovers("the driver starts on other ports when both are taken", { taken: [0, 1] });
recovers("the driver starts on other ports when both are the same", { same: true });

test("a driver whose ports are always taken fails with the reason and the ports", async () => {
  const picked = [];
  const occupied = [];
  try {
    const failed = startDriver(process.env, {
      pickPorts: async () => {
        const ports = await freePorts();
        // Its own port first, then WebKitWebDriver's: each has its own reason.
        occupied.push(await occupy(ports[picked.length === 0 ? 0 : 1]));
        picked.push(ports);
        return ports;
      },
    });
    await assert.rejects(failed, (error) => {
      assert.match(error.message, /^tauri-driver didn't start\n/);
      assert.match(error.message, /can not listen to address/);
      assert.match(error.message, /FATAL: Unable to listen/);
      for (const [port, nativePort] of picked) {
        assert.ok(error.message.includes(`on ports ${port} and ${nativePort}: `), error.message);
      }
      return true;
    });
    assert.equal(picked.length, 3);
    assert.deepEqual(await driversOn(picked.flat()), []);
  } finally {
    for (const occupant of occupied) occupant.close();
  }
});

test("a driver that isn't installed fails at once, and says what to do", async () => {
  let picks = 0;
  const failed = startDriver(process.env, {
    command: "no-such-tauri-driver",
    pickPorts: () => {
      picks++;
      return freePorts();
    },
  });
  await assert.rejects(failed, /couldn't start no-such-tauri-driver \(.*ENOENT\); put ~\/\.cargo\/bin on PATH or set TAURI_DRIVER/);
  assert.equal(picks, 1);
});

test("the two ports picked for a driver always differ", async () => {
  // Picked one after the other, about 1 pair in 8,800 was the same.
  for (let pair = 0; pair < 2000; pair++) {
    const [port, nativePort] = await freePorts();
    assert.notEqual(port, nativePort);
  }
});
