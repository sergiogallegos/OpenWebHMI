import { useState } from "react";
import { ViewRenderer, type BoundValue } from "@openwebhmi/component-library";
import type { View } from "@openwebhmi/protocol";
import project from "../../../../examples/projects/mesa-compute/views/overview.json";
import bindings from "../../../../examples/projects/mesa-compute/bindings.json";
import { points, type Plant } from "./model";

const view = project as View;
const tabs = view.root.children.find((node) => node.kind === "Tabs");
const names =
  (tabs?.props as { tabs?: { id: string }[] } | undefined)?.tabs ?? [];
const codes: Record<string, string[]> = bindings.enumCodesFromZero;

export function Instruments({ plant, group }: { plant: Plant; group: string }) {
  const [open, show] = useState(false);
  const root = tabs?.children[names.findIndex((tab) => tab.id === group)];
  if (!root) return null;
  const boundValues: Record<string, BoundValue> = {};
  if (open)
    for (const point of points) {
      const sample = plant.samples[point.key];
      const value = sample.value;
      const encoded =
        typeof value === "string"
          ? codes[point.key.split(".").at(-1)!]?.indexOf(value)
          : undefined;
      if (typeof value === "string" && (encoded === undefined || encoded < 0))
        continue;
      boundValues["mesa/" + point.id.replaceAll(".", "_")] = {
        ts: sample.sourceTime * 1000,
        quality: sample.quality.toLowerCase() as BoundValue["quality"],
        value:
          typeof value === "boolean"
            ? { type: "bool", value }
            : typeof value === "string"
              ? { type: "int", value: encoded! }
              : point.unit === "count"
                ? { type: "int", value }
                : { type: "real", value },
      };
    }
  return (
    <details data-native onToggle={(event) => show(event.currentTarget.open)}>
      <summary>Designer instruments · {group} · simulated wire values</summary>
      {open && (
        <>
          <p>
            Enum channels show numeric codes. See bindings.json in the ZIP. Pump
            reserve 0 = one spare, 1 = no spare, 2 = deficit.
          </p>
          <ViewRenderer
            projectId="mesa-compute"
            view={{ ...view, root }}
            boundValues={boundValues}
            connected
            onWriteTag={() => {}}
            onReadHistory={async () => []}
            onSubscribeAlarms={() => () => {}}
          />
        </>
      )}
    </details>
  );
}
