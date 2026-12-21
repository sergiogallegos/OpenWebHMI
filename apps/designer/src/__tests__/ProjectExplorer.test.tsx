import { RevisionPanel } from "../modules/RevisionPanel";
import { webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";
import {
  initial,
  transition,
  parseSnapshot,
  values,
} from "../lib/agentPreview";
import preview from "../../../../examples/authoring/assembly.preview.json";
import { ConnectGateway } from "../modules/ConnectGateway";
import { cleanup, render, screen, within } from "@testing-library/react";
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

it("selects an assembly project for gateway login", async () => {
  const connect = vi.fn();
  const user = userEvent.setup();
  render(
    <ConnectGateway defaultUrl="ws://localhost" error={null} connecting={false} onConnect={connect} />,
  );
  const project = screen.getByLabelText("Project ID");
  expect((project as HTMLInputElement).value).toBe("phase1-demo");
  await user.clear(project);
  const submit = screen.getByRole("button", { name: "Connect" });
  await user.click(submit);
  expect(connect).not.toHaveBeenCalled();
  await user.type(project, " cell1-opcua ");
  await user.click(submit);
  expect(connect).toHaveBeenCalledWith("ws://localhost", "admin", "", "cell1-opcua");
});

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
  await user.selectOptions(screen.getByLabelText("Project palette"), "Sky");
  await user.selectOptions(screen.getByLabelText("Preview mode"), "dark");
  await user.click(
    screen.getByRole("button", { name: "New machine with Sky" }),
  );
  expect(
    document.querySelector(
      '.mw-panel [data-project-theme="Sky"][data-theme="dark"]',
    ),
  ).toBeTruthy();
  expect(
    (screen.getByLabelText("Panel width") as HTMLSelectElement).value,
  ).toBe("1920");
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

it("runs the CLI fixture offline and stops on a simulated fault", async () => {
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
  const button = (name: string) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  await user.click(button("Preview project"));
  const upload = (data: unknown) =>
    user.upload(
      screen.getByLabelText("Preview JSON"),
      new File([JSON.stringify(data)], "preview.json", {
        type: "application/json",
      }),
    );
  const empty = { added: [], removed: [], modified: [] };
  const review = {
    base_revision: "a".repeat(43),
    candidate_revision: preview.revision,
    review_id: "b".repeat(43),
    changed_files: ["views/machine.json"],
    changes: {
      stations: { ...empty, added: [{ id: "load", label: "Loading" }] },
      devices: empty,
      signals: empty,
    },
  };
  await upload({ ...preview, review });
  await screen.findByText("Assembly Cell");
  await user.click(screen.getByText("Review changes"));
  expect(screen.getByText("views/machine.json")).toBeTruthy();
  expect(screen.getByText("Loading (load)")).toBeTruthy();
  expect(() =>
    parseSnapshot(
      JSON.stringify({
        ...preview,
        review: { ...review, candidate_revision: "c".repeat(43) },
      }),
    ),
  ).toThrow("revision");
  await user.click(screen.getByText("Review changes"));
  await user.click(button("Start"));
  await user.click(button("Advance one cycle"));
  expect(screen.getByLabelText("Completed cycles").textContent).toBe("1");
  await user.click(button("Inspection"));
  expect(screen.getByText("Inspection camera")).toBeTruthy();
  await user.click(button("Simulate fault"));
  expect(button("Start").disabled).toBe(true);
  expect(screen.getByText("Offline")).toBeTruthy();
  await user.click(button("Clear fault"));
  expect(button("Advance one cycle").disabled).toBe(true);
  await user.click(button("Alarms"));
  expect(screen.getByText("Fault raised")).toBeTruthy();
  expect(screen.getByText("Fault cleared")).toBeTruthy();
  await user.click(button("Manual"));
  expect(button("Start").disabled).toBe(true);
  await user.click(button("Single cycle"));
  await user.click(button("Production"));
  expect(screen.getByLabelText("Accepted parts").textContent).toBe("2");
  expect(screen.getByLabelText("Bar chart")).toBeTruthy();
  await user.click(button("I/O"));
  expect(screen.getByText(/HMI_vision_Online/)).toBeTruthy();
  await user.click(button("Maintenance"));
  expect(screen.getByLabelText("Fault events").textContent).toBe("1");
  await user.click(button("Auto"));
  await user.click(button("Start"));
  expect(button("Manual").disabled).toBe(true);
  await user.click(button("Stop"));
  const unsafe = structuredClone(preview);
  Object.assign(unsafe.view.root.props, {
    logo: "https://invalid.example/image",
  });
  await upload(unsafe);
  await screen.findByRole("alert");
  expect(document.querySelector("img[src^='https:']")).toBeNull();
  expect(onConnect).not.toHaveBeenCalled();
});

it("keeps simulated mode gates, reject counts and alarm history consistent", () => {
  const snapshot = parseSnapshot(JSON.stringify(preview));
  let state = transition(initial, "start");
  expect(transition(state, "manual")).toBe(state);
  for (let cycle = 0; cycle < 5; cycle++) state = transition(state, "tick");
  const feedback = values(snapshot, state);
  expect(feedback["cell/accepted"].value.value).toBe(4);
  expect(feedback["cell/rejected"].value.value).toBe(1);
  expect(feedback["cell/yield"].value.value).toBe(80);
  state = transition(transition(state, "stop"), "manual");
  expect(transition(state, "start")).toBe(state);
  for (let event = 0; event < 51; event++) {
    state = transition(state, "fault");
    expect(transition(state, "single")).toBe(state);
    state = transition(state, "clear");
  }
  expect(state.journal).toHaveLength(100);
  expect(state.journal[0].event).toBe(102);
  expect(state.faults).toBe(51);
  expect(state.running).toBe(false);
});

it("isolates faceplate outputs and releases them on Stop, Auto and fault", async () => {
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
  const button = (name: string) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  await user.click(button("Preview project"));
  await user.upload(
    screen.getByLabelText("Preview JSON"),
    new File([JSON.stringify(preview)], "preview.json", {
      type: "application/json",
    }),
  );
  await screen.findByText("Assembly Cell");
  await user.click(button("Loading"));
  const control = (device: string, name: string) =>
    within(screen.getByRole("group", { name: device + " controls" })).getByRole(
      "button",
      { name },
    ) as HTMLButtonElement;
  await user.click(screen.getByText("Feed motor"));
  expect(control("Feed motor", "Run motor").disabled).toBe(true);
  await user.click(button("Manual"));
  await user.click(control("Feed motor", "Run motor"));
  expect(screen.getAllByText("Running")).toHaveLength(1);
  expect(button("Single cycle").disabled).toBe(true);
  await user.click(screen.getByText("Index motor"));
  expect(control("Index motor", "Run motor").disabled).toBe(true);
  await user.click(control("Feed motor", "Stop motor"));
  expect(screen.queryByText("Running")).toBeNull();
  await user.click(control("Feed motor", "Run motor"));
  await user.click(button("Stop"));
  expect(screen.queryByText("Running")).toBeNull();
  await user.click(control("Feed motor", "Run motor"));
  await user.click(button("Auto"));
  expect(screen.queryByText("Running")).toBeNull();
  await user.click(button("Manual"));
  await user.click(screen.getByText("Clamp cylinder"));
  await user.click(control("Clamp cylinder", "Extend"));
  expect(screen.getByText("Extended")).toBeTruthy();
  await user.click(button("Simulate fault"));
  expect(control("Clamp cylinder", "Extend").disabled).toBe(true);
  await user.click(button("Clear fault"));
  expect(screen.queryByText("Extended")).toBeNull();
  await user.click(button("Inspection"));
  await user.click(screen.getByText("Inspection camera"));
  expect(screen.getByText("Feedback only")).toBeTruthy();
  expect(onConnect).not.toHaveBeenCalled();
});

it("rejects redirected faceplate actions and forbids sensor or camera output", () => {
  const tampered = JSON.stringify(preview).replace(
    "simulation.device.feed.on",
    "simulation.device.index.on",
  );
  expect(() => parseSnapshot(tampered)).toThrow("Unexpected faceplate command");
  const snapshot = parseSnapshot(JSON.stringify(preview));
  const manual = transition(initial, "manual");
  const camera = snapshot.signals.find((item) => item.kind === "camera")!;
  expect(transition(manual, { device: camera, enable: true })).toBe(manual);
  expect(
    transition(manual, { device: { ...camera, kind: "sensor" }, enable: true }),
  ).toBe(manual);
  const valve = { ...snapshot.signals[0], kind: "valve" as const };
  const active = transition(manual, { device: valve, enable: true });
  expect(active.activeDevice).toBe(valve.path);
  expect(
    transition(active, { device: snapshot.signals[1], enable: true }),
  ).toBe(active);
  expect(transition(active, "single")).toBe(active);
  expect(
    transition(active, { device: valve, enable: false }).activeDevice,
  ).toBe("");
});

it("opens an offline package and keeps the last valid preview on a damaged file", async () => {
  vi.stubGlobal("crypto", webcrypto);
  try {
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
    await user.click(screen.getByRole("button", { name: "Preview project" }));
    const open = (text: string) =>
      user.upload(
        screen.getByLabelText("Preview JSON"),
        new File([text], "assembly.owhmi"),
      );
    const text = readFileSync(
      "../../examples/authoring/assembly.owhmi",
      "utf8",
    );
    await open(text);
    await screen.findByText("Assembly Cell");
    expect(screen.getByText("Offline package · 10 files")).toBeTruthy();
    await open(text.replace("Feed motor", "Corrupt motor"));
    await screen.findByRole("alert");
    expect(screen.getByText("Assembly Cell")).toBeTruthy();
    const target = {
      target: "Bench",
      simulation: true,
      generation: 2,
      revision: preview.revision,
    };
    expect(() =>
      parseSnapshot(
        JSON.stringify({
          ...preview,
          target: { ...target, revision: "wrong" },
        }),
      ),
    ).toThrow("target");
    expect(
      parseSnapshot(JSON.stringify({ ...preview, target })).target?.generation,
    ).toBe(2);
    expect(onConnect).not.toHaveBeenCalled();
  } finally {
    vi.unstubAllGlobals();
  }
});

it("stages the complete screen set and requires review before activation", async () => {
  const user = userEvent.setup();
  const state = {
    version: 1,
    generation: 0,
    draft: null,
    previous: null,
    managed: false,
  };
  const revise = vi
    .fn()
    .mockResolvedValueOnce(state)
    .mockResolvedValueOnce({
      ...state,
      generation: 1,
      draft: [{ ...project.views[0], title: "Inspection" }],
    })
    .mockRejectedValueOnce(new Error("Revision conflict"));
  render(
    <RevisionPanel
      project={project}
      revise={revise}
      close={vi.fn()}
      activated={vi.fn()}
    />,
  );
  await user.click(screen.getByText("Review latest"));
  const title = await screen.findByLabelText("Title · home");
  await user.clear(title);
  await user.type(title, "Inspection");
  await user.click(screen.getByText("Stage draft"));
  expect(revise).toHaveBeenLastCalledWith("stage", state, [
    { ...project.views[0], title: "Inspection" },
  ]);
  expect(revise).toHaveBeenCalledTimes(2);
  await user.click(screen.getByText("Publish draft"));
  expect((await screen.findByRole("alert")).textContent).toContain(
    "Revision conflict",
  );
  expect(revise).toHaveBeenLastCalledWith(
    "publish",
    expect.objectContaining({ generation: 1 }),
    null,
  );
  expect(project.views[0].title).toBe("Home");
});
