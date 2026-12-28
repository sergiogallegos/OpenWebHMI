import { MachineNavigation } from "./Industrial";
import { Children, useState, type ReactNode } from "react";
import type { ComponentDefinition } from "../types";
import { tagValueToText } from "./shared";
import "./MachineFrame.css";
import { stationDensity, stationStyle } from "./stationTokens";
import {
  ControlStatus,
  StationControls,
  StationHeader,
  StationWordmark,
  stationIcons,
} from "./Station";

interface FrameProps {
  title: string;
  logo?: string;
  badge: string;
  shift?: string;
  clock?: string;
  pages: string[];
  active: number;
  onSelect: (index: number) => void;
  icons?: Record<string, string>;
  alarms: string;
  message: string;
  status: string;
  indicators?: ReactNode;
  statusBar?: ReactNode;
  pageTitle?: ReactNode;
  commands: ReactNode;
  footer: ReactNode;
  children: ReactNode;
  extra?: ReactNode;
}
export function MachineFrame({
  title,
  logo,
  badge,
  shift,
  clock,
  pages,
  active,
  onSelect,
  icons,
  alarms,
  message,
  status,
  indicators,
  statusBar,
  pageTitle,
  commands,
  footer,
  children,
  extra,
}: FrameProps) {
  return (
    <MachineNavigation.Provider
      value={
        new Map(
          pages.flatMap((name, index) =>
            index === active || pages.indexOf(name) !== pages.lastIndexOf(name)
              ? []
              : [[name, () => onSelect(index)] as const],
          ),
        )
      }
    >
      <div className="machine-frame" data-density={stationDensity} style={stationStyle}>
        <header>
          {statusBar ?? (
            <>
              <strong>
                {logo ? (
                  <img
                    src={logo}
                    alt="Company logo"
                    style={{ maxHeight: 40, maxWidth: 150 }}
                  />
                ) : (
                  <>
                    <svg
                      width="36"
                      height="36"
                      viewBox="0 0 64 64"
                      fill="none"
                      aria-hidden="true"
                    >
                      <path
                        d="M22 14H12V50H22 M42 14H52V50H42"
                        stroke="currentColor"
                        strokeWidth="4"
                        strokeLinecap="square"
                      />
                      <circle cx="32" cy="32" r="5" fill="currentColor" />
                    </svg>
                    OpenWebHMI
                  </>
                )}
              </strong>
              <h1>{title}</h1>
              <b>{badge}</b>
              {shift && <span>{shift}</span>}
              {clock && <time>{clock}</time>}
            </>
          )}
        </header>
        <nav aria-label="Machine screens">
          {pages.map((name, index) => (
            <button
              key={index}
              type="button"
              aria-current={index === active ? "page" : undefined}
              onClick={() => onSelect(index)}
            >
              {icons?.[name] && (
                <svg
                  width="22"
                  height="22"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  aria-hidden="true"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <path d={icons[name]} />
                </svg>
              )}
              {name}
              {name === "Alarms" && Number(alarms) > 0 && <sup>{alarms}</sup>}
            </button>
          ))}
        </nav>
        <div
          key={active}
          className="machine-content"
          role="region"
          aria-label={pages[active]}
          tabIndex={0}
        >
          <div className="heading">
            <h2>{pageTitle ?? pages[active]}</h2>
            {indicators ?? (
              <>
                {" "}
                <span
                  data-state={status}
                  className={
                    "pill " +
                    (["Faulted", "Running"].includes(status) ? status : "")
                  }
                >
                  {status}
                </span>
                <span role="status">{message}</span>
              </>
            )}
          </div>
          {children}
        </div>
        <div className="commands">{commands}</div>
        <div className="strip">
          {footer}
          {statusBar && !logo && <StationWordmark />}
        </div>
        {extra}
      </div>
    </MachineNavigation.Provider>
  );
}

