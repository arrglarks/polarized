import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { applyTextSize, loadTextSize } from "./lib/textSize";

// Before the first paint, so the window doesn't open at another size.
applyTextSize(loadTextSize());

export default mount(App, { target: document.getElementById("app")! });
