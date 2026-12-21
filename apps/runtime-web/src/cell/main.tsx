import { createRoot } from "react-dom/client";
import { Cell } from "./Cell";
import "./cell.css";

createRoot(document.getElementById("root")!).render(
  <Cell
    local={
      import.meta.env.DEV &&
      import.meta.env.MODE === "development" &&
      ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname)
    }
  />,
);
