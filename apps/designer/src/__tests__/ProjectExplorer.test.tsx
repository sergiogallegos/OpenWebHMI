import { RevisionPanel } from "../modules/RevisionPanel";
import { UserAdmin } from "../modules/UserAdmin";
import { webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";
import {
  initial,
  transition,
  parseSnapshot,
  parsePreviewFile,
  simulationActions,
  values,
} from "../lib/agentPreview";
import preview from "../../../../examples/authoring/assembly.preview.json";
import { ConnectGateway } from "../modules/ConnectGateway";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ProjectExplorer } from "../modules/ProjectExplorer";
import { DesignerClient, type DesignerProject } from "../lib/designerClient";
import { App } from "../App";
import { StrictMode } from "react";
import { AgentPreview } from "../modules/AgentPreview";
import { LiveInspection } from "../modules/LiveInspection";
import { workspaceSession } from "../lib/workspacePreview";

afterEach(cleanup);

it("saves DraftAuthor alone and preserves the role for password updates", async () => {
  const client = new DesignerClient("ws://localhost");
  const users = [{ id: "1", username: "author", roles: ["DraftAuthor"] }];
  vi.spyOn(client, "listUsers").mockResolvedValue(users);
  const save = vi.spyOn(client, "upsertUser").mockResolvedValue(users);
  render(<UserAdmin client={client} />);
  await screen.findByText("author");
  const username = screen.getByLabelText("New username");
  const role = (name: string) => screen.getByRole<HTMLInputElement>("checkbox", { name });
  fireEvent.click(role("Operator"));
  fireEvent.click(role("DraftAuthor"));
  fireEvent.change(username, { target: { value: "new" } });
  expect(role("DraftAuthor").checked).toBe(true);
  expect(role("Viewer").checked).toBe(false);
  expect(role("Operator").checked).toBe(false);
  expect(role("Administrator").disabled).toBe(true);
  const submit = () => fireEvent.click(screen.getByRole("button", { name: "Save user" }));
  fireEvent.change(screen.getByLabelText("New password"), { target: { value: "initial" } });
  await act(async () => { submit(); });
  expect(save).toHaveBeenLastCalledWith("new", "initial", ["DraftAuthor"]);
  fireEvent.change(username, { target: { value: "author" } });
  expect(role("DraftAuthor").checked).toBe(true);
  fireEvent.change(screen.getByLabelText("New password"), { target: { value: "replacement" } });
  await act(async () => { submit(); });
  expect(save).toHaveBeenLastCalledWith("author", "replacement", ["DraftAuthor"]);
  fireEvent.change(username, { target: { value: "author" } });
  fireEvent.click(role("DraftAuthor"));
  expect(role("Viewer").disabled).toBe(false);
});

