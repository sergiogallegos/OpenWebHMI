import { pressureBadgeIssue } from "@openwebhmi/component-library";
import type { ComponentNode } from "@openwebhmi/protocol";
import identity from "../../../../packages/component-library/src/extensions/pressure-badge/identity.json";

export const installedExtensions = { PressureBadge: identity };

export function checkPressureIdentity(value: unknown) {
  if (
    !value || typeof value !== "object" || Array.isArray(value) ||
    Object.keys(value).length !== Object.keys(identity).length ||
    Object.entries(identity).some(([key, expected]) => Reflect.get(value, key) !== expected)
  ) throw Error("PressureBadge package identity does not match the installed build. Re-export with the installed version.");
}

export function checkExtensions(value: unknown) {
  if (!value || typeof value !== "object" ||
    Object.keys(value).length !== 1 || !("PressureBadge" in value))
    throw Error("Expected the installed PressureBadge package requirement.");
  checkPressureIdentity(value.PressureBadge);
}

export function extensionIssue(node: ComponentNode): string | undefined {
  const issue = pressureBadgeIssue(node);
  if (issue) return `${node.id} · ${issue}`;
  for (const child of node.children) {
    const nested = extensionIssue(child);
    if (nested) return nested;
  }
}

export function usesPressureBadge(node: ComponentNode): boolean {
  return node.kind === "PressureBadge" || node.children.some(usesPressureBadge);
}
