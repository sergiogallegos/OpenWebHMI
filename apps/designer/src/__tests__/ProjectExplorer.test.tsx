import { ConnectGateway } from "../modules/ConnectGateway";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ProjectExplorer } from "../modules/ProjectExplorer";
import type { DesignerProject } from "../lib/designerClient";

afterEach(cleanup);

describe("ProjectExplorer", () => {
  it("renders a project tree and fires view actions", async () => {
    const user = userEvent.setup();
    const onOpenView = vi.fn();
    const onOpenAlarms = vi.fn();
    const onOpenScripts = vi.fn();
    const onOpenTheme = vi.fn();
    const onAddView = vi.fn();
    const onRenameView = vi.fn();

    render(
      <ProjectExplorer
        project={project}
        selectedViewId="home"
        selectedModule="views"
        onOpenView={onOpenView}
        onOpenAlarms={onOpenAlarms}
        onOpenScripts={onOpenScripts}
        onOpenTheme={onOpenTheme}
        onAddView={onAddView}
        onRenameView={onRenameView}
      />,
    );

    expect(screen.getByText("Demo")).toBeTruthy();
    expect(screen.getByText("rockwell-1")).toBeTruthy();
    expect(screen.getByText("rockwell-1/Pressure")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "home" }));
    await user.click(screen.getByRole("button", { name: "Alarms" }));
    await user.click(screen.getByRole("button", { name: "Scripts" }));
    await user.click(screen.getByRole("button", { name: "Theme" }));
    await user.click(screen.getByRole("button", { name: "Add View" }));
    await user.click(screen.getByRole("button", { name: "Rename home" }));

    expect(onOpenView).toHaveBeenCalledWith("home");
    expect(onOpenAlarms).toHaveBeenCalledOnce();
    expect(onOpenScripts).toHaveBeenCalledOnce();
    expect(onOpenTheme).toHaveBeenCalledOnce();
    expect(onAddView).toHaveBeenCalledOnce();
    expect(onRenameView).toHaveBeenCalledWith("home");
  });
});

const project: DesignerProject = {
  id: "phase1-demo",
  schema_version: 1,
  name: "Demo",
  version: 1,
  drivers: [{ id: "rockwell-1", type: "rockwell" }],
  tags: [
    { path: "rockwell-1/Pressure", driver: "rockwell-1", address: "Pressure" },
  ],
  alarms: [],
  scripts: [],
  views: [
    {
      id: "home",
      title: "Home",
      schema_version: 1,
      root: {
        id: "root",
        kind: "Container",
        props: {},
        bindings: [],
        children: [],
      },
    },
  ],
};

it("creates a machine before gateway login without contacting a server", async () => {
  const connect = vi.fn();
  const user = userEvent.setup();
  render(
    <ConnectGateway
      defaultUrl=""
      error={null}
      connecting={false}
      onConnect={connect}
    />,
  );
  await user.click(screen.getByRole("button", { name: "New machine" }));
  expect(screen.getByLabelText("Machine name")).toBeTruthy();
  expect(screen.getAllByText("Disconnected").length).toBeGreaterThan(0);
  expect(screen.queryByText("AC-1284")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Simulate" }));
  await user.click(screen.getByRole("button", { name: "Advance one cycle" }));
  expect(screen.getByLabelText("Inspected").textContent).toBe("1285");
  await user.click(screen.getByRole("button", { name: "Save revision" }));
  await user.click(screen.getByRole("button", { name: "3. Controller" }));
  await user.selectOptions(screen.getByLabelText("Controller"), "Rockwell");
  expect(screen.queryByRole("button", { name: "Start" })).toBeNull();
  expect(screen.queryByText("1285")).toBeNull();
  await user.selectOptions(screen.getByLabelText("Saved revisions"), "0");
  expect(screen.getByLabelText("Machine name")).toBeTruthy();
  expect(screen.queryByText("1285")).toBeNull();
  expect(connect).not.toHaveBeenCalled();
});

it("browses the graphics catalog without connecting or sending commands", async () => {
  const user = userEvent.setup();
  const onConnect = vi.fn();
  render(
    <ConnectGateway
      defaultUrl=""
      error={null}
      connecting={false}
      onConnect={onConnect}
    />,
  );
  await user.click(screen.getByRole("button", { name: "Graphics catalog" }));
  await user.type(screen.getByLabelText("Search graphics"), "permissive");
  await user.click(screen.getByRole("button", { name: "MachineCommand" }));
  expect(screen.getByText("permitted", { selector: "code" })).toBeTruthy();
  expect(screen.getByText("actual", { selector: "code" })).toBeTruthy();
  expect(onConnect).not.toHaveBeenCalled();
});

it("keeps project branding scoped to the wizard and offers a standalone theme", async () => {
  const user = userEvent.setup();
  render(
    <ConnectGateway
      defaultUrl=""
      error={null}
      connecting={false}
      onConnect={vi.fn()}
    />,
  );
  await user.click(screen.getByRole("button", { name: "New machine" }));
  await user.selectOptions(screen.getByLabelText("Project palette"), "Fern");
  const panel = document.querySelector<HTMLElement>(
    ".mw-panel [data-project-theme]",
  )!;
  expect(panel.style.getPropertyValue("--primary-color")).toBe("#16734c");
  await user.selectOptions(screen.getByLabelText("Palette mode"), "dark");
  expect(
    document
      .querySelector<HTMLElement>(".mw-panel [data-project-theme]")!
      .style.getPropertyValue("--accent"),
  ).toBe("#70dbac");
  await user.click(screen.getByRole("button", { name: "4. Export" }));
  expect(
    screen.getByRole("button", { name: "Download theme.json" }),
  ).toBeTruthy();
});
