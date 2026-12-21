import type { Theme } from "@openwebhmi/protocol";
import graphics from "./graphics.json";
import palettes from "./project-palettes.json";
import { components } from "./registry";

export const graphicsCatalog = components.map((definition) => ({
  ...graphics[definition.kind as keyof typeof graphics],
  definition,
}));

export const projectPalettes: Readonly<Record<string, Theme>> =
  Object.fromEntries(
    Object.entries(palettes).map(([name, theme]) => [
      name,
      {
        ...theme,
        presentation:
          "presentation" in theme && theme.presentation === "process"
            ? "process"
            : undefined,
        mode: theme.mode === "dark" ? "dark" : "light",
      },
    ]),
  );
