/**
 * PROTOTYPE (#181), throwaway: the real app in a browser over a fake Rust
 * side, with three ways to show gated maps (`?variant=A|B|C`).
 * Run with `npm run prototype:gated` in `crates/app/ui`.
 */
import { mount } from "svelte";
import "../../app.css";
import App from "../../App.svelte";
import { install } from "./mock.svelte";
import Switcher from "./Switcher.svelte";

install();
mount(App, { target: document.getElementById("app")! });
mount(Switcher, { target: document.body });

// `?run=esi,lastLeft` fires scenarios on load, and `?hub=1` opens C's hub,
// so a state can be linked to.
import { proto, runScenario, SCENARIOS } from "./state.svelte";
const q = new URLSearchParams(location.search);
setTimeout(() => {
  for (const key of (q.get("run") ?? "").split(",").filter(Boolean))
    if (SCENARIOS.some((s) => s.key === key)) runScenario(key as (typeof SCENARIOS)[number]["key"]);
  if (q.get("hub")) proto.hub = true;
}, 300);
