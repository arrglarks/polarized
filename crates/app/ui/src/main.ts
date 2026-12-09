import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// PROTOTYPE (#73): `?prototype=unknown-systems` shows the throwaway variants.
const prototype = import.meta.env.DEV
  ? new URLSearchParams(location.search).get("prototype")
  : null;
const Root =
  prototype === "unknown-systems"
    ? (await import("./prototype/unknown-systems/Prototype.svelte")).default
    : App;

export default mount(Root, { target: document.getElementById("app")! });