describe("local machine workspace", () => {
  const token = "a".repeat(64);
  const launch = "http://127.0.0.1/?preview&workspace";

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("withdraws stale gateway values from both the binding list and draft", () => {
    vi.useFakeTimers();
    const snapshot = parseSnapshot(JSON.stringify(preview));
    const metric = snapshot.view.root.children[1].children[0];
    metric.props = { label: "Completed cycles", unit: "pcs" };
    const socket = {
      send: vi.fn(),
      close: vi.fn(),
      onopen: () => {},
      onmessage: (_event: { data: string }) => {},
      onclose: () => {},
    };
    vi.stubGlobal(
      "WebSocket",
      class {
        constructor() {
          return socket;
        }
      },
    );
    render(
      <LiveInspection snapshot={snapshot} instance={1} onExit={() => {}} />,
    );
    fireEvent.change(screen.getByLabelText("Username"), {
      target: { value: "reader" },
    });
    fireEvent.change(screen.getByLabelText("Password"), {
      target: { value: "secret" },
    });
    fireEvent.click(screen.getByText("Connect read-only"));
    const frame = (data: object) =>
      socket.onmessage({ data: JSON.stringify(data) });
    const ts = Date.now();
    act(() => {
      socket.onopen();
      frame({
        kind: "auth.result",
        session_token: null,
        user_id: "reader",
        roles: ["Viewer"],
        error: null,
      });
    });
    expect(JSON.parse(socket.send.mock.calls[1][0]).paths).toContain("cell/cycles");
    act(() => {
      frame({
        kind: "tag.update",
        path: "cell/cycles",
        value: { type: "int", value: 52 },
        quality: "good",
        ts,
      });
    });
    const row = within(screen.getByRole("row", { name: /cell\/cycles/ }));
    expect(row.getByText("52")).toBeTruthy();
    expect(row.getByText("pcs")).toBeTruthy();
    expect(row.getByText(new Date(ts).toISOString())).toBeTruthy();
    expect(screen.getByLabelText("Completed cycles").textContent).toContain(
      "52",
    );
    expect(
      (screen.getByRole("button", { name: "Start" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    act(() => socket.onclose());
    expect(row.getByText("stale")).toBeTruthy();
    expect(row.queryByText("52")).toBeNull();
    expect(screen.getByLabelText("Completed cycles").textContent).not.toContain(
      "52",
    );
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe(
      "",
    );
    expect(screen.queryByText("Advance one cycle")).toBeNull();
  });

  it("scrubs invalid sessions and never falls back to login or an importer", () => {
    for (const href of [
      launch,
      launch + "#bad",
      launch + "#" + token.toUpperCase(),
      launch.replace("127.0.0.1", "example.org") + "#" + token,
    ]) {
      const history = { replaceState: vi.fn() };
      const session = workspaceSession({ href }, history);
      expect(history.replaceState).toHaveBeenCalledWith(
        null,
        "",
        "/?preview&workspace",
      );
      expect(session).toEqual({});
    }
    render(<AgentPreview workspace={{}} />);
    expect(screen.getByRole("alert").textContent).toContain("workspace link");
    expect(screen.queryByLabelText("Preview JSON")).toBeNull();
    expect(screen.queryByText("Back to Designer")).toBeNull();
  });

  it("checks revisions, preserves the last simulation through errors, and ignores stale replies", async () => {
    vi.useFakeTimers();
    const sockets: PreviewSocket[] = [];
    class PreviewSocket {
      protocol = "owhmi.preview.v1";
      send = vi.fn();
      close = vi.fn();
      onopen?: () => void;
      onclose?: () => void;
      onmessage?: (event: { data: string }) => void;
      constructor(
        readonly url: string,
        readonly protocols: string[],
      ) {
        sockets.push(this);
      }
    }
    vi.stubGlobal("WebSocket", PreviewSocket);
    const history = { replaceState: vi.fn() };
    const session = workspaceSession({ href: launch + "#" + token }, history)!;
    expect(history.replaceState).toHaveBeenCalledOnce();
    expect(history.replaceState).toHaveBeenCalledWith(
      null,
      "",
      "/?preview&workspace",
    );
    await act(async () => {
      render(
        <StrictMode>
          <AgentPreview workspace={session} />
        </StrictMode>,
      );
    });
    expect(sockets).toHaveLength(1);
    const click = (name: string) =>
      fireEvent.click(screen.getByRole("button", { name }));
    const current = () => sockets[sockets.length - 1];
    const open = (base: string | null) => {
      const socket = current();
      expect(socket.url).toBe("ws://127.0.0.1/workspace");
      expect(socket.protocols).toEqual([
        "owhmi.preview.v1",
        "session." + token,
      ]);
      act(() => socket.onopen?.());
      expect(socket.send).toHaveBeenCalledExactlyOnceWith(
        JSON.stringify({ kind: "workspace.preview", base_revision: base }),
      );
      return socket;
    };
    const frame = (base_revision: string | null, preview: unknown) => ({
      data: JSON.stringify({
        kind: "workspace.snapshot",
        base_revision,
        preview,
      }),
    });
    const reply = (base: string | null, preview: unknown) =>
      act(() => current().onmessage?.(frame(base, preview)));
    open(null);
    reply(null, preview);
    expect(screen.getByTitle(preview.revision)).toBeDefined();
    expect(document.querySelector(".machine-frame")).toBeTruthy();
    expect(screen.queryByLabelText("Preview JSON")).toBeNull();
    expect(screen.queryByText("Back to Designer")).toBeNull();
    click("Start");
    click("Advance one cycle");
    act(() => vi.advanceTimersByTime(1500));
    open(preview.revision);
    reply(preview.revision, { ok: false, message: "Incomplete project" });
    expect(screen.getByRole("alert").textContent).toContain(
      "Incomplete project",
    );
    click("Check now");
    open(preview.revision);
    reply(preview.revision, preview);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByLabelText("Completed cycles").textContent).toBe("1");
    const updated = { ...preview, revision: "c".repeat(43) };
    click("Check now");
    open(preview.revision);
    reply(null, updated);
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.getByTitle(preview.revision)).toBeTruthy();
    click("Check now");
    const old = open(preview.revision);
    const late = old.onmessage;
    click("Pause updates");
    expect(old.close).toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(3000);
      late?.(frame(preview.revision, updated));
    });
    expect(current()).toBe(old);
    expect(screen.getByTitle(preview.revision)).toBeTruthy();
    await act(async () => {
      click("Resume updates");
    });
    open(preview.revision);
    act(() => current().onclose?.());
    expect(screen.getByRole("alert").textContent).toMatch(/retry/i);
    click("Check now");
    open(preview.revision);
    act(() => current().onmessage?.({ data: "x".repeat(1048576 + 1025) }));
    expect(screen.getByRole("alert").textContent).toContain("1 MiB");
    click("Check now");
    const stalled = open(preview.revision);
    click("Check now");
    act(() => vi.advanceTimersByTime(14999));
    expect(current()).toBe(stalled);
    act(() => vi.advanceTimersByTime(1));
    expect(stalled.close).toHaveBeenCalledOnce();
    expect(screen.getByRole("alert").textContent).toMatch(/retry/i);
    click("Check now");
    const wrongProtocol = current();
    wrongProtocol.protocol = "";
    act(() => wrongProtocol.onopen?.());
    expect(wrongProtocol.send).not.toHaveBeenCalled();
    expect(screen.getByTitle(preview.revision)).toBeTruthy();
    click("Check now");
    open(preview.revision);
    reply(preview.revision, updated);
    expect(screen.getByTitle(updated.revision)).toBeTruthy();
    expect(screen.getByLabelText("Completed cycles").textContent).toBe("0");
    expect(document.body.textContent).not.toContain(token);
  });
});

