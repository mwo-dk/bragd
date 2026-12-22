import { mount } from "svelte";
import App from "./App.svelte";
import SideBoards from "./SideBoards.svelte";
import "./looks.css";
import "./app.css";

// The Side boards window opens this page with the Tournament it follows.
const side = new URLSearchParams(location.search).get("side-boards");
const target = /** @type {HTMLElement} */ (document.getElementById("app"));
if (side) mount(SideBoards, { target, props: { id: side } });
else mount(App, { target });
