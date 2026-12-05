import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import "./styles.css";
import { DirectApp } from "./DirectApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode><DirectApp native={isTauri()} /></StrictMode>,
);