it("locks revision text during sign-in and requires review after both kinds of connection loss", async () => {
  const prototype = DesignerClient.prototype;
  let notify: (state: string) => void = () => {};
  const reconnect = vi.fn().mockResolvedValue(undefined);
  const reauthenticate = vi
    .fn()
    .mockRejectedValueOnce(Error("Wrong user"))
    .mockResolvedValueOnce(undefined);
  const revise = vi
    .spyOn(prototype, "revise")
    .mockResolvedValue({
      version: project.version,
      generation: 4,
      draft: null,
      previous: null,
      managed: false,
    });
  try {
    vi.spyOn(prototype, "login").mockResolvedValue();
    vi.spyOn(prototype, "connect").mockImplementation(async function (
      this: DesignerClient,
    ) {
      Object.assign(this, {
        reconnect,
        reauthenticate,
        onConnectionChange: (listener: typeof notify) => {
          notify = listener;
          notify("connected");
          return () => {};
        },
      });
    });
    vi.spyOn(prototype, "loadProject").mockResolvedValue(project);
    vi.spyOn(prototype, "listUsers").mockResolvedValue([]);
    vi.spyOn(prototype, "subscribeProject").mockReturnValue(() => {});
    render(<App />);
    const click = (name: string) =>
      act(async () => {
        fireEvent.click(screen.getByRole("button", { name }));
      });
    await click("Connect");
    await click("Screen revisions");
    await click("Review latest");
    const title = screen.getByLabelText("Title · home");
    fireEvent.change(title, { target: { value: "Private draft" } });
    const stageDisabled = () =>
      (screen.getByText("Stage draft") as HTMLButtonElement).disabled;
    await act(async () => notify("disconnected"));
    expect(stageDisabled()).toBe(true);
    expect(screen.getByDisplayValue("Private draft")).toBe(title);
    await click("Review latest");
    expect(stageDisabled()).toBe(false);
    await act(async () => notify("authentication-required"));
    expect(screen.queryByDisplayValue("Private draft")).toBeNull();
    expect(screen.queryByText("Back to Designer")).toBeNull();
    expect(reconnect).toHaveBeenCalledTimes(1);
    for (const password of ["wrong", "right"]) {
      const input = screen.getByLabelText("Password");
      fireEvent.change(input, { target: { value: password } });
      await click("Sign in again");
      if (password === "wrong")
        expect(screen.queryByDisplayValue("Private draft")).toBeNull();
    }
    expect(reauthenticate).toHaveBeenLastCalledWith("right", true);
    expect(screen.getByDisplayValue("Private draft")).toBeTruthy();
    expect(stageDisabled()).toBe(true);
    expect(revise).toHaveBeenCalledTimes(2);
    await click("Review latest");
    expect(stageDisabled()).toBe(false);
    expect(revise.mock.calls.every(([, action]) => action === "review")).toBe(
      true,
    );
  } finally {
    vi.restoreAllMocks();
  }
});

