import { createRoot } from "react-dom/client";
import { Viewer } from "./Viewer";
import { Preview } from "./Console";
import "./orbit.css";

const connected =
  import.meta.env.MODE !== "offline" &&
  (!import.meta.env.DEV ||
    new URLSearchParams(location.search).get("source") === "gateway");
const url = import.meta.env.VITE_GATEWAY_URL ?? "ws://127.0.0.1:8080";
createRoot(document.getElementById("root")!).render(
  connected ? <Viewer url={url} /> : <Preview />,
);
