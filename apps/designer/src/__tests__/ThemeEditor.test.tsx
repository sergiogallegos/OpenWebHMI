import { projectPalettes } from "@openwebhmi/component-library";
/* @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_THEME } from "@openwebhmi/protocol";
import { ThemeEditor } from "../modules/ThemeEditor";

afterEach(cleanup);

describe("ThemeEditor", () => {

  it("renders defaults when no theme is set", () => {
    render(<ThemeEditor theme={null} saving={false} onSave={() => {}} />);

    expect(
      screen.getAllByDisplayValue(
        projectPalettes.OpenWebHMI.light.primary_color,
      ).length,
    ).toBeGreaterThan(0);
  });

  it("updates root CSS variables when editing a color", () => {
    render(<ThemeEditor theme={null} saving={false} onSave={() => {}} />);

    fireEvent.change(screen.getAllByLabelText("Primary")[0], {
      target: { value: "#ff0000" },
    });

    expect(
      document.documentElement.style.getPropertyValue("--primary-color"),
    ).toBe("#ff0000");
  });

  it("saves the current theme shape", () => {
    const onSave = vi.fn();
    render(<ThemeEditor theme={null} saving={false} onSave={onSave} />);

    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    expect(onSave).toHaveBeenCalledWith(projectPalettes.OpenWebHMI);
  });
});

it("applies both palettes while preserving the widget pack and saves ordinary theme JSON", () => {
  const onSave = vi.fn();
  render(
    <ThemeEditor
      theme={{ ...DEFAULT_THEME, pack: "material" }}
      saving={false}
      onSave={onSave}
    />,
  );
  fireEvent.change(screen.getByLabelText("Project palette"), {
    target: { value: "Fern" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Dark" }));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(onSave.mock.calls[0][0]).toMatchObject({
    pack: "material",
    mode: "dark",
    light: { primary_color: "#16734c" },
    dark: { accent: "#70dbac" },
  });
  expect(DEFAULT_THEME.light.primary_color).toBe("#1f4e79");
});

it("cancels a dark preview without changing the runtime preference", () => {
  localStorage.removeItem("openwebhmi.themeMode");
  render(<ThemeEditor theme={null} saving={false} onSave={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Dark" }));
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(localStorage.getItem("openwebhmi.themeMode")).toBeNull();
});