interface LayoutProps {
  customHeader: boolean;
  title: string;
  logo: string;
  pages: string[];
  message: string;
  status: string;
  alarms: string;
  operator: string;
  clock: string;
}
export const MachineLayout: ComponentDefinition<LayoutProps> = {
  kind: "MachineLayout",
  defaultProps: {
    customHeader: false,
    title: "Machine",
    logo: "",
    pages: ["Overview", "Diagnostics"],
    message: "",
    status: "Unavailable",
    alarms: "—",
    operator: "",
    clock: "",
  },
  propsSchema: {
    customHeader: {
      type: "boolean",
      label: "Use second child as status header",
    },
    title: { type: "string", label: "Machine title" },
    logo: { type: "string", label: "Logo URL (blank for OpenWebHMI)" },
    pages: {
      type: "stringList",
      label: "Page names (first child is the persistent command bar)",
    },
    message: { type: "string", label: "Operator instruction" },
    status: { type: "string", label: "Machine state" },
    alarms: { type: "string", label: "Alarm count" },
    operator: { type: "string", label: "Operator" },
    clock: { type: "string", label: "Clock" },
  },
  bindableProps: ["message", "status", "alarms", "operator", "clock"],
  Render({ props, bindings, children, context }) {
    const [selected, setSelected] = useState(0);
    function select(index: number) {
      setSelected(index);
      if (context.mode === "runtime") context.onMachinePageChange?.(index);
    }
    const [commands, ...slots] = Children.toArray(children);
    const content = props.customHeader ? slots.slice(1) : slots;
    const pages = content.map((_, index) =>
      typeof props.pages?.[index] === "string"
        ? props.pages[index]
        : "Page " + (index + 1),
    );
    const frame = context.mode === "runtime" ? context.machineFrame : undefined;
    if (frame?.production && !pages.includes("Production")) {
      pages.push("Production");
      content.push(frame.production);
    }
    const active = selected < pages.length ? selected : 0;
    const disconnected =
      context.mode === "runtime" && context.connected === false;
    const stale = Object.values(bindings).some(
      (value) => value?.quality !== "good",
    );
    function read(key: "status" | "operator" | "clock" | "message" | "alarms") {
      if (!(key in bindings)) return props[key];
      const bound = bindings[key];
      return !disconnected && bound?.quality === "good"
        ? tagValueToText(bound.value)
        : "—";
    }
    function connectionLabel() {
      if (context.mode === "designer") return "Design preview";
      if (disconnected) return "Disconnected";
      if (stale)
        return context.simulation
          ? "Simulation data unavailable"
          : "Data unavailable";
      if (context.simulation) return "Offline simulation";
      return context.connected ? "Gateway connected" : "Connection unknown";
    }
    const badge = connectionLabel();
    const runtime = context.mode === "runtime" ? context : undefined;
    const station =
      !frame &&
      (!runtime?.projectTheme || runtime.projectTheme === "OpenWebHMI");
    const status = disconnected ? "Unavailable" : read("status");
    const compact = station && !!runtime?.machineActions;
    const alarmsIndex = pages.indexOf("Alarms");
    return (
      <MachineFrame
        icons={
          frame?.icons ??
          (station
            ? Object.fromEntries(
                pages.map((name) => [
                  name,
                  typeof stationIcons[name] === "string"
                    ? stationIcons[name]
                    : "M4 3h16v18H4zM8 8h8M8 12h8M8 16h4",
                ]),
              )
            : undefined)
        }
        statusBar={
          frame?.renderHeader((page) => {
            const index = pages.indexOf(page);
            if (index >= 0 && index === pages.lastIndexOf(page)) select(index);
          }) ??
          (station ? (
            <StationHeader
              state={status}
              badge={badge}
              title={props.title}
              logo={props.logo}
              alarms={read("alarms")}
              onAlarms={
                alarmsIndex >= 0 && alarmsIndex === pages.lastIndexOf("Alarms")
                  ? () => select(alarmsIndex)
                  : undefined
              }
              session={runtime?.operatorSession}
              logout={runtime?.onLogout}
            />
          ) : undefined)
        }
        title={props.title}
        logo={props.logo}
        pages={pages}
        active={active}
        onSelect={select}
        badge={badge}
        status={status}
        message={disconnected ? "Gateway disconnected" : read("message")}
        clock={read("clock")}
        alarms={read("alarms")}
        indicators={props.customHeader ? (
          <>
            {slots[0]}
            {pages[active] === "Overview" && frame?.overviewDetail}
          </>
        ) : undefined}
        commands={
          <StationControls.Provider value={compact}>
            {frame?.commandStatus}
            {compact && runtime?.machineActions && (
              <ControlStatus
                connected={!!runtime.connected}
                actions={runtime.machineActions}
              />
            )}
            {commands}
          </StationControls.Provider>
        }
        footer={
          <>
            <span>{badge}</span>
            <span>Alarms · {read("alarms")}</span>
            <span>{frame?.footerDetail ?? read("operator")}</span>
          </>
        }
      >
        {content[active] ??
          "Add a command bar as the first child, then one child per page."}
        {pages[active] === "Alarms" && frame?.alarmHistory}
      </MachineFrame>
    );
  },
};
