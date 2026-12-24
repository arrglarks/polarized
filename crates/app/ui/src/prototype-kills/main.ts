// PROTOTYPE (#390), throwaway: never merge. The real app on a mocked
// backend, with three looks for kills on systems, the nearby-kill warning,
// its settings and the feed's state. Switch with ?variant=A|B|C, or mix
// surfaces from the yellow drawer.
import { mount } from "svelte";
import "../app.css";
import { installMocks } from "./mock";
import Drawer from "./Drawer.svelte";

installMocks();
const { default: App } = await import("../App.svelte");
mount(App, { target: document.getElementById("app")! });
mount(Drawer, { target: document.getElementById("prototype-drawer")! });
