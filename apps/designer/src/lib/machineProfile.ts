import { projectPalettes } from "@openwebhmi/component-library";
import type { ComponentNode, View } from "@openwebhmi/protocol";
import sample from "../../../../examples/projects/automated-cell-1/views/machine.json";

export const pageNames = [
  "Overview",
  "Quality",
  "Diagnostics",
  "I/O",
  "Camera",
  "History",
];
export const templates = {
  "Machine HMI": pageNames,
  "Production line": ["Overview", "Quality", "Diagnostics", "I/O", "History"],
  "Process control": ["Diagnostics", "I/O", "History"],
  "Monitoring dashboard": ["I/O", "Diagnostics"],
  Blank: ["Overview"],
};
export const channels = [
  "infeed",
  "vision",
  "outfeedClear",
  "running",
  "auto",
  "fault",
  "startAllowed",
];
export const channelNames = [
  "Infeed ready",
  "Vision online",
  "Outfeed clear",
  "Drive running",
  "Automatic mode",
  "Fault latch",
  "Start permitted",
];
export interface MachineProfile {
  version: 1;
  palette?: string;
  paletteMode?: "light" | "dark";
  logo?: string;
  access: "All authenticated" | "Viewer" | "Operator" | "Designer";
  id: string;
  name: string;
  template: keyof typeof templates;
  controller: "Offline" | "Rockwell";
  host: string;
  slot: number;
  addresses: string[];
  devices: string[];
  pages: string[];
  commands: boolean;
  width: number;
}
export const starter: MachineProfile = {
  version: 1,
  access: "All authenticated",
  id: "cell-01",
  name: "Automated Cell 1",
  template: "Machine HMI",
  controller: "Offline",
  host: "127.0.0.1",
  slot: 0,
  addresses: [
    "InfeedReady",
    "VisionOnline",
    "OutfeedClear",
    "Running",
    "AutoMode",
    "Fault",
    "StartAllowed",
  ],
  devices: channels.slice(0, 4),
  pages: [...pageNames],
  commands: true,
  width: 1280,
};

export const maxLogoBytes = 48 * 1024;
export function validLogo(value: string) {
  if (
    value === "" ||
    /^\/(?:[a-z0-9_-]+\/)*[a-z0-9_-]+\.(png|webp|jpe?g)$/i.test(value)
  )
    return true;
  const prefix = "data:image/png;base64,";
  if (
    !value.startsWith(prefix) ||
    value.length > prefix.length + (4 * maxLogoBytes) / 3
  )
    return false;
  const encoded = value.slice(prefix.length);
  if (
    !/^iVBORw0KGgo[A-Za-z0-9+/]+=*$/u.test(encoded) ||
    encoded.length % 4 !== 0
  )
    return false;
  try {
    const png = atob(encoded);
    if (
      png.length < 45 ||
      png.slice(12, 16) !== "IHDR" ||
      png.slice(-8, -4) !== "IEND"
    )
      return false;
    const data = new DataView(
      Uint8Array.from(png.slice(16, 24), (character) => character.charCodeAt(0))
        .buffer,
    );
    return [data.getUint32(0), data.getUint32(4)].every(
      (side) => side > 0 && side <= 2048,
    );
  } catch {
    return false;
  }
}

