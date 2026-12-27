import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ScriptEditor } from "../modules/ScriptEditor";
import { DesignerClient } from "../lib/designerClient";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("ScriptEditor", () => {
  it("withdraws stale resolution choices if the gateway source disappears", async () => {
    const loadScriptSource = vi
      .fn()
      .mockResolvedValueOnce("base")
      .mockResolvedValueOnce("other")
      .mockRejectedValueOnce(Error("deleted"));
    const client = {
      loadDatabaseGrants: vi.fn().mockResolvedValue([]),
      loadScriptSource,
    } as unknown as DesignerClient;
    const editor = (version: number) => (
      <ScriptEditor
        client={client}
        projectId="demo"
        script={{ id: "a", path: "a.py", enabled: true, triggers: [] }}
        sourceVersion={version}
        editorComponent={MockEditor}
      />
    );
    const { rerender } = render(editor(1));
    const current = await screen.findByDisplayValue("base");
    vi.useFakeTimers();
    fireEvent.change(current, { target: { value: "local" } });
    await act(async () => rerender(editor(2)));
    expect(screen.getByText("other")).toBeDefined();
    await act(async () => rerender(editor(3)));
    expect(screen.getByRole("alert").textContent).toContain("deleted");
    expect(screen.queryByText("Save reviewed draft")).toBeNull();
    expect(screen.getByDisplayValue("local")).toBeDefined();
  });
  it("pairs gateway conflicts with their requests and resumes after a rejected source read", async () => {
    const sent: string[] = [];
    let socket!: Socket;
    class Socket {
      readyState: number = WebSocket.OPEN;
      onopen?: () => void;
      onmessage?: (event: { data: string }) => void;
      constructor() {
        socket = this;
      }
      send(data: string) {
        sent.push(data);
      }
      reply(frame: object) {
        this.onmessage?.({ data: JSON.stringify(frame) });
      }
    }
    const client = new DesignerClient(
      "ws://localhost",
      null,
      Socket as unknown as typeof WebSocket,
    );
    const connected = client.connect();
    socket.onopen?.();
    await connected;
    const first = client.saveScriptSource("demo", "a", "one", "base");
    const second = client.saveScriptSource("demo", "b", "two", "base");
    const [a, b] = sent.map((data) => JSON.parse(data));
    expect(b.body).toEqual({ next_source: "two", base_source: "base" });
    socket.reply({ kind: "project.save_rejected", request_id: b.request_id, message: "changed" });
    socket.reply({
      kind: "project.save_result",
      project_id: "demo",
      request_id: a.request_id,
      version: 3,
    });
    await expect(first).resolves.toBe(3);
    await expect(second).rejects.toThrow("changed");
    const rejected = client.loadScriptSource("demo", "removed");
    socket.reply({ kind: "error", code: "project.read_artifact", message: "missing" });
    await expect(rejected).rejects.toThrow("missing");
    socket.readyState = WebSocket.CLOSED;
    await expect(client.listUsers()).rejects.toThrow("connected");
    socket.readyState = WebSocket.OPEN;
    const users = client.listUsers();
    socket.reply({ kind: "user.list", users: [] });
    await expect(users).resolves.toEqual([]);
  });

  it("refreshes clean scripts and compares dirty scripts on gateway notifications", async () => {
    const loadScriptSource = vi
      .fn()
      .mockResolvedValueOnce("base")
      .mockResolvedValueOnce("updated")
      .mockResolvedValueOnce("agent");
    const saveScriptSource = vi.fn();
    const client = {
      loadDatabaseGrants: vi.fn().mockResolvedValue([]),
      loadScriptSource,
      saveScriptSource,
    } as unknown as DesignerClient;
    const editor = (version: number) => (
      <ScriptEditor
        client={client}
        projectId="demo"
        script={{ id: "a", path: "a.py", enabled: true, triggers: [] }}
        sourceVersion={version}
        editorComponent={MockEditor}
      />
    );
    const { rerender } = render(editor(1));
    await screen.findByDisplayValue("base");
    await act(async () => rerender(editor(2)));
    const current = screen.getByDisplayValue("updated");
    vi.useFakeTimers();
    fireEvent.change(current, { target: { value: "local" } });
    await act(async () => rerender(editor(3)));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(screen.getByText("agent")).toBeDefined();
    expect(screen.getByText("updated")).toBeDefined();
    expect(screen.getByDisplayValue("local")).toBeDefined();
    expect(saveScriptSource).not.toHaveBeenCalled();
  });

  it("keeps edits made in flight through rejection and compares again after a second writer", async () => {
    let reject!: (reason: Error) => void;
    const saveScriptSource = vi
      .fn()
      .mockReturnValueOnce(
        new Promise((_, fail) => {
          reject = fail;
        }),
      )
      .mockRejectedValueOnce(Error("changed"));
    const loadScriptSource = vi
      .fn()
      .mockResolvedValueOnce("base")
      .mockResolvedValueOnce("agent")
      .mockResolvedValueOnce("newer");
    const client = {
      loadDatabaseGrants: vi.fn().mockResolvedValue([]),
      saveScriptSource,
      loadScriptSource,
    } as unknown as DesignerClient;
    render(
      <ScriptEditor
        client={client}
        projectId="demo"
        script={{ id: "a", path: "a.py", enabled: true, triggers: [] }}
        editorComponent={MockEditor}
      />,
    );
    const input = await screen.findByDisplayValue("base");
    vi.useFakeTimers();
    fireEvent.change(input, { target: { value: "draft" } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    fireEvent.change(input, { target: { value: "last edit" } });
    await act(async () => reject(Error("changed")));
    expect(screen.getByText("agent")).toBeDefined();
    expect(screen.getByDisplayValue("last edit")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Save reviewed draft" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(saveScriptSource).toHaveBeenLastCalledWith("demo", "a", "last edit", "agent");
    expect(screen.getByText("newer")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Discard draft and use gateway source" }));
    expect(screen.getByDisplayValue("newer")).toBeDefined();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(saveScriptSource).toHaveBeenCalledTimes(2);
  });
  it("isolates loading scripts and preserves both sides of an overlapping edit", async () => {
    let finish!: (source: string) => void;
    const loading = new Promise<string>((resolve) => {
      finish = resolve;
    });
    const loadScriptSource = vi
      .fn()
      .mockResolvedValueOnce("base")
      .mockReturnValueOnce(loading)
      .mockResolvedValue("agent");
    const saveScriptSource = vi.fn().mockResolvedValue(4);
    const client = {
      loadDatabaseGrants: vi.fn().mockResolvedValue([]),
      loadScriptSource,
      saveScriptSource,
    } as unknown as DesignerClient;
    const editor = (id: string) => (
      <ScriptEditor
        client={client}
        projectId="demo"
        script={{ id, path: id + ".py", enabled: true, triggers: [] }}
        editorComponent={MockEditor}
      />
    );
    const { rerender } = render(editor("a"));
    const input = await screen.findByDisplayValue("base");
    vi.useFakeTimers();
    fireEvent.change(input, { target: { value: "local" } });
    rerender(editor("b"));
    expect(screen.queryByRole("textbox")).toBeNull();
    await act(async () => {
      finish("second");
    });
    expect(screen.getByDisplayValue("second")).toBeDefined();
    await act(async () => rerender(editor("a")));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(500);
    });
    expect(saveScriptSource).not.toHaveBeenCalled();
    expect(screen.getByDisplayValue("local")).toBeDefined();
    expect(screen.getByText("agent")).toBeDefined();
    expect(screen.getByText("base")).toBeDefined();
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "merged" } });
    fireEvent.click(screen.getByRole("button", { name: "Save reviewed draft" }));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(saveScriptSource).toHaveBeenCalledWith("demo", "a", "merged", "agent");
  });
  it("loads source and debounces saves from a mock editor", async () => {
    const initial = 'rows = system.db.query("production", "batches", {"id": "a"})';
    const client = {
      loadDatabaseGrants: vi.fn().mockResolvedValue(["production · read · batches (id, value)"]),
      loadScriptSource: vi.fn().mockResolvedValue(initial),
      saveScriptSource: vi.fn().mockResolvedValue(2),
    } as unknown as DesignerClient;

    render(
      <ScriptEditor
        client={client}
        projectId="phase1-demo"
        script={{
          id: "derived",
          path: "derived.py",
          enabled: true,
          handler_timeout_ms: 5000,
          triggers: [
            {
              kind: "scheduled_job",
              identity: "metrics",
              schema_version: 1,
              every_seconds: 30,
              missed: "run_once",
              retry: { max_retries: 2, delay_seconds: 5 },
              reads: ["mb/flow"],
            },
          ],
        }}
        editorComponent={MockEditor}
      />,
    );

    const input = await screen.findByRole("textbox");
    expect(await screen.findByText("production · read · batches (id, value)")).toBeDefined();
    expect(screen.getByText(/metrics · 30 s delay · 5000 ms timeout/)).toBeDefined();
    expect(screen.getByText(/Missed periods: run once · 2 retries at 5 s/)).toBeDefined();
    expect(screen.getByText(/Reads mb\/flow · Tag writes disabled/)).toBeDefined();
    expect((input as HTMLTextAreaElement).value).toBe(initial);
    const edited = initial.replace('"a"', '"b"');
    vi.useFakeTimers();
    fireEvent.change(input, { target: { value: edited } });

    expect(client.saveScriptSource).not.toHaveBeenCalled();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(client.saveScriptSource).toHaveBeenCalledWith("phase1-demo", "derived", edited, initial);
  });
});

function MockEditor({
  value,
  onChange,
  onMount,
}: {
  value?: string;
  onChange?: (value?: string) => void;
  onMount?: (editor: {
    revealLineInCenter: () => void;
    setPosition: () => void;
    focus: () => void;
  }) => void;
}) {
  onMount?.({
    revealLineInCenter: () => {},
    setPosition: () => {},
    focus: () => {},
  });
  return (
    <textarea
      aria-label="script source"
      value={value ?? ""}
      onChange={(event) => onChange?.(event.currentTarget.value)}
    />
  );
}
