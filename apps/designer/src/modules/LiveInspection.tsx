import { useMemo, useState } from "react";
import { ViewRenderer } from "@openwebhmi/component-library";
import type { ComponentNode } from "@openwebhmi/protocol";
import type { Snapshot } from "../lib/agentPreview";
import { useLiveInspection } from "../lib/liveInspection";

interface LiveInspectionProps {
  snapshot: Snapshot;
  instance: number;
  onExit: () => void;
}

function unitsByPath(root: ComponentNode) {
  const units = new Map<string, string>();
  function visit(node: ComponentNode) {
    const props = node.props;
    if (
      props &&
      typeof props === "object" &&
      "unit" in props &&
      typeof props.unit === "string"
    ) {
      for (const { prop, source } of node.bindings) {
        if (prop === "value" && source.kind === "tag" && props.unit)
          units.set(source.path, props.unit);
      }
    }
    node.children.forEach(visit);
  }
  visit(root);
  return units;
}

export function LiveInspection({
  snapshot,
  instance,
  onExit,
}: LiveInspectionProps) {
  const {
    status,
    error,
    source,
    paths,
    boundValues,
    connect,
    disconnect,
    selectPage,
  } = useLiveInspection(snapshot.view);
  const [gateway, setGateway] = useState("ws://127.0.0.1:8080");
  const [username, setUsername] = useState("");
  const units = useMemo(() => unitsByPath(snapshot.view.root), [snapshot.view]);
  const live = status === "live";
  const active = live || status === "connecting";
  const available = paths.filter(
    (path) => live && boundValues[path]?.quality === "good",
  );
  const current = Object.fromEntries(
    available.map((path) => [path, boundValues[path]]),
  );
  return (
    <>
      <div className="mw-row binding-status">
        <strong>Live inspection · Read only</strong>
        <span role="status" data-state={status}>
          {status === "idle" ? "Not connected" : status}
        </span>
        {source && <code>{source}</code>}
        {active && <button onClick={disconnect}>Disconnect</button>}
        <button onClick={onExit}>Return to simulation</button>
      </div>
      <section
        className="binding-inspection"
        aria-label="Live binding inspection"
      >
        {error && <p role="alert">{error}</p>}
        {!active && (
          <form
            className="mw-row binding-login"
            onSubmit={(event) => {
              event.preventDefault();
              const field = event.currentTarget.elements.namedItem("password");
              if (!(field instanceof HTMLInputElement)) return;
              const password = field.value;
              field.value = "";
              connect(gateway.trim(), username.trim(), password);
            }}
          >
            <label>
              Gateway
              <input
                type="url"
                required
                value={gateway}
                spellCheck={false}
                onChange={(event) => setGateway(event.target.value)}
              />
            </label>
            <label>
              Username
              <input
                required
                autoComplete="off"
                value={username}
                onChange={(event) => setUsername(event.target.value)}
              />
            </label>
            <label>
              Password
              <input
                name="password"
                type="password"
                required
                autoComplete="off"
              />
            </label>
            <button type="submit" className="mw-next">
              Connect read-only
            </button>
            <small>
              Use a trusted local gateway or a secure wss:// address. For a
              local workspace, allow the gateway with --preview-gateway when
              launching the helper.
            </small>
          </form>
        )}
        <details open className="binding-list">
          <summary>
            Visible bindings · {available.length} of {paths.length} good
          </summary>
          <p>
            Up to 64 visible tags per page. Good samples become stale after 10
            seconds. Reconnect after publishing a missing tag.
          </p>
          <div tabIndex={0} role="region" aria-label="Binding values">
            <table>
              <thead>
                <tr>
                  <th>Tag path</th>
                  <th>Source</th>
                  <th>Value</th>
                  <th>Unit</th>
                  <th>Quality</th>
                  <th>Sample time (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {paths.map((path) => {
                  const sample = boundValues[path];
                  const quality = live
                    ? (sample?.quality ?? "waiting")
                    : sample
                      ? "stale"
                      : "unavailable";
                  const time =
                    sample && sample.ts > 0 ? new Date(sample.ts) : null;
                  return (
                    <tr key={path}>
                      <th scope="row">
                        <code>{path}</code>
                      </th>
                      <td>
                        {path.startsWith("system/sim/")
                          ? "Gateway simulation"
                          : path.split("/")[0]}
                      </td>
                      <td>
                        {current[path]
                          ? String(current[path].value.value)
                          : "—"}
                      </td>
                      <td>{units.get(path) ?? "—"}</td>
                      <td data-quality={quality}>{quality}</td>
                      <td>
                        {time && Number.isFinite(time.getTime())
                          ? time.toISOString()
                          : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </details>
      </section>
      <ViewRenderer
        key={instance}
        view={snapshot.view}
        projectTheme={snapshot.palette}
        projectId="inspection"
        connected={live}
        boundValues={current}
        onMachinePageChange={selectPage}
        onWriteTag={() => {}}
        onReadHistory={async () => []}
        onSubscribeAlarms={() => () => {}}
      />
    </>
  );
}
