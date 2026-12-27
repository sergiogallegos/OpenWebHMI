import { createRoot } from "react-dom/client";
import { Station } from "./Station";
import "./pump.css";

const encoded = document.querySelector<HTMLMetaElement>(
  'meta[name="pump-preview"]',
)?.content;
const root = createRoot(document.getElementById("root")!);
if (encoded) {
  const snapshot = JSON.parse(
    new TextDecoder().decode(
      Uint8Array.from(atob(encoded), (character) => character.charCodeAt(0)),
    ),
  );
  root.render(<Station snapshot={snapshot} />);
} else {
  root.render(
    <p>
      Generate a revision with scripts/pump_station.py to open this simulation.
    </p>,
  );
}