it("keeps incomplete JSON through a failed automatic reconnect and manual retry", async () => {
  const demo = structuredClone(project);
  demo.views[0].root.kind = "Dropdown";
  const prototype = DesignerClient.prototype;
  let notify: (
    state: "disconnected" | "connected" | "connecting",
  ) => void = () => {};
  const reconnect = vi
    .fn()
    .mockRejectedValueOnce(Error("offline"))
    .mockImplementation(async () => notify("connected"));
  try {
    vi.spyOn(prototype, "login").mockResolvedValue();
    vi.spyOn(prototype, "connect").mockImplementation(async function (
      this: DesignerClient,
    ) {
      Object.assign(this, {
        reconnect,
        onConnectionChange: (listener: typeof notify) => {
          notify = listener;
          notify("connected");
          return () => {};
        },
      });
    });
    vi.spyOn(prototype, "loadProject").mockResolvedValue(demo);
    vi.spyOn(prototype, "listUsers").mockResolvedValue([]);
    vi.spyOn(prototype, "subscribeProject").mockReturnValue(() => {});
    const save = vi.spyOn(prototype, "saveView").mockResolvedValue(2);
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    const field = await screen.findByLabelText("Options");
    fireEvent.change(field, { target: { value: '[{"label":' } });
    await act(async () => notify("disconnected"));
    expect(reconnect).toHaveBeenCalledTimes(1);
    const retry = screen.getByRole("button", { name: "Reconnect" });
    await act(async () => {
      fireEvent.click(retry);
    });
    expect(reconnect).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("button", { name: "Reconnect" })).toBeNull();
    expect(screen.getByDisplayValue('[{"label":')).toBe(field);
    expect(save).not.toHaveBeenCalled();
  } finally {
    vi.restoreAllMocks();
  }
});

