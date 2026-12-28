import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App portable={import.meta.env.MODE === "portable"} />
  </React.StrictMode>,
);
