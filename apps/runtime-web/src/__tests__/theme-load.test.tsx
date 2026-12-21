import { projectPalettes } from "@openwebhmi/component-library";
/* @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { DEFAULT_THEME } from "@openwebhmi/protocol";
import { applyRuntimeTheme, removeRuntimeTheme } from "../App";

describe("runtime theme loading", () => {
  it("injects a style block for a project theme", () => {
    applyRuntimeTheme(DEFAULT_THEME);

    const style = document.getElementById("openwebhmi-project-theme");
    expect(style?.textContent).toContain("--primary-color");
  });

  it("removes the style block when no theme is returned", () => {
    applyRuntimeTheme(DEFAULT_THEME);
    applyRuntimeTheme(null);

    expect(document.getElementById("openwebhmi-project-theme")).toBeNull();
  });

  it("can explicitly remove the runtime theme", () => {
    applyRuntimeTheme(DEFAULT_THEME);
    removeRuntimeTheme();

    expect(document.getElementById("openwebhmi-project-theme")).toBeNull();
  });
});

it("scopes a project palette to the loaded theme and clears it on exit", () => {
  applyRuntimeTheme(projectPalettes.Tide);
  expect(document.documentElement.dataset.projectTheme).toBe("active");
  expect(document.documentElement.style.getPropertyValue("--background")).toBe(
    "#092335",
  );
  applyRuntimeTheme(null);
  expect(document.documentElement.dataset.projectTheme).toBeUndefined();
  expect(document.documentElement.style.getPropertyValue("--background")).toBe(
    DEFAULT_THEME.light.background,
  );
});

it("activates process rules from a saved theme and clears them on switch", () => {
  applyRuntimeTheme({ ...projectPalettes.OpenWebHMI, presentation: "process" });
  expect(document.documentElement.dataset.projectTheme).toBe("Process");
  applyRuntimeTheme(projectPalettes.Fern);
  expect(document.documentElement.dataset.projectTheme).toBe("active");
  removeRuntimeTheme();
});
