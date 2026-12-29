import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { collectTagPaths, type TabsProps } from "@openwebhmi/component-library";
import { isView, type ComponentNode, type View } from "@openwebhmi/protocol";
import mesa from "../../../../examples/projects/mesa-compute/views/overview.json?raw";
import mesaProject from "../../../../examples/projects/mesa-compute/project.toml?raw";
import arroyo from "../../../../examples/projects/arroyo-link/views/overview.json?raw";
import arroyoProject from "../../../../examples/projects/arroyo-link/project.toml?raw";
import rio from "../../../../examples/projects/rio-claro/views/overview.json?raw";
import rioProject from "../../../../examples/projects/rio-claro/project.toml?raw";
import luma from "../../../../examples/projects/luma-batch/views/overview.json?raw";
import lumaProject from "../../../../examples/projects/luma-batch/project.toml?raw";
import { App } from "../App";
import { DesignerClient, type DesignerProject } from "../lib/designerClient";
import { setProp } from "../lib/viewMutations";
import { PropertyPanel } from "../modules/PropertyPanel";
import { useViewDrafts } from "../modules/ViewDrafts";
import { exportWidgetJson, importWidget } from "../modules/widget-io";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function openProject(initialView = view) {
  const other = { ...view, id: "detail", title: "Detail" };
  const project: DesignerProject = {
    id: "phase1-demo",
    schema_version: 1,
    name: "Test project",
    version: 1,
    drivers: [],
    alarms: [],
    scripts: [],
    tags: [],
    views: [initialView, other],
  };
  const client = DesignerClient.prototype;
  vi.spyOn(client, "login").mockResolvedValue(undefined);
  vi.spyOn(client, "connect").mockResolvedValue(undefined);
  vi.spyOn(client, "onConnectionChange").mockReturnValue(() => {});
  vi.spyOn(client, "subscribeProject").mockReturnValue(() => {});
  vi.spyOn(client, "listUsers").mockResolvedValue([]);
  const load = vi.spyOn(client, "loadProject").mockResolvedValue(project);
  const save = vi.spyOn(client, "saveView");
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Connect" }));
  return { project, other, load, save };
}

describe("deployment kit editing", () => {
  function nodes(node: ComponentNode): ComponentNode[] {
    return [node, ...node.children.flatMap(nodes)];
  }

  it.each([
    ["Mesa Compute", mesa, mesaProject, 353, 9],
    ["Arroyo Link", arroyo, arroyoProject, 153, 12],
    ["Rio Claro", rio, rioProject, 139, 12],
    ["Luma Batch", luma, lumaProject, 64, 12],
  ] as const)(
    "edits %s without losing native pages or tag bindings",
    (_, source, config, count, pages) => {
      const original: unknown = JSON.parse(source);
      if (!isView(original)) throw Error("Invalid view");
      expect(original.schema_version).toBe(1);
      const all = nodes(original.root);
      expect(new Set(all.map((node) => node.id)).size).toBe(all.length);
      const tabs = all.find((node) => node.kind === "Tabs")!;
      expect(tabs.children).toHaveLength(pages);
      const navigation = tabs.props as TabsProps;
      const pageIds = navigation.tabs.map((tab) => tab.id);
      expect(pageIds).toHaveLength(pages);
      expect(new Set(pageIds).size).toBe(pages);
      expect(pageIds).toContain(navigation.activeTab);
      if (original.root === tabs) {
        expect(tabs.children.map((child) => child.id)).toEqual(pageIds);
      }
      const tagPaths = Array.from(
        config.matchAll(/^path = "([^"]+)"/gm),
        (match) => match[1],
      ).sort();
      expect(tagPaths).toHaveLength(count);
      expect(collectTagPaths(original)).toEqual(tagPaths);

      const label = all.find((node) => node.kind === "Label")!;
      const onChange = vi.fn<(updated: View) => void>();
      render(
        <PropertyPanel
          view={original}
          selectedComponentId={label.id}
          selectedTag={null}
          tagPaths={tagPaths}
          debounceMs={0}
          onChange={onChange}
        />,
      );
      fireEvent.change(screen.getByLabelText("Text"), {
        target: { value: "Training desk" },
      });
      expect(onChange).toHaveBeenCalledTimes(1);
      const edited = JSON.parse(JSON.stringify(onChange.mock.calls[0][0]));
      if (!isView(edited)) throw Error("Invalid edited view");
      const expected: View = JSON.parse(source);
      const changed = nodes(expected.root).find(
        (node) => node.id === label.id,
      )!;
      changed.props = { ...(changed.props as object), text: "Training desk" };
      expect(edited).toEqual(expected);
      expect(original).toEqual(JSON.parse(source));

      // Widget imports assign new IDs. The portable representation must still retain every page and binding.
      const options = { now: () => 0 };
      const widgetFile = exportWidgetJson(edited.root, options);
      const { widget, warnings } = importWidget(widgetFile, { tagPaths });
      expect(warnings).toEqual([]);
      expect(exportWidgetJson(widget, options)).toBe(widgetFile);
      expect(
        importWidget(widgetFile, { tagPaths: tagPaths.slice(1) }).warnings,
      ).toEqual([expect.stringContaining(tagPaths[0])]);
    },
  );
});

