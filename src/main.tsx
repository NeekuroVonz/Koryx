import React from "react";
import ReactDOM from "react-dom/client";
import "./index.css";
import { isTauri } from "./lib/api";
import { Popover } from "./app/Popover";
import { SnipOverlay } from "./overlays/SnipOverlay";
import { Loupe } from "./overlays/Loupe";
import { Toast } from "./overlays/Toast";

// One bundle, four windows: Rust opens helper windows at index.html#/<route>.
const route = window.location.hash.replace(/^#\/?/, "");
const Overlay = { snip: SnipOverlay, picker: Loupe, toast: Toast }[route];

const root = document.documentElement;
if (Overlay) root.classList.add("bare");
else if (isTauri()) root.classList.add("mica");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{Overlay ? <Overlay /> : <Popover />}</React.StrictMode>,
);
