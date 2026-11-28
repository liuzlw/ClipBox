import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MainWindow } from "./windows/main/MainWindow";
import { PanelWindow } from "./windows/panel/PanelWindow";
import "./styles/index.css";

const label = getCurrentWindow().label;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {label === "panel" ? <PanelWindow /> : <MainWindow />}
  </StrictMode>,
);
