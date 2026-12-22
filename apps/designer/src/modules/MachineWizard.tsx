import { previewValue } from "../lib/previewValue";
import { useEffect, useReducer, useRef, useState } from "react";
import { ProjectPalette, paletteStyle } from "./ProjectPalette";
import { ViewRenderer, projectPalettes } from "@openwebhmi/component-library";
import type { Theme, View } from "@openwebhmi/protocol";
import {
  initial,
  snapshot,
  transition,
  type Command,
} from "../../../../examples/projects/automated-cell-1/simulation";
import {
  templates,
  generateMachine,
  validateProfile,
  validLogo,
  maxLogoBytes,
  pageNames,
  channels,
  channelNames,
  profileChannels,
  type MachineProfile,
} from "../lib/machineProfile";
import { downloadExportedWidget } from "./widget-io";
import { LegalSource } from "./LegalSource";
import "./MachineWizard.css";

const steps = ["Identity", "Equipment", "Controller", "Export"];
const storageKey = "openwebhmi.profiles.v1";
function revisions(): MachineProfile[] {
  try {
    const values: unknown = JSON.parse(
      localStorage.getItem(storageKey) ?? "[]",
    );
    if (Array.isArray(values))
      return values.filter((profile) => !validateProfile(profile));
  } catch {
    return [];
  }
  return [];
}
function download(name: string, source: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([source], { type: "text/plain;charset=utf-8" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}
function Preview({
  profile,
  view,
  theme,
  simulate,
}: {
  profile: MachineProfile;
  view: View;
  theme: Theme;
  simulate: boolean;
}) {
  const [state, dispatch] = useReducer(
    (previous: typeof initial, event: { command: Command; time: number }) =>
      transition(previous, event.command, event.time),
    initial,
  );
  const send = (command: Command) => dispatch({ command, time: Date.now() });
  const [scale, setScale] = useState(1);
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!panel.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) =>
      setScale(Math.min(1, entry.contentRect.width / profile.width)),
    );
    observer.observe(panel.current);
    return () => observer.disconnect();
  }, [profile.width]);
  const values = simulate
    ? Object.fromEntries(
        Object.entries(snapshot(state).values).map(([path, value]) => [
          path.replace(/^cell\//, profile.id + "/"),
          previewValue(value),
        ]),
      )
    : {};
  const actions = new Map(
    (["Auto", "Manual", "Start", "Stop", "Single cycle"] as const).map(
      (command) => [
        "machine." + command.toLowerCase().replace(" ", "-"),
        { request: () => send(command) },
      ],
    ),
  );
  return (
    <>
      <div className="mw-panel" ref={panel}>
        <div
          data-project-theme={profile.palette ?? "OpenWebHMI"}
          data-theme={theme.mode}
          style={{ width: profile.width, zoom: scale, ...paletteStyle(theme) }}
        >
          <ViewRenderer
            projectTheme={profile.palette}
            view={view}
            projectId={profile.id}
            connected={simulate}
            simulation={simulate}
            boundValues={values}
            machineActions={simulate && profile.commands ? actions : undefined}
            operatorSession={
              simulate
                ? { name: "Demo operator", roles: ["Operator"] }
                : undefined
            }
            onWriteTag={() => {}}
            onReadHistory={async () => []}
            onSubscribeAlarms={() => () => {}}
            onAckAlarm={() => {}}
          />
        </div>
      </div>
      {simulate && (
        <div className="mw-row mw-actions">
          <button disabled={!state.running} onClick={() => send("tick")}>
            Advance one cycle
          </button>
          <button
            disabled={state.fault === "cleared"}
            onClick={() =>
              send(state.fault === "jam" ? "Clear jam" : "Simulate jam")
            }
          >
            {state.fault === "jam" ? "Clear jam" : "Simulate jam"}
          </button>
          <button
            disabled={state.fault !== "cleared"}
            onClick={() => send("Reset")}
          >
            Reset fault
          </button>
        </div>
      )}
      <p>
        {simulate
          ? "Local samples only. Advance manually to inspect each cycle. Camera frames are available in the standalone demo."
          : "Disconnected preview. No tag values, credentials or driver connection."}
      </p>
    </>
  );
}

