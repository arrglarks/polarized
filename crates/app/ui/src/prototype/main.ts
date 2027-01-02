// PROTOTYPE, throwaway: the real top bar with Rust faked, so it runs in a browser.
import { mockIPC } from "@tauri-apps/api/mocks";
import { mount } from "svelte";
import "../app.css";
import { answer } from "./fakeRust";
import Prototype from "./Prototype.svelte";

mockIPC(answer, { shouldMockEvents: true });
export default mount(Prototype, { target: document.getElementById("app")! });
