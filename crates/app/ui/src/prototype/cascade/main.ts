/**
 * PROTOTYPE (#67), throwaway: the real app in a browser over a fake Rust
 * side, with three ways to confirm a cascade removal (`?variant=A|B|C`).
 * Run with `npm run prototype:cascade` in `crates/app/ui`.
 */
import { mount } from "svelte";
import "../../app.css";
import App from "../../App.svelte";
import { install } from "./mock";
import Switcher from "./Switcher.svelte";

install();
mount(App, { target: document.getElementById("app")! });
mount(Switcher, { target: document.body });