interface MachineWizardProps {
  close: () => void;
  initialProfile: MachineProfile;
}
export function MachineWizard({ close, initialProfile }: MachineWizardProps) {
  const [profile, setProfile] = useState(initialProfile);
  const [saved, setSaved] = useState(revisions);
  const [step, setStep] = useState(0);
  const [simulate, setSimulate] = useState(false);
  const [notice, setNotice] = useState("");
  const paletteName = profile.palette ?? "OpenWebHMI";
  const mode =
    profile.paletteMode ?? projectPalettes[paletteName]?.mode ?? "light";
  const embedded = profile.logo?.startsWith("data:");
  const error = validateProfile(profile);
  const output = error ? undefined : generateMachine(profile);
  const live = profile.controller === "Rockwell";
  function edit(patch: Partial<MachineProfile>) {
    setProfile({ ...profile, ...patch });
    setNotice("");
    if (patch.controller || patch.template) setSimulate(false);
  }
  function restore(value: MachineProfile) {
    const issue = validateProfile(value);
    if (issue) {
      setNotice(issue);
      return;
    }
    setProfile(value);
    setSimulate(false);
    setStep(0);
    setNotice("Profile loaded. Save a new revision to keep changes.");
  }
  function save() {
    const next = [...saved, profile];
    try {
      localStorage.setItem(storageKey, JSON.stringify(next));
      setSaved(next);
      setNotice("Revision " + next.length + " saved in this browser.");
    } catch {
      setNotice("Local storage unavailable. Download the profile to keep it.");
    }
  }
  function toggle(list: string[], item: string) {
    return list.includes(item)
      ? list.filter((value) => value !== item)
      : [...list, item];
  }
  return (
    <main className="mw">
      <div className="mw-top mw-row">
        <strong>
          <span>[ • ]</span> OpenWebHMI
        </strong>
        <b>Designer</b>
        <button onClick={close}>Gateway login</button>
      </div>
      <div className="mw-shell">
        <div className="mw-row mw-title">
          <h1>New machine</h1>
          <select
            aria-label="Saved revisions"
            value=""
            onChange={(event) => restore(saved[Number(event.target.value)])}
          >
            <option value="" disabled>
              Saved revisions ({saved.length})
            </option>
            {saved.map((item, index) => (
              <option key={index} value={index}>
                {item.id} · revision {index + 1}
              </option>
            ))}
          </select>
          <button disabled={!!error} onClick={save}>
            Save revision
          </button>
        </div>
        <div className="mw-grid">
          <div className="mw-card">
            <div className="mw-steps">
              {steps.map((name, index) => (
                <button
                  key={name}
                  aria-current={step === index ? "step" : undefined}
                  onClick={() => setStep(index)}
                >
                  {index + 1}. {name}
                </button>
              ))}
            </div>
            <div className="mw-form">
              {step === 0 && (
                <>
                  <label>
                    Machine name
                    <input
                      value={profile.name}
                      onChange={(event) => edit({ name: event.target.value })}
                    />
                  </label>
                  <ProjectPalette
                    name={paletteName}
                    mode={mode}
                    onChoose={(palette) =>
                      edit({
                        palette,
                        paletteMode: projectPalettes[palette].mode,
                      })
                    }
                  />
                  <label>
                    Palette mode
                    <select
                      value={mode}
                      onChange={(event) =>
                        edit({
                          paletteMode:
                            event.target.value === "dark" ? "dark" : "light",
                        })
                      }
                    >
                      <option value="light">Light</option>
                      <option value="dark">Dark</option>
                    </select>
                  </label>
                  {embedded ? (
                    <button type="button" onClick={() => edit({ logo: "" })}>
                      Remove embedded logo
                    </button>
                  ) : (
                    <>
                      <label>
                        Logo path (optional)
                        <input
                          placeholder="/assets/logo.png"
                          value={profile.logo ?? ""}
                          onChange={(event) =>
                            edit({ logo: event.target.value })
                          }
                        />
                      </label>
                      <label>
                        Embed a PNG logo
                        <input
                          type="file"
                          accept="image/png"
                          onChange={async (event) => {
                            const file = event.currentTarget.files?.[0];
                            event.currentTarget.value = "";
                            if (!file) return;
                            const message =
                              "Choose a PNG up to 48 KiB and 2048 pixels per side.";
                            if (file.size > maxLogoBytes) {
                              setNotice(message);
                              return;
                            }
                            try {
                              const bytes = new Uint8Array(
                                await file.arrayBuffer(),
                              );
                              const logo =
                                "data:image/png;base64," +
                                btoa(String.fromCharCode(...bytes));
                              if (!validLogo(logo)) {
                                setNotice(message);
                                return;
                              }
                              const image = new Image();
                              image.src = logo;
                              await image.decode();
                              setProfile((current) => ({ ...current, logo }));
                              setNotice(
                                "Logo embedded in this profile and view.",
                              );
                            } catch {
                              setNotice(message);
                            }
                          }}
                        />
                      </label>
                      <small>
                        Use an approved PNG up to 48 KiB or host a local path.
                        Leave both blank for OpenWebHMI.
                      </small>
                    </>
                  )}
                  <label>
                    Project ID
                    <input
                      value={profile.id}
                      onChange={(event) => edit({ id: event.target.value })}
                    />
                  </label>
                  <label>
                    Starting template
                    <select
                      value={profile.template}
                      onChange={(event) => {
                        const template = event.target
                          .value as MachineProfile["template"];
                        edit({
                          template,
                          pages: [...templates[template]],
                          controller: "Offline",
                          commands:
                            template === "Machine HMI" ||
                            template === "Production line",
                        });
                      }}
                    >
                      {Object.keys(templates).map((name) => (
                        <option key={name}>{name}</option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Panel width
                    <select
                      value={profile.width}
                      onChange={(event) =>
                        edit({ width: Number(event.target.value) })
                      }
                    >
                      {[1024, 1280, 1440, 1920].map((width) => (
                        <option key={width} value={width}>
                          {width} px
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Use a custom profile
                    <input
                      type="file"
                      accept=".json"
                      onChange={async (event) => {
                        const file = event.target.files?.[0];
                        event.target.value = "";
                        if (file)
                          try {
                            restore(JSON.parse(await file.text()));
                          } catch {
                            setNotice("Invalid profile JSON.");
                          }
                      }}
                    />
                  </label>
                  <p>
                    Load a starter from the homepage catalog or the demo here.
                    Change the project ID to clone this configuration. Revisions
                    stay on this browser.
                  </p>
                </>
              )}
              {step === 1 && (
                <>
                  <strong>Equipment</strong>
                  {channels.slice(0, 4).map((key, index) => (
                    <label key={key}>
                      <input
                        type="checkbox"
                        checked={profile.devices.includes(key)}
                        onChange={() =>
                          edit({ devices: toggle(profile.devices, key) })
                        }
                      />
                      {channelNames[index]}
                    </label>
                  ))}
                  <strong>Pages</strong>
                  {pageNames.map((page) => (
                    <label key={page}>
                      <input
                        type="checkbox"
                        disabled={live && page !== "Diagnostics"}
                        checked={profile.pages.includes(page)}
                        onChange={() =>
                          edit({ pages: toggle(profile.pages, page) })
                        }
                      />
                      {page}
                    </label>
                  ))}
                  <label>
                    <input
                      type="checkbox"
                      disabled={live}
                      checked={profile.commands}
                      onChange={() => edit({ commands: !profile.commands })}
                    />
                    Auto / Manual and cycle controls
                  </label>
                  <p>
                    Start requires startAllowed and running feedback. Stop uses
                    stopAllowed and stopped. Gateway permissions are separate.
                  </p>
                </>
              )}
              {step === 2 && (
                <>
                  <label>
                    Controller
                    <select
                      value={profile.controller}
                      onChange={(event) =>
                        edit(
                          event.target.value === "Rockwell"
                            ? {
                                controller: "Rockwell",
                                commands: false,
                                pages: profile.devices.length
                                  ? ["Diagnostics", "I/O"]
                                  : ["I/O"],
                              }
                            : {
                                controller: "Offline",
                                pages: [...templates[profile.template]],
                                commands: [
                                  "Machine HMI",
                                  "Production line",
                                ].includes(profile.template),
                              },
                        )
                      }
                    >
                      <option value="Offline">Offline · no driver</option>
                      <option value="Rockwell">Rockwell · EtherNet/IP</option>
                    </select>
                  </label>
                  {live ? (
                    <>
                      <p>
                        Monitoring only. Use approved read-only BOOL tags.
                        Review all addresses before starting a gateway.
                      </p>
                      <label>
                        Controller IPv4
                        <input
                          value={profile.host}
                          onChange={(event) =>
                            edit({ host: event.target.value })
                          }
                        />
                      </label>
                      <label>
                        Slot
                        <input
                          type="number"
                          min="0"
                          max="255"
                          value={profile.slot}
                          onChange={(event) =>
                            edit({ slot: event.target.valueAsNumber })
                          }
                        />
                      </label>
                      {profileChannels(profile).map((key) => (
                        <label className="mw-map" key={key}>
                          {key}
                          <input
                            value={profile.addresses[channels.indexOf(key)]}
                            onChange={(event) =>
                              edit({
                                addresses: profile.addresses.map(
                                  (address, index) =>
                                    channels[index] === key
                                      ? event.target.value
                                      : address,
                                ),
                              })
                            }
                          />
                        </label>
                      ))}
                    </>
                  ) : (
                    <p>
                      The offline profile exports an editable view without
                      drivers. Choose Rockwell for a monitoring project with I/O
                      and optional Diagnostics. Changing controller resets pages
                      and command settings.
                    </p>
                  )}
                </>
              )}
              {step === 3 && output && (
                <>
                  <strong>{profile.name}</strong>
                  <p>
                    {profile.pages.length} pages · {profile.width} px ·{" "}
                    {live ? "Rockwell monitoring" : "Offline template"}
                  </p>
                  <label>
                    View access
                    <select
                      value={profile.access}
                      onChange={(event) =>
                        edit({
                          access: event.target
                            .value as MachineProfile["access"],
                        })
                      }
                    >
                      {[
                        "All authenticated",
                        "Viewer",
                        "Operator",
                        "Designer",
                      ].map((role) => (
                        <option key={role}>{role}</option>
                      ))}
                    </select>
                  </label>
                  <p>
                    Restricted views also admit Administrator. Only machine.json
                    carries this view rule. Roles do not limit individual tag
                    reads.
                  </p>
                  <button
                    onClick={() =>
                      download(
                        profile.id + ".profile.json",
                        JSON.stringify(profile, null, 2),
                      )
                    }
                  >
                    Download profile
                  </button>
                  <button
                    onClick={() =>
                      downloadExportedWidget(output.view.root, profile.id)
                    }
                  >
                    Download Designer widget
                  </button>
                  <button
                    onClick={() =>
                      download(
                        "machine.json",
                        JSON.stringify(output.view, null, 2),
                      )
                    }
                  >
                    Download machine.json
                  </button>
                  <button
                    onClick={() => download("project.toml", output.project)}
                  >
                    Download project.toml
                  </button>
                  <button
                    onClick={() =>
                      download(
                        "theme.json",
                        JSON.stringify(output.theme, null, 2),
                      )
                    }
                  >
                    Download theme.json
                  </button>
                  <p>
                    Place theme.json in <code>{profile.id}/theme/</code>.
                    Embedded PNGs travel with the view. Host path-based images
                    on the runtime origin.
                  </p>
                  <p>
                    Place project.toml in <code>{profile.id}/</code> and
                    machine.json in <code>{profile.id}/views/</code>. Files
                    contain no command grants. Export does not deploy a project.
                  </p>
                </>
              )}
              {error && <div role="alert">{error}</div>}
              {notice && <div role="status">{notice}</div>}
              {step < 3 && (
                <button className="mw-next" onClick={() => setStep(step + 1)}>
                  Next · {steps[step + 1]} →
                </button>
              )}
            </div>
          </div>
          <div className="mw-preview">
            <div className="mw-row mw-tools">
              <strong>
                {profile.id} · {profile.controller}
              </strong>
              <button
                aria-pressed={!simulate}
                onClick={() => setSimulate(false)}
              >
                Disconnected
              </button>
              <button aria-pressed={simulate} onClick={() => setSimulate(true)}>
                Simulate
              </button>
            </div>
            {output ? (
              <Preview
                key={JSON.stringify([profile, simulate])}
                view={output.view}
                theme={output.theme}
                profile={profile}
                simulate={simulate}
              />
            ) : (
              <p>Resolve profile errors to preview and export.</p>
            )}
          </div>
        </div>
      </div>
      <LegalSource />
    </main>
  );
}
