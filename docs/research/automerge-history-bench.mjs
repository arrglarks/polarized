// Throwaway experiment for docs/research/automerge-history.md. Run: npm i @automerge/automerge@3.5.0 && node automerge-history-bench.mjs 4000
// Automerge 3.5.0 (wasm build of the Rust core, released with crate 0.12.0)
import * as A from "@automerge/automerge";

const kb = (n) => (n / 1024).toFixed(1) + " KiB";
const rnd = (n) => Math.floor(Math.random() * n);

// A wormhole-map-shaped workload. Each "tick" is one small change (one commit),
// like an auto-mapper or a pilot editing one connection.
function tick(doc, i, mode) {
  const live = Object.keys(doc.connections).filter((k) => !doc.connections[k].collapsed);
  return A.change(doc, (d) => {
    const r = Math.random();
    if (r < 0.3 || live.length < 20) {
      const a = 31000000 + rnd(2600), b = 31000000 + rnd(2600);
      const id = `${Math.min(a, b)}-${Math.max(a, b)}`;
      d.connections[id] = { from: a, to: b, sig: "ABC-" + rnd(999), type: "K162", mass: "fresh", eol: false, collapsed: false, by: "pilot" + rnd(30), at: Date.now() };
      d.systems[a] ??= { name: "J" + a, note: "" };
      d.systems[b] ??= { name: "J" + b, note: "" };
    } else if (r < 0.8) {
      const k = live[rnd(live.length)];
      d.connections[k].mass = ["fresh", "reduced", "crit"][rnd(3)];
      d.connections[k].eol = Math.random() < 0.3;
      d.connections[k].at = Date.now();
    } else {
      const k = live[rnd(live.length)];
      if (mode === "delete") delete d.connections[k];
      else d.connections[k].collapsed = true;
    }
  });
}

function grow(mode, N) {
  let doc = A.from({ systems: {}, connections: {} });
  const rows = [];
  let lastHeads = A.getHeads(doc);
  let incTotal = 0;
  for (let i = 1; i <= N; i++) {
    doc = tick(doc, i, mode);
    const inc = A.saveSince(doc, lastHeads);
    incTotal += inc.length;
    lastHeads = A.getHeads(doc);
    if ([N/10, N/4, N/2, N].map(Math.round).includes(i) && !rows.find((r) => r.n === i)) {
      const full = A.save(doc);
      const js = A.toJS(doc);
      const json = JSON.stringify(js).length;
      const snap = A.save(A.from(js)).length;
      const live = Object.values(js.connections).filter((c) => !c.collapsed).length;
      const t0 = performance.now(); A.load(full); const loadMs = performance.now() - t0;
      rows.push({ n: i, save: kb(full.length), incSum: kb(incTotal), json: kb(json), snapshot: kb(snap), conns: Object.keys(js.connections).length, live, loadMs: loadMs.toFixed(0) });
    }
  }
  return { doc, rows };
}

function syncBytes(a, b, aState = A.initSyncState(), bState = A.initSyncState()) {
  let bytes = 0, msgs = 0, maxMsg = 0;
  for (let round = 0; round < 100; round++) {
    let m1, m2;
    [aState, m1] = A.generateSyncMessage(a, aState);
    if (m1) { bytes += m1.length; msgs++; maxMsg = Math.max(maxMsg, m1.length); [b, bState] = A.receiveSyncMessage(b, bState, m1); }
    [bState, m2] = A.generateSyncMessage(b, bState);
    if (m2) { bytes += m2.length; msgs++; maxMsg = Math.max(maxMsg, m2.length); [a, aState] = A.receiveSyncMessage(a, aState, m2); }
    if (!m1 && !m2) break;
  }
  return { a, b, aState, bState, bytes, msgs, maxMsg };
}

const N = Number(process.argv[2] || 20000);
for (const mode of ["collapse", "delete"]) {
  const { doc, rows } = grow(mode, N);
  console.log(`\n== mode=${mode}, ${N} single-op-ish changes ==`);
  console.table(rows);
  // change count and per-change raw size
  console.log("changes in history:", A.getAllChanges(doc).length);
}

// Offline-peer sync cost
console.log("\n== offline peer sync ==");
let base = A.from({ systems: {}, connections: {} });
for (let i = 0; i < N/2; i++) base = tick(base, i, "collapse");
for (const offline of [10, 100, 1000]) {
  let a = A.clone(base), b = A.clone(base);
  // establish persisted sync state between a and b
  let r = syncBytes(a, b);
  const aSaved = A.encodeSyncState(r.aState), bSaved = A.encodeSyncState(r.bState);
  a = r.a; b = r.b;
  for (let i = 0; i < offline; i++) a = tick(a, i, "collapse");
  const withState = syncBytes(A.clone(a), A.clone(b), A.decodeSyncState(aSaved), A.decodeSyncState(bSaved));
  const fresh = syncBytes(A.clone(a), A.clone(b));
  const newPeer = syncBytes(A.clone(a), A.init());
  console.log({ historyChanges: A.getAllChanges(a).length, offlineChanges: offline,
    persistedState: `${kb(withState.bytes)} in ${withState.msgs} msgs`,
    noPersistedState: `${kb(fresh.bytes)} in ${fresh.msgs} msgs`,
    emptyPeer: `${kb(newPeer.bytes)} (max msg ${kb(newPeer.maxMsg)})`,
    saveSinceSize: kb(A.saveSince(a, A.getHeads(b)).length) });
}

// What happens when a peer on the old document syncs with a fresh snapshot doc
console.log("\n== old-history peer meets fresh-snapshot peer ==");
let old = A.from({ systems: {}, connections: {} });
for (let i = 0; i < N/10; i++) old = tick(old, i, "collapse");
let fresh = A.from(A.toJS(old)); // "start a fresh doc from current state"
let stale = A.change(A.clone(old), (d) => { const k = Object.keys(d.connections)[0]; d.connections[k].mass = "crit"; d.connections["NEW-from-stale"] = { from: 1, to: 2, collapsed: false }; });
const res = syncBytes(fresh, stale);
const merged = res.a;
console.log("fresh synced with stale: save size", kb(A.save(merged).length), "vs fresh alone", kb(A.save(fresh).length), "vs old", kb(A.save(old).length));
console.log("root conflicts on 'connections':", Object.keys(A.getConflicts(merged, "connections") || {}).length);
console.log("stale edit visible?", "NEW-from-stale" in merged.connections);
