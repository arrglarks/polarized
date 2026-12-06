import * as A from "@automerge/automerge";
let old = A.from({ connections: { "1-2": { mass: "fresh" } } });
for (let i = 0; i < 200; i++) old = A.change(old, d => { d.connections["1-2"].mass = "m" + i; });
const oldSize = A.save(old).length;
let fresh = A.from(A.toJS(old));
const freshSize = A.save(fresh).length;
fresh = A.change(fresh, d => { d.connections["3-4"] = { mass: "new-on-fresh" }; });
let stale = A.change(A.clone(old), d => { d.connections["5-6"] = { mass: "new-on-stale" }; });
const m = A.merge(A.clone(fresh), stale);
console.log({ oldSize, freshSize, mergedSize: A.save(m).length, keys: Object.keys(m.connections),
  conflicts: Object.keys(A.getConflicts(m, "connections") || {}).length, changes: A.getAllChanges(m).length });
// Same, but fresh doc built by forking a shared empty skeleton (shared root objects)
let skel = A.from({ connections: {} });
let o2 = A.clone(skel); for (let i = 0; i < 200; i++) o2 = A.change(o2, d => { d.connections["k"+(i%10)] = { mass: "m"+i }; });
let f2 = A.change(A.clone(skel), d => { for (const [k,v] of Object.entries(A.toJS(o2).connections)) d.connections[k] = v; });
let s2 = A.change(A.clone(o2), d => { d.connections["k1"].mass = "stale-edit"; });
const m2 = A.merge(A.clone(f2), s2);
console.log({ sharedSkeleton_keys: Object.keys(m2.connections).length, k1: m2.connections.k1.mass, k1conflicts: Object.keys(A.getConflicts(m2.connections, "k1")||{}).length, saveF2: A.save(f2).length, saveO2: A.save(o2).length, saveMerged: A.save(m2).length });
