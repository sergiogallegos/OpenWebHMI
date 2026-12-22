import type { CSSProperties } from "react";
import tokens from "../station-tokens.json";

export const stationDensity = tokens.defaultDensity;

function stationVariables(): CSSProperties {
  const values: Record<string, string> = {
    "--station-font": tokens.fontFamily,
    "--station-shadow": tokens.cardShadow,
    "--station-min-target": tokens.minimumTarget + "px",
    "--station-command-radius": tokens.commandRadius + "px",
  };
  for (const space of tokens.spacing)
    values["--station-space-" + space] = space + "px";
  for (const [role, color] of Object.entries(tokens.colors))
    values["--station-" + role] = color;
  for (const [key, value] of Object.entries(tokens.densities.compact))
    values["--station-" + key] = value + "px";
  return values;
}

export const stationStyle = stationVariables();