it("follows validated saves, retains simulation on errors and duplicates, and can pin a revision", async () => {
  const user = userEvent.setup();
  let source = JSON.stringify(preview);
  const getFile = vi.fn(async () => new File([source], "live.json"));
  vi.stubGlobal("showOpenFilePicker", async () => [{ getFile }]);
  try {
    render(
      <ConnectGateway
        defaultUrl=""
        error={null}
        connecting={false}
        onConnect={vi.fn()}
      />,
    );
    const click = (name: string) =>
      user.click(screen.getByRole("button", { name }));
    await click("Preview project");
    await click("Follow file");
    await screen.findByTitle(preview.revision);
    await click("Start");
    await click("Advance one cycle");
    source = "<<<<<<< HEAD";
    await click("Check now");
    await screen.findByRole("alert");
    source = JSON.stringify({ ok: false, message: "Incomplete project" });
    await click("Check now");
    await screen.findByText(/Incomplete project/);
    source = JSON.stringify(preview);
    await click("Check now");
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(screen.getByLabelText("Completed cycles").textContent).toBe("1");
    await click("Pause updates");
    const revision = "c".repeat(43);
    source = JSON.stringify({ ...preview, revision, mode: "dark" });
    window.dispatchEvent(new Event("focus"));
    expect(screen.getByTitle(preview.revision)).toBeTruthy();
    await click("Resume updates");
    await screen.findByTitle(revision);
    expect(screen.getByLabelText("Completed cycles").textContent).toBe("0");
    expect(
      document.querySelector(".agent-preview")?.getAttribute("data-theme"),
    ).toBe("dark");
    source = JSON.stringify(preview);
    window.dispatchEvent(new Event("focus"));
    await screen.findByTitle(preview.revision);
    await click("Stop following");
    expect(screen.getByLabelText("Preview JSON")).toBeTruthy();
  } finally {
    vi.unstubAllGlobals();
  }
});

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
    <ConnectGateway
      defaultUrl="ws://localhost"
      error={null}
      connecting={false}
      onConnect={connect}
    />,
  );
  const project = screen.getByLabelText("Project ID");
  expect((project as HTMLInputElement).value).toBe("phase1-demo");
  await user.clear(project);
  const submit = screen.getByRole("button", { name: "Connect" });
  await user.click(submit);
  expect(connect).not.toHaveBeenCalled();
  await user.type(project, " cell1-opcua ");
  await user.click(submit);
  expect(connect).toHaveBeenCalledWith(
    "ws://localhost",
    "admin",
    "",
    "cell1-opcua",
  );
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
  expect(screen.queryByLabelText("Preview mode")).toBeNull();
  await user.click(
    screen.getByRole("button", { name: "New machine with Sky" }),
  );
  expect(
    document.querySelector(
      '.mw-panel [data-project-theme="Sky"][data-theme="light"]',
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

it("keeps live inspection separate from simulation across draft replacements", async () => {
  const user = userEvent.setup();
  render(<AgentPreview close={() => {}} />);
  const upload = (revision: string) =>
    user.upload(
      screen.getByLabelText("Preview JSON"),
      new File([JSON.stringify({ ...preview, revision })], "draft.json", {
        type: "application/json",
      }),
    );
  const button = (name: string) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  await upload(preview.revision);
  await screen.findByText("Assembly Cell");
  await user.click(button("Inspect live bindings"));
  expect(screen.queryByText("Simulate fault")).toBeNull();
  expect(button("Start").disabled).toBe(true);
  expect(screen.getByLabelText("Gateway")).toBeTruthy();
  expect(screen.getByLabelText("Password")).toBeTruthy();
  await user.click(button("Inspection"));
  expect(screen.getByText("Inspection camera")).toBeTruthy();
  const changed = "v".repeat(43);
  await upload(changed);
  await screen.findByTitle(changed);
  expect(button("Start").disabled).toBe(true);
  expect(button("Connect read-only")).toBeTruthy();
  expect(screen.queryByText("Advance one cycle")).toBeNull();
  await user.click(button("Return to simulation"));
  expect(button("Start").disabled).toBe(false);
  expect(screen.queryByLabelText("Password")).toBeNull();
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
  expect(
    screen.getByRole("heading", { name: "Assembly Cell" }).parentElement
      ?.tagName,
  ).toBe("HEADER");
  expect(screen.getByText("Manual cycle")).toBeTruthy();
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

const drivePreview = readFileSync("../../examples/authoring/drives.preview.json", "utf8");

it("keeps VFD feedback available without granting manual actions on passive cards", () => {
  const source = JSON.parse(drivePreview);
  for (const card of source.view.root.children[2].children) {
    delete card.props.simulationTag;
    card.children = [];
  }
  const snapshot = parseSnapshot(JSON.stringify(source));
  expect(values(snapshot, initial)["cell/feed/hz"].value.value).toBe(0);
  const actions = simulationActions(snapshot, transition(initial, "manual"), vi.fn());
  expect([...actions.keys()].filter(name => name.startsWith("simulation.device."))).toEqual([]);
});

it("checks VFD feedback and command identities even when frequency paths are exchanged", () => {
  expect(() => parseSnapshot(drivePreview.replaceAll("cell/feed/hz", "cell/temp/hz")
    .replaceAll("cell/discharge/hz", "cell/feed/hz")
    .replaceAll("cell/temp/hz", "cell/discharge/hz"))).toThrow(/frequency/i);
  expect(() => parseSnapshot(drivePreview.replace("simulation.device.feed.high",
    "simulation.device.discharge.high"))).toThrow("Unexpected faceplate command");
});

it("isolates VFD presets and releases the manual drive on stop, mode change and fault", () => {
  const snapshot = parseSnapshot(drivePreview);
  let state = initial;
  const select = (id: string) => simulationActions(snapshot, state, event => {
    state = transition(state, event);
  }).get("simulation.device." + id)!;
  const frequencies = () => {
    const samples = values(snapshot, state);
    return ["feed", "discharge"].map(id => samples["cell/" + id + "/hz"]?.value.value);
  };
  expect(frequencies()).toEqual([0, 0]);
  state = transition(state, "start");
  expect(frequencies()).toEqual([30, 30]);
  expect(select("feed.high").unavailable).toBeTruthy();
  select("feed.high").request();
  expect(frequencies()).toEqual([30, 30]);
  state = transition(transition(state, "stop"), "manual");
  for (const release of ["stop", "auto", "fault"] as const) {
    expect(select("feed.high").unavailable).toBeTruthy();
    select("feed.on").request();
    expect(frequencies()).toEqual([30, 0]);
    select("feed.high").request();
    select("discharge.high").request();
    select("discharge.on").request();
    expect(frequencies()).toEqual([60, 0]);
    state = transition(state, release);
    expect(frequencies()).toEqual([0, 0]);
    state = transition(transition(state, "clear"), "manual");
  }
  select("discharge.on").request();
  select("discharge.high").request();
  expect(frequencies()).toEqual([0, 60]);
  select("discharge.low").request();
  expect(frequencies()).toEqual([0, 30]);
  select("discharge.off").request();
  expect(frequencies()).toEqual([0, 0]);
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
  expect(transition(manual, { device: camera, direction: "on" })).toBe(manual);
  expect(
    transition(manual, { device: { ...camera, kind: "sensor" }, direction: "on" }),
  ).toBe(manual);
  const valve = { ...snapshot.signals[0], kind: "valve" as const };
  const active = transition(manual, { device: valve, direction: "on" });
  expect(active.activeDevice).toBe(valve.path);
  expect(
    transition(active, { device: snapshot.signals[1], direction: "on" }),
  ).toBe(active);
  expect(transition(active, "single")).toBe(active);
  expect(
    transition(active, { device: valve, direction: "off" }).activeDevice,
  ).toBe("");
});

it("rejects an unavailable pump component build before preview", () => {
  expect(() => parseSnapshot(JSON.stringify({
    ok: true, schema_version: 1, simulation: true,
    pump: { pressure_badge: { version: "1.0.0", label: "Header" } },
    extensions: { PressureBadge: { version: "2.0.0" } },
  }))).toThrow("PressureBadge");
});

it("opens a verified passive pressure package and rejects changed bindings and package requirements", async () => {
  vi.stubGlobal("crypto", webcrypto);
  try {
    const text = readFileSync("../../examples/authoring/pressure-badge.owhmi", "utf8");
    const user = userEvent.setup();
    render(<AgentPreview close={() => {}} />);
    await user.upload(screen.getByLabelText("Preview JSON"), new File([text], "pump.owhmi"));
    const badge = await screen.findByRole("group", { name: "Header pressure" });
    expect(within(badge).getByText("320.0 kPa")).toBeTruthy();
    expect(screen.queryByText("Inspect live bindings")).toBeNull();
    expect(screen.queryByText("Simulate fault")).toBeNull();
    const { manifest, files } = JSON.parse(text);
    const snapshot = {
      ok: true, schema_version: 1, simulation: true,
      revision: manifest.revision, extensions: manifest.requirements.extensions,
      pump: JSON.parse(files["pump.spec.json"]), signals: JSON.parse(files["mapping.json"]),
      view: JSON.parse(files["views/diagnostics.json"]),
    };
    expect(parseSnapshot(JSON.stringify(snapshot)).view).toEqual(snapshot.view);
    expect(() => parseSnapshot(JSON.stringify({
      ...snapshot,
      pump: {
        ...snapshot.pump,
        pressure_badge: { ...snapshot.pump.pressure_badge, script: "unknown" },
      },
    }))).toThrow("PressureBadge");
    snapshot.view.root.children[0].bindings[0].source.path = "header/flow";
    expect(() => parseSnapshot(JSON.stringify(snapshot))).toThrow("PressureBadge");
    manifest.requirements.extensions.PressureBadge.artifact_sha256 = "changed";
    await expect(parsePreviewFile(JSON.stringify({ manifest, files }))).rejects.toThrow("PressureBadge");
  } finally {
    vi.unstubAllGlobals();
  }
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

describe("screen draft review", () => {
  function setup() {
    const home = project.views[0];
    const screenView = (id: string, title: string, text: string) => ({
      ...home,
      id,
      title,
      root: {
        ...home.root,
        children: [
          {
            ...home.root,
            id: "caption",
            kind: "Label",
            props: { text, color: "#fff" },
          },
        ],
      },
    });
    const published = [
      screenView("home", "Home", "Ready"),
      screenView("line", "Line", "Off"),
    ];
    const original = {
      version: 1,
      generation: 4,
      draft: [
        screenView("home", "Base title", "Ready"),
        screenView("line", "Line", "Off"),
      ],
      previous: null,
      managed: false,
    };
    const incoming = {
      ...original,
      generation: 5,
      draft: [
        screenView("home", "Agent title", "Ready"),
        screenView("line", "Line", "Enabled"),
      ],
    };
    const revise = vi.fn().mockResolvedValueOnce(original);
    const close = vi.fn();
    const activated = vi.fn();
    render(
      <RevisionPanel
        project={{ ...project, views: published }}
        revise={revise}
        close={close}
        activated={activated}
      />,
    );
    const click = (name: string) =>
      act(async () => {
        fireEvent.click(screen.getByRole("button", { name }));
      });
    const change = (value: string, next: string) =>
      fireEvent.change(screen.getByDisplayValue(value), {
        target: { value: next },
      });
    return { original, incoming, revise, click, change, close, activated };
  }

  it("resolves overlapping titles explicitly while retaining unrelated labels in both screens", async () => {
    const { original, incoming, revise, click, change } = setup();
    await click("Review latest");
    change("Base title", "Operator title");
    change("Ready", "Local text");
    revise.mockResolvedValueOnce(incoming);
    await click("Review latest");
    expect(screen.getByDisplayValue("Operator title")).toBeTruthy();
    expect(screen.getByText("Base title")).toBeTruthy();
    expect(screen.getByText("Agent title")).toBeTruthy();
    expect(screen.getByText("Enabled")).toBeTruthy();
    expect(
      (
        screen.getByRole("button", {
          name: "Apply reviewed edits",
        }) as HTMLButtonElement
      ).disabled,
    ).toBe(true);
    await click("Use local");
    await click("Apply reviewed edits");
    expect(revise).toHaveBeenCalledTimes(2);
    expect(revise).toHaveBeenLastCalledWith("review", original, null);
    const merged = structuredClone(incoming.draft);
    merged[0].title = "Operator title";
    merged[0].root.children[0].props.text = "Local text";
    revise.mockResolvedValueOnce({ ...incoming, generation: 6, draft: merged });
    await click("Stage draft");
    expect(revise).toHaveBeenLastCalledWith("stage", incoming, merged);
    expect(incoming.draft[0].title).toBe("Agent title");
    expect(original.draft[0].title).toBe("Base title");
  });

  it("preserves edits through repeat review and allows explicit adoption of a later draft", async () => {
    const { original, incoming, revise, click, change } = setup();
    await click("Review latest");
    change("Base title", "Local");
    revise.mockResolvedValueOnce(original).mockResolvedValueOnce(incoming);
    await click("Review latest");
    expect(screen.getByDisplayValue("Local")).toBeTruthy();
    await click("Review latest");
    await click("Use latest draft");
    expect(screen.getByDisplayValue("Agent title")).toBeTruthy();
    expect(screen.queryByDisplayValue("Local")).toBeNull();
    expect(revise).toHaveBeenCalledTimes(3);
    expect(
      (screen.getByRole("button", { name: "Stage draft" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
  });

  it("keeps an incoming label without dropping an unrelated local title after a newer review", async () => {
    const { incoming, revise, click, change } = setup();
    await click("Review latest");
    change("Line", "Local title");
    change("Off", "Local caption");
    const later = structuredClone(incoming);
    later.generation++;
    later.draft[1].root.children[0].props.text = "Latest caption";
    revise.mockResolvedValueOnce(incoming).mockResolvedValueOnce(later);
    await click("Review latest");
    await click("Use local");
    await click("Review latest");
    expect(screen.getByText("Latest caption")).toBeTruthy();
    expect(
      screen
        .getByRole("button", { name: "Use local" })
        .getAttribute("aria-pressed"),
    ).toBe("false");
    await click("Use incoming");
    await click("Apply reviewed edits");
    expect(screen.getByDisplayValue("Latest caption")).toBeTruthy();
    expect(screen.getByDisplayValue("Local title")).toBeTruthy();
    expect(screen.getByDisplayValue("Agent title")).toBeTruthy();
    expect(revise).toHaveBeenCalledTimes(3);
  });

  it("blocks further changes on stale counters and retains unsaved text after outside publication", async () => {
    const { incoming, revise, click, change, activated, close } = setup();
    await click("Review latest");
    change("Base title", "Local");
    revise
      .mockRejectedValueOnce(Error("Revision conflict"))
      .mockResolvedValueOnce({ ...incoming, version: 2, draft: null });
    await click("Stage draft");
    expect(
      (screen.getByRole("button", { name: "Stage draft" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    await click("Review latest");
    expect(screen.getByRole("alert").textContent).toMatch(
      /published version changed/i,
    );
    expect(screen.getByDisplayValue("Local")).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Stage draft" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    expect(activated).not.toHaveBeenCalled();
    expect(revise).toHaveBeenCalledTimes(3);
    await click("Back to Designer");
    expect(close).not.toHaveBeenCalled();
    await click("Keep editing");
    expect(screen.getByDisplayValue("Local")).toBeTruthy();
  });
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
  expect(
    (screen.getByText("Publish draft") as HTMLButtonElement).disabled,
  ).toBe(true);
  expect(project.views[0].title).toBe("Home");
});
