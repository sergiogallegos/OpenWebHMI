import { useState } from "react";
import contract from "../../../../examples/projects/automated-cell-1/rockwell-tags.csv?raw";

const repository = "https://github.com/sergiogallegos/OpenWebHMI";
export const feedback = repository + "/issues/new?template=cell-feedback.yml";
const signals = contract
  .trim()
  .split(/\r?\n/)
  .slice(1)
  .map((row) => {
    const [key, address, type] = row.split(",");
    return { key, address, type };
  });

export function defaultProfile() {
  return {
    schema: 1,
    id: "ac1",
    title: "Automated Cell 1",
    host: "127.0.0.1",
    slot: 0,
    addresses: Object.fromEntries(
      signals.map(({ key, address }) => [key, address]),
    ) as Record<string, string>,
  };
}
type Profile = ReturnType<typeof defaultProfile>;

export function invalidProfile(profile: Profile) {
  if (!/^[a-z][a-z0-9-]{0,39}$/.test(profile.id))
    return "Use a lowercase project ID starting with a letter, up to 40 letters, digits or hyphens.";
  const octets = profile.host.split(".");
  if (
    octets.length !== 4 ||
    octets.some(
      (value) => !/^(0|[1-9]\d{0,2})$/.test(value) || Number(value) > 255,
    ) ||
    Number(octets[0]) >= 224 ||
    profile.host === "0.0.0.0"
  )
    return "Enter a unicast IPv4 address.";
  if (!Number.isInteger(profile.slot) || profile.slot < 0 || profile.slot > 255)
    return "Slot must be 0 through 255.";
  const names = new Set<string>();
  for (const { key } of signals) {
    const name = profile.addresses[key];
    if (
      !name ||
      !/^[a-z][a-z0-9_]{0,39}$/i.test(name) ||
      name.endsWith("_") ||
      name.includes("__") ||
      names.has(name.toLowerCase())
    )
      return (
        "Check " +
        key +
        ". Use distinct controller tag names, up to 40 characters."
      );
    names.add(name.toLowerCase());
  }
  return "";
}

function download(profile: Profile) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([JSON.stringify(profile, null, 2) + "\n"], {
      type: "application/json",
    }),
  );
  link.download = profile.id + ".json";
  link.click();
  URL.revokeObjectURL(link.href);
}

