import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { AgentPreview } from "./modules/AgentPreview";
import { workspaceSession } from "./lib/workspacePreview";

const workspace = workspaceSession();
ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {workspace ? <AgentPreview workspace={workspace} /> : <App />}
  </React.StrictMode>,
);
