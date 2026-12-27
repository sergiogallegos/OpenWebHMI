import { catalogProfile } from "../../../../examples/machine-profiles/catalog";
import {
  collectTagPaths,
  projectPalettes,
} from "@openwebhmi/component-library";
import {
  generateMachine,
  starter,
  channels,
  type MachineProfile,
} from "../lib/machineProfile";
import example from "../../../../examples/machine-profiles/cell-01.profile.json";
import exampleView from "../../../../examples/machine-profiles/cell-01/views/machine.json";
import projectText from "../../../../examples/machine-profiles/cell-01/project.toml?raw";
import { describe, expect, it, vi } from "vitest";
import type { View } from "@openwebhmi/protocol";
import {
  addChild,
  clearBinding,
  createComponent,
  duplicateComponent,
  findNode,
  moveComponent,
  removeComponent,
  setBinding,
  setProp,
} from "../lib/viewMutations";

describe("viewMutations", () => {
  it("adds and removes child components without mutating the source view", () => {
    vi.spyOn(Math, "random").mockReturnValue(0.123456);
    const view = sampleView();
    const child = createComponent("Label");
    const added = addChild(view, "root", child);

    expect(view.root.children).toHaveLength(2);
    expect(added.root.children).toHaveLength(3);
    expect(findNode(added, child.id)?.kind).toBe("Label");

    const removed = removeComponent(added, child.id);
    expect(removed.root.children).toHaveLength(2);
    vi.mocked(Math.random).mockRestore();
  });

  it("moves and duplicates sibling components", () => {
    const view = sampleView();
    const moved = moveComponent(view, "value", "up");
    expect(moved.root.children.map((child) => child.id)).toEqual([
      "value",
      "label",
    ]);

    const duplicated = duplicateComponent(view, "label");
    expect(duplicated.root.children.map((child) => child.id)).toEqual([
      "label",
      "label-copy",
      "value",
    ]);
  });

  it("allocates distinct nested IDs across repeated copies and existing suffixes",()=>{
    const view=sampleView();
    const [label,value]=view.root.children;
    label.children.push({...value,id:"nested"});
    value.id="nested-copy";
    const result=duplicateComponent(duplicateComponent(view,"label"),"label");
    const ids=result.root.children.flatMap(child=>[child.id,...child.children.map(node=>node.id)]);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("sets props and bindings", () => {
    const view = sampleView();
    const withProp = setProp(view, "label", "text", "Line pressure");
    expect(findNode(withProp, "label")?.props).toMatchObject({
      text: "Line pressure",
    });

    const withBinding = setBinding(withProp, "value", "value", {
      kind: "tag",
      path: "rockwell-1/Pressure",
    });
    expect(findNode(withBinding, "value")?.bindings).toEqual([
      {
        prop: "value",
        source: { kind: "tag", path: "rockwell-1/Pressure" },
      },
    ]);

    expect(
      clearBinding(withBinding, "value", "value").root.children[1]?.bindings,
    ).toEqual([]);
  });
});

function sampleView(): View {
  return {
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
          props: { text: "Pressure" },
          bindings: [],
          children: [],
        },
        {
          id: "value",
          kind: "ValueDisplay",
          props: {},
          bindings: [],
          children: [],
        },
      ],
    },
  };
}

describe("machine profiles", () => {
  it("matches the exported monitor fixture and scopes all channel paths", () => {
    const generated = generateMachine(example as MachineProfile);
    for (const path of collectTagPaths(generated.view)) {
      const prefix = path.split("/")[0];
      expect(generated.project).toContain('id = "' + prefix + '"');
      expect(generated.project).toContain('driver = "' + prefix + '"');
    }
    expect(generated.view).toEqual(exampleView);
    expect(generated.project).toBe(projectText);
    expect(collectTagPaths(generated.view)).toHaveLength(7);
    expect(JSON.stringify(generated.view)).not.toContain("MachineCommand");
  });
  it("clones a stable template with independent equipment and tag paths", () => {
    const first = generateMachine(starter);
    const second = generateMachine({
      ...starter,
      id: "cell-02",
      devices: ["vision"],
    });
    expect(findNode(first.view, "equipment")?.children).toHaveLength(4);
    expect(findNode(second.view, "equipment")?.children).toHaveLength(1);
    expect(
      collectTagPaths(second.view).every((path) => path.startsWith("cell-02/")),
    ).toBe(true);
    expect(collectTagPaths(second.view)).not.toContain("cell-02/infeed");
    expect(generateMachine(starter)).toEqual(first);
    expect(first.project).not.toContain("drivers");
    expect(
      generateMachine({ ...starter, access: "Viewer" }).view.allowedRoles,
    ).toEqual(["Viewer", "Administrator"]);
    expect(first.view.allowedRoles).toBeUndefined();
  });
  it("rejects ambiguous tags, invalid endpoints and command-enabled PLC exports", () => {
    const live = example as MachineProfile;
    for (const patch of [
      { commands: true },
      { slot: 256 },
      { id: "../cell" },
      { host: "192.168.0.999" },
      { pages: ["Camera"] },
      { version: 2 },
      { addresses: channels.map(() => "Shared") },
      { addresses: ["bad", ...live.addresses.slice(1, 6), "BAD"] },
      { addresses: ["Test[0]", ...live.addresses.slice(1)] },
    ]) {
      expect(() =>
        generateMachine({ ...live, ...patch } as MachineProfile),
      ).toThrow();
    }
  });
});

it("exports a local project logo and rejects unknown palettes and external logo URLs", () => {
  const profile = {
    ...starter,
    logo: "/assets/cell.png",
    palette: "Fern",
    paletteMode: "dark" as const,
  };
  expect(generateMachine(profile).view.root.props).toMatchObject({
    logo: profile.logo,
  });
  expect(() => generateMachine({ ...profile, palette: "unknown" })).toThrow();
  for (const logo of [
    "//host/logo.png",
    "/../logo.png",
    "https://example.org/mark.png",
    "/assets/company.svg",
  ])
    expect(() => generateMachine({ ...profile, logo })).toThrow();
});

it("keeps a small embedded PNG in the exported machine and rejects invalid data URLs", () => {
  const logo =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=";
  expect(generateMachine({ ...starter, logo }).view.root.props).toMatchObject({
    logo,
  });
  for (const value of [
    logo.replace("png", "svg+xml"),
    "data:image/png;base64,broken",
    logo + "A".repeat(65536),
  ])
    expect(() => generateMachine({ ...starter, logo: value })).toThrow();
});

it("starts at Full HD and exports every catalog style without a driver", () => {
  expect(starter.width).toBe(1920);
  for (const palette of Object.keys(projectPalettes)) {
    for (const paletteMode of ["light", "dark"] as const) {
      const output = generateMachine(catalogProfile(palette, paletteMode));
      expect(output.theme).toEqual({
        ...projectPalettes[palette],
        mode: paletteMode,
      });
      expect(output.project).not.toContain("drivers");
      expect(output.view.root.props).toMatchObject({ pages: starter.pages });
    }
  }
});
