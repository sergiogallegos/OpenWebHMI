import type { CSSProperties } from "react";
import type { BoundValue, DesignerContext, RuntimeContext } from "../types";
import type { TagValue } from "@openwebhmi/protocol";

export const baseFont =
  'var(--font-family, Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif)';

export const chartPalette = [
  "#2563eb",
  "#dc2626",
  "#059669",
  "#7c3aed",
  "#d97706",
  "#0891b2",
  "#4f46e5",
  "#be123c",
];

export function accessibleName(input: unknown, fallback: string): string {
  return typeof input === "string" && input.trim() ? input.trim() : fallback;
}

export function writeTarget(input: unknown): input is string {
  return typeof input === "string" && input.trim().length > 0;
}

export function isBadQuality(bound: BoundValue | undefined): boolean {
  return bound !== undefined && bound.quality !== "good";
}

/** An explicitly bound display must never present its static default while awaiting data. */
export function displayFeedback(
  context: DesignerContext | RuntimeContext,
  bindings: Record<string, BoundValue | undefined>,
  property: "value" | "state",
) {
  const reading = bindings[property];
  let quality: BoundValue["quality"] | "unavailable" | undefined = reading?.quality;
  if (!reading && context.mode === "runtime" && property in bindings) quality = "unavailable";
  if (reading?.quality === "good" && property === "value" && !Number.isFinite(reading.value.value)) {
    quality = "unavailable";
  }
  const issue = quality && quality !== "good" ? quality.toUpperCase() : undefined;
  return { quality, issue };
}

/** An absent binding permits write-only controls. A configured binding needs live feedback. */
export function entryDisabled(
  context: DesignerContext | RuntimeContext,
  bindings: Record<string, BoundValue | undefined>,
  expected: "number" | "boolean" | "option",
): boolean {
  const bound = bindings.value;
  if (context.mode === "designer") return isBadQuality(bound);
  if (context.connected === false) return true;
  if (!("value" in bindings)) return false;
  if (bound?.quality !== "good") return true;
  if (expected === "number") return !Number.isFinite(bound.value.value);
  return expected === "boolean" && bound.value.type !== "bool";
}

export function badQualityStyle(bound: BoundValue | undefined): CSSProperties {
  if (!isBadQuality(bound)) {
    return {};
  }

  return {
    border: "1px solid var(--error, #d64545)",
    color: "var(--text-secondary, #7b8794)",
  };
}

export function designerStyle(isSelected: boolean | undefined): CSSProperties {
  if (!isSelected) {
    return {};
  }

  return {
    outline: "2px solid var(--primary-color, #2563eb)",
    outlineOffset: 2,
  };
}

export function tagValueToText(value: TagValue | undefined): string {
  if (value === undefined) {
    return "";
  }

  return String(value.value);
}

export function tagValueToNumber(value: TagValue | undefined): number | null {
  if (value === undefined) {
    return null;
  }

  if (value.type === "int" || value.type === "real") {
    return value.value;
  }

  const parsed = Number(value.value);
  return Number.isFinite(parsed) ? parsed : null;
}

export function tagValueFromNumber(value: number): TagValue {
  return Number.isInteger(value)
    ? { type: "int", value }
    : { type: "real", value };
}

export function tagValueToPrimitive(
  value: TagValue | undefined,
): string | number | boolean | undefined {
  return value?.value;
}

export function primitiveToTagValue(value: string | number | boolean): TagValue {
  if (typeof value === "boolean") {
    return { type: "bool", value };
  }
  if (typeof value === "number") {
    return tagValueFromNumber(value);
  }
  return { type: "string", value };
}

export function clampNumber(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) {
    return min;
  }
  return Math.min(max, Math.max(min, value));
}
