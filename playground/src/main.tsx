/* @refresh reload */
import { render } from "solid-js/web";
import App from "./App.tsx";
import { startSession } from "./stores/session.ts";
import { installHints } from "./stores/status.ts";
import "./styles/globals.css";

const root = document.getElementById("root");
if (!root) throw new Error("no #root");

installHints();
render(() => <App />, root);
void startSession();
// The rules in a link replace the page, as opening it in a new tab would.
window.addEventListener("hashchange", () => location.reload());
