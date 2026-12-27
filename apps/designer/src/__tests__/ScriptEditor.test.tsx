import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ScriptEditor } from "../modules/ScriptEditor";
import type { DesignerClient } from "../lib/designerClient";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("ScriptEditor", () => {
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
        script={{ id: "derived", path: "derived.py", enabled: true, handler_timeout_ms: 5000,
          triggers: [{ kind: "scheduled_job", identity: "metrics", schema_version: 1,
            every_seconds: 30, missed: "run_once", retry: { max_retries: 2, delay_seconds: 5 }, reads: ["mb/flow"] }] }}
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
    await act(async () => { await vi.advanceTimersByTimeAsync(300); });
    expect(client.saveScriptSource).toHaveBeenCalledWith("phase1-demo", "derived", edited);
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
