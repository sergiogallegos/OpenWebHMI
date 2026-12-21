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
  width: 1920,
};

export function catalogProfile(
  palette: string,
  paletteMode: "light" | "dark",
): MachineProfile {
  return { ...structuredClone(starter), palette, paletteMode };
}

export function starterFilename(palette: string, mode: string) {
  return palette.toLowerCase() + "-" + mode + ".profile.json";
}