interface ConfigurationProps {
  local: boolean;
  profile: Profile;
  update: (profile: Profile) => void;
}
export function Configuration({ local, profile, update }: ConfigurationProps) {
  const [reviewed, setReviewed] = useState(false);
  const [copied, setCopied] = useState(false);
  const error = invalidProfile(profile);
  function edit(change: Partial<Profile>) {
    setReviewed(false);
    setCopied(false);
    update({ ...profile, ...change });
  }
  const prompt = !local
    ? "Read rockwell/AGENTS.md in the extracted demo ZIP or examples/projects/cell1/AGENTS.md in the checkout. Verify the 59-signal Cell 1 loopback demo, start Viewer and give me the URL and sign-in file location. Explain the optional Studio 5000 bench handoff. Do not connect to hardware, write tags or download logic."
    : "Read examples/projects/automated-cell-1/AGENTS.md and docs/rockwell-cell.md. " +
      "Use my downloaded " +
      profile.id +
      ".json in a private folder. " +
      "Validate all 18 signals, run the loopback verifier and stage a new revision. Report missing mappings and the rollback plan. Do not contact a physical PLC or deploy without my explicit authorization.";
  return (
    <div className="cell-setup">
      <article>
        <h3>
          Data source <small>Simulation active</small>
        </h3>
        <div className="setup-fields">
          <strong>Rockwell · EtherNet/IP</strong>
          <a
            href="https://github.com/sergiogallegos/rust-ethernet-ip"
            target="_blank"
            rel="noreferrer"
          >
            rust-ethernet-ip 1.2.1 · MIT
          </a>
          {local ? (
            <>
              <label>
                Project ID
                <input
                  value={profile.id}
                  onChange={(event) => edit({ id: event.target.value })}
                />
              </label>
              <label>
                Controller IPv4
                <input
                  value={profile.host}
                  onChange={(event) => edit({ host: event.target.value })}
                />
              </label>
              <label>
                Backplane slot
                <input
                  type="number"
                  min="0"
                  max="255"
                  value={Number.isNaN(profile.slot) ? "" : profile.slot}
                  onChange={(event) =>
                    edit({ slot: event.target.valueAsNumber })
                  }
                />
              </label>
              <details>
                <summary>Map {signals.length} controller tags</summary>
                {signals.map(({ key, type }) => (
                  <label key={key}>
                    {key} · {type}
                    <input
                      value={profile.addresses[key]}
                      onChange={(event) =>
                        edit({
                          addresses: {
                            ...profile.addresses,
                            [key]: event.target.value,
                          },
                        })
                      }
                    />
                  </label>
                ))}
              </details>
              {error && <span role="alert">{error}</span>}
              <button disabled={!!error} onClick={() => download(profile)}>
                Download profile
              </button>
              <span>
                Saving a profile changes no running driver. Keep this file
                private.
              </span>
            </>
          ) : (
            <>
              <span>
                This browser demo runs entirely on simulated data. It cannot
                contact a PLC or a gateway.
              </span>
              <span>
                On your own PC, run the local source demo and open Configuration
                to set the IP address, slot and 18 tag names.
              </span>
              <code>pnpm --dir apps/runtime-web demo:cell</code>
              <a
                href="https://openwebhmi.com/demo/#rockwell"
                target="_blank"
                rel="noreferrer"
              >
                Local setup and signal contract ↗
              </a>
            </>
          )}
        </div>
      </article>
      <article>
        <h3>{local ? "Gateway monitoring" : "Try it with an AI agent"}</h3>
        <div className="setup-fields">
          <span>
            Give this instruction to Codex, Claude Code or another coding agent{" "}
            {local
              ? "in your OpenWebHMI checkout."
              : "in the extracted demo ZIP or source checkout."}
          </span>
          <textarea
            readOnly
            aria-label="Agent instructions"
            value={prompt}
            onFocus={(event) => event.target.select()}
          />
          <button
            disabled={!!error}
            onClick={async (event) => {
              const parent = event.currentTarget.parentElement;
              try {
                await navigator.clipboard.writeText(prompt);
                setCopied(true);
              } catch {
                parent?.querySelector("textarea")?.select();
              }
            }}
          >
            {copied ? "Copied" : "Copy agent instructions"}
          </button>
          {local ? (
            <>
              <span>
                After the reviewed project is running, switch to its
                authenticated gateway view. It reads the deployed mapping.
                Verify the endpoint and signal quality separately.
              </span>
              <label className="setup-check">
                <input
                  type="checkbox"
                  disabled={!!error}
                  checked={reviewed}
                  onChange={(event) => setReviewed(event.target.checked)}
                />
                I verified the deployed project and target.
              </label>
              {reviewed && !error ? (
                <a
                  className="setup-go"
                  href={
                    "/?project=" +
                    encodeURIComponent(profile.id) +
                    "&view=machine&cellMonitor=1"
                  }
                >
                  Open gateway monitor
                </a>
              ) : (
                <button disabled>Open gateway monitor</button>
              )}
            </>
          ) : (
            <span>
              This page stays offline. The ZIP includes a separate 59-signal
              assembly project, Cell1.ACD and a local gateway setup guide.
            </span>
          )}
          <a
            href={repository + "/blob/main/docs/rockwell-cell.md"}
            target="_blank"
            rel="noreferrer"
          >
            Rockwell agent runbook ↗
          </a>
        </div>
      </article>
    </div>
  );
}
