import { projectPalettes } from "@openwebhmi/component-library";
import {
  type Theme,
  type ThemeMode,
  themeProperties,
} from "@openwebhmi/protocol";
import type { CSSProperties } from "react";

export function paletteStyle(theme: Theme): CSSProperties {
  return themeProperties(theme[theme.mode]) as CSSProperties;
}

interface PaletteProps {
  name: string;
  mode: ThemeMode;
  onChoose: (name: string) => void;
}
export function ProjectPalette({ name, mode, onChoose }: PaletteProps) {
  const colors = projectPalettes[name]?.[mode];
  return (
    <div style={{ display: "grid", gap: 8 }}>
      <label style={{ display: "grid", gap: 5 }}>
        Project palette
        <select
          aria-label="Project palette"
          value={name}
          onChange={(event) => onChoose(event.currentTarget.value)}
          style={{ minHeight: 36 }}
        >
          {!name && (
            <option value="" disabled>
              Current project
            </option>
          )}
          {Object.keys(projectPalettes).map((key) => (
            <option key={key} value={key}>
              {key === "Process" ? "Process · ISA-101 guidance" : key}
            </option>
          ))}
        </select>
      </label>
      {name === "Process" && (
        <small>
          Neutral equipment, blue readings and labeled alarms. Check every state
          against the site style guide. Selecting this palette does not certify
          an HMI.
        </small>
      )}
      {colors && (
        <div
          style={{
            display: "flex",
            border: "1px solid #97a6ba",
            borderRadius: 6,
            overflow: "hidden",
          }}
        >
          {[
            colors.primary_color,
            colors.secondary_color,
            colors.background,
            colors.surface,
            colors.text_primary,
            colors.accent,
          ].map((color, index) => (
            <span
              key={index}
              title={color}
              style={{ background: color, flex: 1, height: 22 }}
            />
          ))}
        </div>
      )}
    </div>
  );
}
