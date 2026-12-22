import { createRoot } from "react-dom/client";
import { Preview } from "./CartonCell";
import { GatewayCell } from "./GatewayCell";

function App() {
  if (
    import.meta.env.MODE === "offline" ||
    (import.meta.env.DEV &&
      new URLSearchParams(location.search).get("source") !== "gateway")
  )
    return <Preview />;
  const url = import.meta.env.DEV
    ? import.meta.env.VITE_GATEWAY_URL
    : document.querySelector('meta[name="gateway"]')?.getAttribute("content");
  const port = url?.match(/^ws:\/\/127\.0\.0\.1:(\d{1,5})$/)?.[1];
  if (!url || !port || Number(port) < 1 || Number(port) > 65535)
    return (
      <p>
        Start the PackML viewer using DEPLOY.md to connect to the local gateway.
      </p>
    );
  return <GatewayCell url={url} />;
}
createRoot(document.getElementById("root")!).render(<App />);