describe("PropertyPanel", () => {
  it("places an installed PressureBadge with its pinned defaults", async () => {
    const { project, save } = openProject();
    save.mockResolvedValue(2);
    const add = await screen.findByLabelText("Add child to root");
    vi.useFakeTimers();
    fireEvent.change(add, { target: { value: "PressureBadge" } });
    await act(async () => vi.advanceTimersByTimeAsync(300));
    expect(save).toHaveBeenCalledWith(project.id, expect.objectContaining({
      root: expect.objectContaining({ children: expect.arrayContaining([
        expect.objectContaining({
          kind: "PressureBadge",
          props: expect.objectContaining({ packageVersion: "1.0.0", label: "Header pressure" }),
          bindings: [],
        }),
      ]) }),
    }), view);
  });

  it("preserves the pressure badge ID, version, static value and source binding when editing its label", async () => {
    const source: View = {
      ...view,
      root: {
        id: "header-pressure", kind: "PressureBadge",
        props: { packageVersion: "1.0.0", label: "Supply", value: 123.4 },
        bindings: [{ prop: "value", source: { kind: "tag", path: "header/pressure" } }],
        children: [],
      },
    };
    const { project, save } = openProject(source);
    save.mockResolvedValue(2);
    fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
    vi.useFakeTimers();
    const field = screen.getByDisplayValue("Supply");
    expect(screen.getByLabelText("Binding mode for value").textContent).toBe("NoneTag");
    fireEvent.change(field, { target: { value: "" } });
    await act(async () => vi.advanceTimersByTimeAsync(300));
    expect(save).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toContain("PressureBadge");
    fireEvent.change(field, { target: { value: "Return" } });
    await act(async () => vi.advanceTimersByTimeAsync(300));
    expect(save).toHaveBeenCalledWith(project.id, setProp(source, source.root.id, "label", "Return"), source);
  });
  it("keeps newer local edits when an earlier widget import finishes reading", async () => {
    const { project, save } = openProject();
    save.mockResolvedValue(2);
    const input = await screen.findByLabelText("Import widget...");
    vi.useFakeTimers();
    let finish!: (text: string) => void;
    const text = new Promise<string>((resolve) => {
      finish = resolve;
    });
    const file = new File([], "label.owhmi-widget");
    file.text = () => text;
    fireEvent.change(input, { target: { files: [file] } });
    fireEvent.click(screen.getAllByRole("button", { name: "Edit" })[1]);
    fireEvent.change(screen.getByLabelText("Text"), { target: { value: "New pressure" } });
    await act(async () => finish(exportWidgetJson(view.root.children[0])));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(save).toHaveBeenCalledWith(
      project.id,
      setProp(view, "label", "text", "New pressure"),
      view,
    );
    expect(screen.getByDisplayValue("New pressure")).toBeDefined();
    expect(screen.getByRole("alert").textContent).toContain("screen changed while reading");
  });
  it("keeps the latest screen edit through navigation, a late receipt and conflict review", async () => {
    const { project, other, load, save } = openProject();
    let acknowledge!: (version: number) => void;
    save
      .mockReturnValueOnce(
        new Promise<number>((resolve) => {
          acknowledge = resolve;
        }),
      )
      .mockRejectedValueOnce(Error("Screen changed"))
      .mockResolvedValueOnce(4);
    const label = (await screen.findAllByRole("button", { name: "Edit" }))[1];
    vi.useFakeTimers();
    const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
    const edit = (value: string) =>
      fireEvent.change(screen.getByLabelText("Text"), { target: { value } });
    const advance = () =>
      act(async () => {
        await vi.advanceTimersByTimeAsync(300);
      });
    fireEvent.click(label);
    edit("First pressure");
    await advance();
    const first = setProp(view, "label", "text", "First pressure");
    expect(save).toHaveBeenCalledWith(project.id, first, view);
    edit("Updated pressure");
    click("detail");
    fireEvent.click(screen.getAllByRole("button", { name: "Edit" })[1]);
    expect(screen.getByDisplayValue("Pressure")).toBeDefined();
    await act(async () => acknowledge(2));
    await advance();
    const latest = setProp(view, "label", "text", "Updated pressure");
    expect(save).toHaveBeenLastCalledWith(project.id, latest, first);
    const revisions = screen.getByRole("button", { name: "Screen revisions" }) as HTMLButtonElement;
    expect(revisions.disabled).toBe(true);
    const incoming = setProp(first, "label", "text", "Gateway pressure");
    load.mockResolvedValueOnce({ ...project, version: 3, views: [incoming, other] });
    await act(async () => {
      click("Compare with gateway");
    });
    expect(screen.getByDisplayValue("Pressure")).toBeDefined();
    click("home");
    fireEvent.click(screen.getAllByRole("button", { name: "Edit" })[1]);
    expect(screen.getByDisplayValue("Updated pressure")).toBeDefined();
    edit("Reviewed pressure");
    await advance();
    expect(save).toHaveBeenCalledTimes(2);
    click("Save reviewed screen");
    await advance();
    expect(save).toHaveBeenLastCalledWith(
      project.id,
      setProp(view, "label", "text", "Reviewed pressure"),
      incoming,
    );
    expect(revisions.disabled).toBe(false);
    expect(screen.queryByRole("alert")).toBeNull();
  });
  it("serializes edits in flight, checks reviewed replacements and allows explicit discard", async () => {
    vi.useFakeTimers();
    let acknowledge!: (version: number) => void;
    const saveView = vi
      .fn()
      .mockReturnValueOnce(
        new Promise<number>((resolve) => {
          acknowledge = resolve;
        }),
      )
      .mockRejectedValueOnce(Error("changed"))
      .mockRejectedValueOnce(Error("changed again"));
    const incoming = { ...view, title: "Agent" };
    const latest = { ...view, title: "Newer agent" };
    const loadProject = vi
      .fn()
      .mockResolvedValueOnce({ views: [incoming] })
      .mockResolvedValueOnce({ views: [latest] });
    const onSaved = vi.fn();
    const onDiscard = vi.fn();
    const first = { ...view, title: "First" };
    const second = { ...view, title: "Second" };
    function Editor({ unfinished }: { unfinished: boolean }) {
      const { stage, renderSaves } = useViewDrafts();
      return (
        <>
          <button onClick={() => stage(view, first)}>First edit</button>
          <button onClick={() => stage(first, second)}>Second edit</button>
          {renderSaves({
            client: { saveView, loadProject },
            projectId: "demo",
            hasUnfinishedJson: (id: string) => unfinished && id === view.id,
            onSaved,
            onDiscard,
          })}
        </>
      );
    }
    const { rerender } = render(<Editor unfinished />);
    const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
    const advance = () =>
      act(async () => {
        await vi.advanceTimersByTimeAsync(300);
      });
    click("First edit");
    await advance();
    expect(saveView).toHaveBeenCalledWith("demo", first, view);
    click("Second edit");
    await advance();
    expect(saveView).toHaveBeenCalledTimes(1);
    await act(async () => acknowledge(2));
    await advance();
    expect(saveView).toHaveBeenLastCalledWith("demo", second, first);
    expect(onSaved).toHaveBeenCalledTimes(1);
    await act(async () => {
      click("Compare with gateway");
    });
    expect(screen.getByText(/"title": "Agent"/)).toBeDefined();
    for (const name of ["Discard local screen edits", "Save reviewed screen"]) {
      const button = screen.getByRole("button", { name }) as HTMLButtonElement;
      expect(button.disabled).toBe(true);
    }
    rerender(<Editor unfinished={false} />);
    click("Save reviewed screen");
    await advance();
    expect(saveView).toHaveBeenLastCalledWith("demo", second, incoming);
    await act(async () => {
      click("Compare with gateway");
    });
    click("Discard local screen edits");
    await advance();
    expect(onDiscard).toHaveBeenCalledWith("home", latest);
    expect(saveView).toHaveBeenCalledTimes(3);
    expect(screen.queryByRole("alert")).toBeNull();
  });
  it("retains incomplete lists across navigation and commits only valid arrays on blur", () => {
    const onChange = vi.fn();
    const screenView = structuredClone(view);
    screenView.root.children[0].kind = "Dropdown";
    const panel = (id: string) => (
      <PropertyPanel
        view={screenView}
        selectedComponentId={id}
        selectedTag={null}
        tagPaths={[]}
        debounceMs={0}
        onChange={onChange}
      />
    );
    const { rerender } = render(panel("label"));
    const input = screen.getByLabelText("Options");
    fireEvent.change(input, { target: { value: '[{"label":' } });
    fireEvent.blur(input);
    expect(screen.getByRole("alert")).toBeDefined();
    rerender(panel("value"));
    rerender(panel("label"));
    const restored = screen.getByDisplayValue('[{"label":');
    fireEvent.change(restored, { target: { value: "{}" } });
    fireEvent.blur(restored);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(restored, { target: { value: '[{"label":"Auto","value":"a"}]' } });
    fireEvent.blur(restored);
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange.mock.calls[0][0].root.children[0].props.options).toEqual([
      { label: "Auto", value: "a" },
    ]);
  });
  it("preserves a single typed button write value", () => {
    const onChange = vi.fn();
    const button = structuredClone(view);
    button.root.children[0].kind = "Button";
    render(
      <PropertyPanel
        view={button}
        selectedComponentId="label"
        selectedTag={null}
        tagPaths={[]}
        debounceMs={0}
        onChange={onChange}
      />,
    );
    const input = screen.getByLabelText("Write value");
    fireEvent.change(input, { target: { value: '{"type":"bool","value":false}' } });
    fireEvent.blur(input);
    expect(onChange.mock.calls[0][0].root.children[0].props.writeValue).toEqual({
      type: "bool",
      value: false,
    });
  });
  it("keeps a pending edit and its deadline across save echoes", () => {
    vi.useFakeTimers();
    const onChange = vi.fn();
    const panel = () => (
      <PropertyPanel
        view={structuredClone(view)}
        selectedComponentId="label"
        selectedTag={null}
        tagPaths={[]}
        onChange={onChange}
      />
    );
    const { rerender } = render(panel());
    fireEvent.change(screen.getByLabelText("Text"), { target: { value: "Latest" } });
    act(() => vi.advanceTimersByTime(200));
    rerender(panel());
    expect(screen.getByDisplayValue("Latest")).toBeDefined();
    act(() => vi.advanceTimersByTime(100));
    expect(onChange).toHaveBeenCalledTimes(1);
  });
  it("editing a prop calls the save callback", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();

    render(
      <PropertyPanel
        view={view}
        selectedComponentId="label"
        selectedTag="rockwell-1/Pressure"
        tagPaths={["rockwell-1/Pressure"]}
        debounceMs={0}
        onChange={onChange}
      />,
    );

    const input = screen.getByLabelText("Text");
    await user.clear(input);
    await user.type(input, "Line pressure");

    expect(onChange).toHaveBeenCalled();
    expect(onChange.mock.calls.at(-1)?.[0].root.children[0].props).toMatchObject({
      text: "Line pressure",
    });
  });

  it("binding a prop calls the save callback", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();

    render(
      <PropertyPanel
        view={view}
        selectedComponentId="value"
        selectedTag="rockwell-1/Pressure"
        tagPaths={["rockwell-1/Pressure"]}
        debounceMs={0}
        onChange={onChange}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Bind" }));

    expect(onChange).toHaveBeenCalled();
    expect(onChange.mock.calls.at(-1)?.[0].root.children[1].bindings).toEqual([
      {
        prop: "value",
        source: { kind: "tag", path: "rockwell-1/Pressure" },
      },
    ]);
  });
});

const view: View = {
  id: "home",
  title: "Home",
  schema_version: 1,
  root: {
    id: "root",
    kind: "Container",
    props: {},
    bindings: [],
    children: [
      {
        id: "label",
        kind: "Label",
        props: { text: "Pressure", color: "#1f2933", fontSize: 16 },
        bindings: [],
        children: [],
      },
      {
        id: "value",
        kind: "ValueDisplay",
        props: { format: "number", decimals: 1, unit: "psi" },
        bindings: [],
        children: [],
      },
    ],
  },
};
