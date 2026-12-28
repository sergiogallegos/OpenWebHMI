import { useEffect, useMemo, useState } from "react";
import type { AlarmEvent, ComponentDefinition } from "../types";
import { baseFont, designerStyle } from "./shared";

export type AlarmBannerProps = {
  projectId: string;
  showZero: boolean;
  clickAction: "none" | "scroll-to-alarm-table";
  events?: AlarmEvent[];
};

type Band = "critical" | "warning" | "info";

/** Compact active-alarm count strip grouped by priority band. */
export const AlarmBanner: ComponentDefinition<AlarmBannerProps> = {
  kind: "AlarmBanner",
  defaultProps: {
    projectId: "",
    showZero: false,
    clickAction: "none",
  },
  propsSchema: {
    projectId: { type: "string", label: "Project", default: "" },
    showZero: { type: "boolean", label: "Show zero", default: false },
    clickAction: {
      type: "select",
      label: "Click action",
      options: ["none", "scroll-to-alarm-table"],
      default: "none",
    },
    events: { type: "objectList", label: "Events", default: [] },
  },
  bindableProps: [],
  Render({ props, context }) {
    const projectId = (context.mode === "runtime" ? context.projectId : "") || props.projectId || "phase1-demo";
    const subscribe = context.mode === "runtime" ? context.onSubscribeAlarms : undefined;
    const offline = context.mode === "runtime" && context.connected === false;
    const [events, setEvents] = useState<AlarmEvent[]>(props.events ?? []);

    useEffect(() => {
      if (props.events) {
        setEvents(props.events);
      }
    }, [props.events]);

    useEffect(() => {
      if (props.events) return;
      setEvents([]);
      if (!subscribe || offline) return;
      return subscribe(
        { projectId, priorityMin: 1, priorityMax: 5 },
        (event) => setEvents((current) => mergeEvent(current, event)),
      );
    }, [subscribe, projectId, props.events, offline]);

    const counts = useMemo(() => countBands(events), [events]);
    const bands = (["critical", "warning", "info"] as const).filter(
      (band) => props.showZero || counts[band] > 0,
    );

    return (
      <section
        aria-label="Alarm banner"
        style={{
          ...styles.shell,
          ...designerStyle(context.mode === "designer" ? context.isSelected : false),
        }}
      >
        {offline ? <span style={styles.empty}>Alarms unavailable while disconnected.</span>
          : bands.length === 0 ? <span style={styles.empty}>No active alarms</span> : null}
        {!offline && bands.map((band) => (
          <button
            key={band}
            type="button"
            aria-label={`${band} alarms`}
            onClick={() => {
              if (props.clickAction === "scroll-to-alarm-table") {
                document.querySelector("[aria-label='Alarms']")?.scrollIntoView();
              }
            }}
            style={{ ...styles.pill, ...bandStyle(band) }}
          >
            <span>{labelForBand(band)}</span>
            <strong>{counts[band]}</strong>
          </button>
        ))}
      </section>
    );
  },
};

function mergeEvent(current: AlarmEvent[], event: AlarmEvent): AlarmEvent[] {
  const other = current.filter((item) =>
    item.alarm_id !== event.alarm_id || item.occurrence_id !== event.occurrence_id
  );
  return event.state === "active" || event.state === "acked" ? [event, ...other] : other;
}

function countBands(events: AlarmEvent[]): Record<Band, number> {
  const counts = { critical: 0, warning: 0, info: 0 };
  for (const event of events) {
    if (event.state !== "active" && event.state !== "acked") {
      continue;
    }
    counts[bandForPriority(event.priority)] += 1;
  }
  return counts;
}

function bandForPriority(priority: number): Band {
  if (priority <= 2) {
    return "critical";
  }
  if (priority === 3) {
    return "warning";
  }
  return "info";
}

function labelForBand(band: Band): string {
  switch (band) {
    case "critical":
      return "Critical";
    case "warning":
      return "Warning";
    case "info":
      return "Info";
  }
}

function bandStyle(band: Band) {
  switch (band) {
    case "critical":
      return {
        color: "var(--on-error, #7f1d1d)",
        background: "var(--error, #fee2e2)",
        borderColor: "var(--error, #fecaca)",
      };
    case "warning":
      return {
        color: "var(--text-primary, #78350f)",
        background: "var(--surface, #fef3c7)",
        borderColor: "var(--warning, #fde68a)",
      };
    case "info":
      return {
        color: "var(--on-primary, #1e3a8a)",
        background: "var(--primary-color, #dbeafe)",
        borderColor: "var(--primary-color, #bfdbfe)",
      };
  }
}

const styles = {
  shell: {
    display: "flex",
    flexWrap: "wrap" as const,
    gap: 8,
    minHeight: 38,
    alignItems: "center",
    padding: 8,
    border: "1px solid var(--secondary-color, #cbd2d9)",
    borderRadius: 8,
    background: "var(--surface, #ffffff)",
    fontFamily: baseFont,
  },
  pill: {
    display: "inline-flex",
    gap: 8,
    alignItems: "center",
    minHeight: 30,
    padding: "5px 10px",
    border: "1px solid",
    borderRadius: 999,
    fontFamily: baseFont,
    cursor: "pointer",
  },
  empty: {
    color: "var(--text-secondary, #697586)",
    fontSize: 13,
  },
};