export function validateProfile(profile: MachineProfile): string {
  if (
    !profile ||
    Object.keys(profile).some(
      (key) =>
        !Object.hasOwn(starter, key) &&
        !["palette", "paletteMode", "logo"].includes(key),
    ) ||
    !["All authenticated", "Viewer", "Operator", "Designer"].includes(
      profile.access,
    ) ||
    profile.version !== 1 ||
    typeof profile.template !== "string" ||
    !Object.hasOwn(templates, profile.template) ||
    !["Offline", "Rockwell"].includes(profile.controller) ||
    typeof profile.commands !== "boolean" ||
    ![1024, 1280, 1440, 1920].includes(profile.width)
  )
    return "Unsupported profile or version.";
  if (
    profile.palette !== undefined &&
    (typeof profile.palette !== "string" ||
      !Object.hasOwn(projectPalettes, profile.palette))
  )
    return "Choose a registered project palette.";
  if (
    profile.paletteMode !== undefined &&
    profile.paletteMode !== "light" &&
    profile.paletteMode !== "dark"
  )
    return "Choose light or dark mode.";
  if (
    profile.logo !== undefined &&
    (typeof profile.logo !== "string" || !validLogo(profile.logo))
  )
    return "Use a local path such as /assets/logo.png or a small embedded PNG.";
  if (
    typeof profile.id !== "string" ||
    !/^[a-z][a-z0-9-]{0,39}$/.test(profile.id)
  )
    return "Use a lowercase project ID starting with a letter, up to 40 letters, digits or hyphens.";
  if (
    typeof profile.name !== "string" ||
    !profile.name.trim() ||
    profile.name.length > 64
  )
    return "Enter a machine name up to 64 characters.";
  if (
    !Array.isArray(profile.pages) ||
    !profile.pages.length ||
    profile.pages.some((page) => !pageNames.includes(page)) ||
    new Set(profile.pages).size !== profile.pages.length
  )
    return "Select at least one valid page.";
  if (
    !Array.isArray(profile.devices) ||
    profile.devices.some((key) => !channels.slice(0, 4).includes(key)) ||
    new Set(profile.devices).size !== profile.devices.length ||
    (!profile.devices.length && profile.pages.includes("Diagnostics"))
  )
    return "Select equipment for Diagnostics.";
  if (
    !Array.isArray(profile.addresses) ||
    profile.addresses.length !== channels.length ||
    profile.addresses.some(
      (address) =>
        typeof address !== "string" ||
        !/^[a-zA-Z][a-zA-Z0-9_]{0,39}$/.test(address),
    ) ||
    new Set(profile.addresses.map((address) => address.toLowerCase())).size !==
      channels.length
  )
    return "Each channel requires a unique controller-scoped BOOL name (1–40 characters).";
  if (
    typeof profile.host !== "string" ||
    !/^(?:[0-9]{1,3}\.){3}[0-9]{1,3}$/.test(profile.host) ||
    profile.host
      .split(".")
      .some((n) => Number(n) > 255 || String(Number(n)) !== n) ||
    !Number.isInteger(profile.slot) ||
    profile.slot < 0 ||
    profile.slot > 255
  )
    return "Enter a valid IPv4 address and slot from 0 to 255.";
  if (
    profile.controller === "Rockwell" &&
    (profile.commands ||
      !profile.pages.includes("I/O") ||
      profile.pages.some((page) => !["Diagnostics", "I/O"].includes(page)))
  )
    return "Rockwell monitoring requires I/O and optional Diagnostics only, with commands off.";
  return "";
}
export function profileChannels(profile: MachineProfile) {
  return channels.filter(
    (key, index) => index >= 4 || profile.devices.includes(key),
  );
}
export function generateMachine(profile: MachineProfile) {
  const error = validateProfile(profile);
  if (error) throw new Error(error);
  const view = structuredClone(sample) as View;
  const root = view.root;
  const [controls, header, ...pages] = root.children;
  const live = profile.controller === "Rockwell";
  const selected = pageNames.filter((page) => profile.pages.includes(page));
  const paths = profileChannels(profile);
  view.title = profile.name;
  root.props = {
    title: profile.name,
    pages: selected,
    customHeader: !live,
    ...(profile.logo ? { logo: profile.logo } : {}),
  };
  if (profile.access !== "All authenticated")
    view.allowedRoles = [profile.access, "Administrator"];
  if (live) {
    root.bindings = [];
    root.props = {
      ...(root.props as object),
      status: "Monitoring",
      message: "Open I/O for signal quality",
    };
  }
  const label = (id: string, text: string): ComponentNode => ({
    id,
    kind: "Label",
    props: { text },
    bindings: [],
    children: [],
  });
  root.children = [
    profile.commands ? controls : label("monitoring", "Monitoring only"),
    ...(live ? [] : [header]),
  ];
  for (const page of selected) {
    const node = pages[pageNames.indexOf(page)];
    if (page === "Overview" && profile.template === "Blank") {
      root.children.push({
        id: "blank",
        kind: "Container",
        props: {},
        bindings: [],
        children: [],
      });
      continue;
    }
    if (page === "Diagnostics") {
      node.children = node.children.filter((child) =>
        profile.devices.includes(child.id),
      );
      for (const child of node.children)
        child.props = {
          ...(child.props as object),
          detailPage: selected.includes("I/O") ? "I/O" : "",
        };
    }
    if (page === "I/O")
      node.props = {
        title: "I/O monitor",
        tagPaths: paths.map((key) => profile.id + "/" + key),
        labels: paths.map((key) => channelNames[channels.indexOf(key)]),
      };
    root.children.push(node);
  }
  function scope(node: ComponentNode) {
    for (const binding of node.bindings)
      if (binding.source.kind === "tag")
        binding.source.path = binding.source.path.replace(
          /^cell\//,
          profile.id + "/",
        );
    node.children.forEach(scope);
  }
  scope(root);
  const config = ["schema_version = 1", "name = " + JSON.stringify(profile.id)];
  if (live) {
    config.push(
      "",
      "[[drivers]]",
      'id = "' + profile.id + '"',
      'type = "rockwell"',
      "",
      "[drivers.config]",
      "host = " + JSON.stringify(profile.host),
      "slot = " + profile.slot,
      "poll_rate_ms = 500",
      "connection_timeout_ms = 5000",
    );
    for (const key of paths)
      config.push(
        "",
        "[[tags]]",
        'path = "' + profile.id + "/" + key + '"',
        'driver = "' + profile.id + '"',
        'address = "' + profile.addresses[channels.indexOf(key)] + '"',
      );
  }
  const palette = projectPalettes[profile.palette ?? "OpenWebHMI"];
  const theme = { ...palette, mode: profile.paletteMode ?? palette.mode };
  return { view, theme, project: config.join("\n") + "\n" };
}
