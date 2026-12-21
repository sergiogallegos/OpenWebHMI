import type { BoundValue } from "@openwebhmi/component-library";

export function previewValue(value: string | number | boolean): BoundValue {
  return {
    ts: Date.now(),
    quality: "good",
    value:
      typeof value === "number"
        ? { type: "real", value }
        : typeof value === "string"
          ? { type: "string", value }
          : { type: "bool", value },
  };
}
