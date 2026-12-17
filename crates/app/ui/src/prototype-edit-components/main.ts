// PROTOTYPE (#299), throwaway: never merged to main.
import { mount } from "svelte";
import "../app.css";
import Prototype from "./Prototype.svelte";

export default mount(Prototype, { target: document.getElementById("app")! });
