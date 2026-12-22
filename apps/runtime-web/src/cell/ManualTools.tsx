import {
  blockedReason,
  type Device,
  type initial,
} from "../../../../examples/projects/automated-cell-1/simulation";
import "./manual.css";

interface StationProps {
  state: typeof initial;
}

const devices = [
  {
    id: "robot",
    title: "Transfer robot",
    rest: "Home",
    working: "At pick",
    forward: "Move to pick",
    reverse: "Return robot",
  },
  {
    id: "clamp",
    title: "Clamp cylinder",
    rest: "Open",
    working: "Closed",
    forward: "Close clamp",
    reverse: "Open clamp",
  },
  {
    id: "servo",
    title: "Index servo",
    rest: "Home",
    working: "Indexed",
    forward: "Index servo",
    reverse: "Home servo",
  },
  {
    id: "vision",
    title: "Vision sensor",
    rest: "Ready",
    working: "Inspection passed",
    forward: "Trigger inspection",
    reverse: "Trigger inspection",
  },
] as const;

function feedback(state: typeof initial, device: Device) {
  if (!state.running) return state.devices[device];
  switch (device) {
    case "robot":
      return state.phase === 0;
    case "clamp":
      return state.phase > 0;
    case "servo":
      return state.phase >= 2;
    case "vision":
      return state.phase === 3;
  }
}

function DeviceDrawing({
  device,
  active,
}: {
  device: Device;
  active: boolean;
}) {
  return (
    <svg
      className="station-drawing"
      aria-hidden="true"
      viewBox="0 0 160 92"
      fill="none"
      stroke="currentColor"
      strokeWidth={3}
      strokeLinejoin="round"
      strokeLinecap="round"
    >
      {device === "robot" && (
        <>
          <path d="M18 82h63M27 82v-9h45v9M39 73V62h21v11" />
          <path
            strokeWidth={11}
            d={active ? "M49 60 78 23 129 38" : "M49 60 33 22 88 15"}
          />
          <g className="station-joint">
            <circle cx="49" cy="60" r="10" />
            <circle cx={active ? 78 : 33} cy={active ? 23 : 22} r="9" />
          </g>
          <g transform={active ? "translate(129 38)" : "translate(88 15)"}>
            <path d="M0 0v13m-10 12V13h20v12" />
            <circle r="6" className="station-joint" />
          </g>
          <path opacity=".55" d="M111 82h35m-28 0V68h21v14" />
        </>
      )}
      {device === "clamp" && (
        <>
          <path d="M9 25h76v42H9zM17 25v42m60-42v42M22 70v8m-6 0h12m36-8v8m-6 0h12M149 21v50" />
          <g transform={active ? "translate(24 0)" : undefined}>
            <path d="M29 28v36m8-36v36" />
            <path
              d="M37 40h60v12H37M97 30h7v32h-7z"
              className="station-joint"
            />
          </g>
          <path opacity=".6" d="M129 33h20v26h-20z" />
        </>
      )}
      {device === "servo" && (
        <>
          <path d="M12 30h39v32H12zM18 30V18h18v12M51 40h14v12H51M65 26h85v40H65zM65 36h85M65 56h85M71 46h72" />
          <g transform={active ? "translate(42 0)" : undefined}>
            <path d="M73 20h26v51H73z" className="station-joint" />
            <path d="M77 20V9h18v11M81 34h10m-10 8h10" />
          </g>
          <path d="M75 82h67m-67-4v8m67-8v8" opacity=".55" />
        </>
      )}
      {device === "vision" && (
        <>
          <path d="M56 7h48v25H56zM65 32v9h30v-9M64 16h4M38 82h84M62 82V69h36v13" />
          <path strokeDasharray="4 5" d="M68 44 49 73m43-29 19 29" />
          <path
            className="station-joint"
            d="M72 42h16l18 26H54z"
            opacity={active ? 1 : 0.25}
          />
          {active && <path d="m71 56 6 6 12-13" />}
        </>
      )}
    </svg>
  );
}

export function StationSequence({
  state,
  open,
}: StationProps & { open: () => void }) {
  return (
    <div
      className="station-sequence"
      role="group"
      aria-label="Station 01 sequence"
    >
      {devices.map((device, index) => {
        const active = feedback(state, device.id);
        const current = state.running && state.phase === index;
        return (
          <button
            key={device.id}
            type="button"
            onClick={open}
            aria-current={current ? "step" : undefined}
            aria-label={device.title + " · Open manual tools"}
          >
            <DeviceDrawing device={device.id} active={active} />
            <span>
              <b>{device.title}</b>
              <span>
                {current && device.id === "vision"
                  ? "Inspecting"
                  : active
                    ? device.working
                    : device.rest}
              </span>
            </span>
            <span className="sequence-number">0{index + 1}</span>
          </button>
        );
      })}
    </div>
  );
}

export function ManualTools({
  state,
  send,
  canOperate,
}: StationProps & { canOperate: boolean; send: (device: Device) => void }) {
  const reason = canOperate
    ? blockedReason(state, "robot")
    : "Operator role required";
  return (
    <section className="manual-tools" aria-label="Station 01 devices">
      <div className="manual-condition" role="status">
        <strong>Station 01 · Simulation</strong>
        <span>
          {reason || "Manual enabled. Commands affect this simulation only."}
        </span>
      </div>
      <div className="manual-grid">
        {devices.map((device, index) => {
          const active = feedback(state, device.id);
          return (
            <article key={device.id}>
              <h3>
                {device.title}
                <small>0{index + 1}</small>
              </h3>
              <div className="manual-readout" data-active={active}>
                <DeviceDrawing device={device.id} active={active} />
                <div>
                  <span>Feedback</span>
                  <strong>
                    {state.running && active && device.id === "vision"
                      ? "Inspecting"
                      : active
                        ? device.working
                        : device.rest}
                  </strong>
                </div>
              </div>
              <button
                type="button"
                disabled={!!reason || (device.id === "vision" && active)}
                onClick={() => send(device.id)}
              >
                {state.devices[device.id] ? device.reverse : device.forward}
              </button>
            </article>
          );
        })}
      </div>
    </section>
  );
}
