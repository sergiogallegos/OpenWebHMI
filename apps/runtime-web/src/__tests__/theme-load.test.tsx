import { projectPalettes } from "@openwebhmi/component-library";
/* @vitest-environment jsdom */
import { describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { GatewayClient } from "../gatewayClient";
import { DEFAULT_THEME } from "@openwebhmi/protocol";
import { App, applyRuntimeTheme, removeRuntimeTheme } from "../App";

it("shows alarm and raw write errors without dismissing the operator's session", () => {
  localStorage.setItem("openwebhmi.sessionToken", "test-session");
  vi.spyOn(GatewayClient.prototype, "connect").mockImplementation(() => {});
  const errors = vi.spyOn(GatewayClient.prototype, "onError");
  try {
    render(<App />);
    for (const code of ["alarm.stale", "alarm.journal", "alarm.unavailable",
      "tag.write.failed", "tag.write.busy", "tag.write.unknown_driver"]) {
      const message = code.startsWith("tag.write.") ? "Check cell/speed" : "Review alarms";
      act(() => {
        for (const [notify] of errors.mock.calls) notify({ kind: "error", code, message });
      });
      expect(screen.getByRole("alert").textContent).toContain(message);
      fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
      expect(screen.queryByRole("alert")).toBeNull();
      expect(screen.getByRole("button", { name: "Log out" })).toBeTruthy();
    }
  } finally {
    cleanup();
    localStorage.clear();
    vi.restoreAllMocks();
  }
});

it("signs in, clears the local session and returns to login on logout", async () => {
  const login = vi.spyOn(GatewayClient.prototype, "login").mockResolvedValue({
    kind: "auth.result", session_token: "test-session", user_id: "alex", roles: ["Operator"], error: null,
  });
  vi.spyOn(GatewayClient.prototype, "connect").mockImplementation(() => {});
  const disconnect = vi.spyOn(GatewayClient.prototype, "disconnect");
  try {
    render(<App />);
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "alex" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "test" } });
    fireEvent.submit(screen.getByLabelText("Password").closest("form")!);
    await screen.findByRole("button", { name: "Log out" });
    expect(login).toHaveBeenCalledWith("alex", "test");
    expect(screen.getByText(/alex/)).toBeTruthy();
    expect(localStorage.getItem("openwebhmi.sessionToken")).toBe("test-session");
    cleanup();
    render(<App />);
    expect(screen.getByText(/alex/)).toBeTruthy();
    disconnect.mockClear();
    fireEvent.click(screen.getByRole("button", { name: "Log out" }));
    expect(disconnect).toHaveBeenCalled();
    expect(localStorage.getItem("openwebhmi.sessionToken")).toBeNull();
    expect(localStorage.getItem("openwebhmi.identity")).toBeNull();
    expect(screen.getByLabelText("Password")).toBeTruthy();
    expect(screen.queryByText(/alex/)).toBeNull();
  } finally {
    cleanup();
    localStorage.clear();
    vi.restoreAllMocks();
  }
});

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
  expect(document.documentElement.dataset.projectTheme).toBe("Tide");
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
  expect(document.documentElement.dataset.projectTheme).toBe("Fern");
  removeRuntimeTheme();
});

it("keeps demo projects light even with a saved dark preference", () => {
  localStorage.setItem("openwebhmi.themeMode", "dark");
  try {
    for (const project of ["cell1-station", "cell1-opcua", "automated-cell-1", "cooling-plant"]) {
      applyRuntimeTheme(projectPalettes.Process, project);
      expect(document.documentElement.style.getPropertyValue("--background")).toBe(projectPalettes.Process.light.background);
    }
  } finally {
    localStorage.removeItem("openwebhmi.themeMode");
    removeRuntimeTheme();
  }
});
