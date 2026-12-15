import React from "react";
import { Provider as TooltipProvider } from "@radix-ui/react-tooltip";
import ReactDOM from "react-dom/client";
import App from "./App";
import { DensityProvider } from "./components/collection/Preferences";
import "./styles.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <DensityProvider>
      <TooltipProvider delayDuration={350}>
        <App />
      </TooltipProvider>
    </DensityProvider>
  </React.StrictMode>,
);
