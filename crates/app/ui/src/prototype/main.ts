// PROTOTYPE (#227), throwaway: the real app on a mocked backend.
import { mount } from "svelte";
import "../app.css";
import { installMocks, variant } from "./eveScout";
import "./variants.css";
import Switcher from "./Switcher.svelte";

installMocks();
document.body.dataset.variant = variant;
const { default: App } = await import("../App.svelte");
mount(App, { target: document.getElementById("app")! });
mount(Switcher, { target: document.getElementById("prototype-switcher")! });
