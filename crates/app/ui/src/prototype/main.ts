// PROTOTYPE, throwaway: the real map view with Rust faked, so it runs in a browser.
import { mockIPC } from "@tauri-apps/api/mocks";
import { mount } from "svelte";
import "../app.css";
import { mapLayout } from "../lib/arrangement";
import { answer } from "./fakeMap.svelte";
import Prototype from "./Prototype.svelte";

mapLayout.pick("tree");
mockIPC(answer, { shouldMockEvents: true });
export default mount(Prototype, { target: document.getElementById("app")! });
