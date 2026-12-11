import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { TablePreferences } from "./TablePreferences";
import "./styles.css";
import "./workspace-layout.css";
import "./work/work-queue.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <TablePreferences>
      <App />
    </TablePreferences>
  </React.StrictMode>,
);
