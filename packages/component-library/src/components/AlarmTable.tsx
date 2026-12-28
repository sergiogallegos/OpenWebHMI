import { useEffect, useMemo, useRef, useState } from "react";
import type React from "react";
import { alarmEventKey } from "@openwebhmi/protocol";
import type { AlarmEvent, ComponentDefinition, RuntimeContext } from "../types";
import { baseFont, designerStyle } from "./shared";

export type AlarmTableProps = {
  projectId: string;
  title: string;
  priorityBand: "all" | "critical" | "warning" | "info";
  stateFilter: "active" | "all";
  clearRetentionMs: number;
  maxEvents: number;
  events?: AlarmEvent[];
  onAck?: RuntimeContext["onAckAlarm"];
};

type SortKey = "priority" | "state" | "time";

const STATE_RANK: Record<AlarmEvent["state"], number> = {
  active: 0,
  acked: 1,
  cleared: 2,
  clear: 3,
};

/** Live operator alarm table with priority/state filtering and ack actions. */
export const AlarmTable: ComponentDefinition<AlarmTableProps> = {
  kind: "AlarmTable",
  defaultProps: {
    projectId: "phase1-demo",
    title: "Alarms",
    priorityBand: "all",
    stateFilter: "active",
    clearRetentionMs: 5_000,
    maxEvents: 500,
  },
  propsSchema: {
    projectId: { type: "string", label: "Project", default: "phase1-demo" },
    title: { type: "string", label: "Title", default: "Alarms" },
    priorityBand: {
      type: "select",
      label: "Priority band",
      options: ["all", "critical", "warning", "info"],
      default: "all",
    },
    stateFilter: {
      type: "select",
      label: "State filter",
      options: ["active", "all"],
      default: "active",
    },
    clearRetentionMs: { type: "number", label: "Clear retention ms", default: 5_000 },
    maxEvents: { type: "number", label: "Max completed events", default: 500 },
    events: { type: "string", label: "Events" },
    onAck: { type: "string", label: "Ack callback" },
  },
  bindableProps: [],
  Render({ props, context }) {
    const projectId =
      (context.mode === "runtime" ? context.projectId : undefined) ||
      props.projectId ||
      "phase1-demo";
    const subscribe = context.mode === "runtime" ? context.onSubscribeAlarms : undefined;
    const offline = context.mode === "runtime" && context.connected === false;
    const [events, setEvents] = useState<AlarmEvent[]>(() => props.events ?? []);
    const [priorityBand, setPriorityBand] = useState(props.priorityBand);
    const [stateFilter, setStateFilter] = useState(props.stateFilter);
    const [sortKey, setSortKey] = useState<SortKey>("priority");
    const [selectedId, setSelectedId] = useState<string | null>(null);
    const [note, setNote] = useState("");
    const [pinned, setPinned] = useState<Set<string>>(() => new Set());
    const clearedSince = useRef(new Map<string, number>());

    useEffect(() => {
      setPriorityBand(props.priorityBand);
    }, [props.priorityBand]);

    useEffect(() => {
      setStateFilter(props.stateFilter);
    }, [props.stateFilter]);

    useEffect(() => {
      if (props.events) {
        setEvents(limitEvents(props.events, props.maxEvents));
      }
    }, [props.events, props.maxEvents]);

    useEffect(() => {
      if (props.events) return;
      setEvents([]);
      setSelectedId(null);
      setNote("");
      setPinned(new Set());
      if (!subscribe || offline) return;
      return subscribe(
        { projectId, priorityMin: 1, priorityMax: 5 },
        (event) => {
          setEvents((current) => mergeEvent(current, event, props.maxEvents));
        },
      );
    }, [subscribe, projectId, props.events, props.maxEvents, offline]);

    useEffect(() => {
      const retentionMs = Math.max(0, props.clearRetentionMs);
      // Retain a delayed clear for its full display interval, independent of gateway clock skew
      // and activity on other occurrences. A pinned row starts a new interval on unpin.
      const now = performance.now();
      const arrivals = new Map<string, number>();
      let earliest = Infinity;
      for (const event of events) {
        if (event.state !== "cleared") continue;
        const key = alarmEventKey(event);
        if (pinned.has(key)) continue;
        const arrival = clearedSince.current.get(key) ?? now;
        arrivals.set(key, arrival);
        earliest = Math.min(earliest, arrival);
      }
      clearedSince.current = arrivals;
      if (retentionMs === 0 || !arrivals.size) return;
      const timer = setTimeout(() => {
        const cutoff = performance.now() - retentionMs;
        setEvents((current) =>
          current.filter(
            (event) =>
              event.state !== "cleared" ||
              (arrivals.get(alarmEventKey(event)) ?? Infinity) > cutoff,
          ),
        );
      }, Math.max(0, Math.ceil(earliest + retentionMs - now)));
      return () => clearTimeout(timer);
    }, [events, pinned, props.clearRetentionMs]);

    const visible = useMemo(
      () =>
        events
          .filter((event) => inPriorityBand(event.priority, priorityBand))
          .filter((event) =>
            stateFilter === "active"
              ? event.state === "active" || event.state === "acked"
              : true,
          )
          .sort((left, right) => compareAlarm(left, right, sortKey)),
      [events, priorityBand, sortKey, stateFilter],
    );

    const selected = visible.find((event) => alarmEventKey(event) === selectedId) ?? null;
    const onAck = props.onAck ?? (context.mode === "runtime" ? context.onAckAlarm : undefined);
    const roles = context.mode === "runtime" ? context.operatorSession?.roles : undefined;
    const authorized = !roles || roles.some((role) => ["Operator", "Designer", "Administrator"].includes(role));
    const canAck = !offline && authorized && !!onAck && selected?.state === "active" &&
      selected.acknowledged_at_ms == null && !!selected.occurrence_id?.trim();

    return (
      <section
        aria-label={props.title}
        style={{
          ...styles.shell,
          ...designerStyle(context.mode === "designer" ? context.isSelected : false),
        }}
      >
        <header style={styles.header}>
          <div>
            <h3 style={styles.title}>{props.title}</h3>
            <div style={styles.meta}>{visible.length} visible</div>
          </div>
          <div style={styles.filters} role="group" aria-label="Alarm filters">
            {(["all", "critical", "warning", "info"] as const).map((band) => (
              <button
                key={band}
                type="button"
                aria-label={band === "all" ? "All priorities" : undefined}
                aria-pressed={priorityBand === band}
                style={{
                  ...styles.chip,
                  ...(priorityBand === band ? styles.chipActive : null),
                }}
                onClick={() => setPriorityBand(band)}
              >
                {band}
              </button>
            ))}
            {(["active", "all"] as const).map((state) => (
              <button
                key={state}
                type="button"
                aria-label={state === "all" ? "All states" : undefined}
                aria-pressed={stateFilter === state}
                style={{
                  ...styles.chip,
                  ...(stateFilter === state ? styles.chipActive : null),
                }}
                onClick={() => setStateFilter(state)}
              >
                {state}
              </button>
            ))}
          </div>
        </header>

        <div style={styles.sortBar}>
          {(["priority", "state", "time"] as const).map((key) => (
            <button
              key={key}
              type="button"
              aria-pressed={sortKey === key}
              style={{
                ...styles.sortButton,
                ...(sortKey === key ? styles.sortActive : null),
              }}
              onClick={() => setSortKey(key)}
            >
              Sort: {key}
            </button>
          ))}
        </div>

        <div role="table" aria-label={props.title} style={styles.table}>
          <div role="row" style={{ ...styles.row, ...styles.headRow }}>
            <span role="columnheader">Pri</span>
            <span role="columnheader">Alarm</span>
            <span role="columnheader">Value</span>
            <span role="columnheader">State</span>
            <span role="columnheader">Time</span>
          </div>
          {visible.map((event) => (
            <div
              key={alarmEventKey(event)}
              data-occurrence-id={event.occurrence_id}
              role="row"
              onClick={() => {
                const key = alarmEventKey(event);
                if (key !== selectedId) setNote("");
                setSelectedId(key);
              }}
              style={{
                ...styles.row,
                cursor: "pointer",
                ...(event.state === "cleared" ? styles.cleared : null),
                ...(selectedId === alarmEventKey(event) ? styles.selected : null),
              }}
            >
              <span role="cell" style={priorityStyle(event.priority)}>{event.priority}</span>
              <span role="cell">
                <button
                  type="button"
                  aria-pressed={selectedId === alarmEventKey(event)}
                  style={styles.selectAlarm}
                >
                  <strong>{event.label}</strong>
                  <small style={styles.path}>{event.tag_path}</small>
                  {event.occurrence_id && (
                    <small style={styles.path}>Trip {event.occurrence_id}</small>
                  )}
                </button>
              </span>
              <span role="cell" style={styles.value}>
                {formatValue(event.value)}
                {event.quality !== "good" ? (
                  <span title={`Quality: ${event.quality}`} style={styles.quality}>
                    {event.quality.toUpperCase()}
                  </span>
                ) : null}
              </span>
              <span role="cell">{event.state === "active" && event.cleared_at_ms != null
                ? "Normal · needs ack" : event.state}</span>
              <span role="cell">{formatTime(event.transitioned_at_ms)}</span>
            </div>
          ))}
        </div>

        {visible.length === 0 ? <div style={styles.empty}>
          {offline ? "Alarms unavailable while disconnected." : "No matching alarms."}
        </div> : null}

        {selected ? (
          <form
            style={styles.ackPanel}
            onSubmit={(event) => {
              event.preventDefault();
              if (!canAck || !selected.occurrence_id) return;
              onAck(selected.alarm_id, selected.occurrence_id, note || null);
            }}
          >
            <div>
              <strong>{selected.label}</strong>
              <div style={styles.meta}>{selected.message}</div>
              <div style={styles.meta}>{selected.occurrence_id
                ? `Trip ${selected.occurrence_id}` : "Missing occurrence ID. Acknowledgment unavailable."}</div>
              {selected.activated_at_ms != null && <div style={styles.meta}>Activated {formatTime(selected.activated_at_ms)}</div>}
              {selected.cleared_at_ms != null && <div style={styles.meta}>Normal {formatTime(selected.cleared_at_ms)}</div>}
              {selected.acknowledged_at_ms != null && (
                <div style={styles.meta}>Acknowledged {formatTime(selected.acknowledged_at_ms)} {selected.who} {selected.note}</div>
              )}
            </div>
            <input
              aria-label="Ack note"
              disabled={!canAck}
              placeholder="Ack note"
              value={canAck ? note : ""}
              onChange={(event) => setNote(event.currentTarget.value)}
              style={styles.note}
            />
            <button type="submit" disabled={!canAck} style={styles.ack}>
              Ack
            </button>
            <button
              type="button"
              style={styles.secondary}
              onClick={() =>
                setPinned((current) => {
                  const next = new Set(current);
                  const key = alarmEventKey(selected);
                  if (next.has(key)) {
                    next.delete(key);
                  } else {
                    next.add(key);
                  }
                  return next;
                })
              }
            >
              {pinned.has(alarmEventKey(selected)) ? "Unpin" : "Pin"}
            </button>
          </form>
        ) : null}
      </section>
    );
  },
};

function mergeEvent(
  current: AlarmEvent[],
  event: AlarmEvent,
  maxEvents: number,
): AlarmEvent[] {
  return limitEvents(
    [event, ...current.filter((item) =>
      item.alarm_id !== event.alarm_id || item.occurrence_id !== event.occurrence_id
    )],
    maxEvents,
  );
}

function limitEvents(events: AlarmEvent[], maxEvents: number): AlarmEvent[] {
  const limit = Math.max(1, maxEvents || 500);
  if (events.length <= limit) return events;
  // Evicting an outstanding occurrence would hide it until the next replay.
  let completed = 0;
  return events.filter((event) =>
    event.state === "active" || event.state === "acked" || ++completed <= limit
  );
}

function compareAlarm(left: AlarmEvent, right: AlarmEvent, key: SortKey): number {
  switch (key) {
    case "state":
      return STATE_RANK[left.state] - STATE_RANK[right.state] || compareAlarm(left, right, "priority");
    case "time":
      return right.transitioned_at_ms - left.transitioned_at_ms;
    case "priority":
    default:
      return left.priority - right.priority || right.transitioned_at_ms - left.transitioned_at_ms;
  }
}

function inPriorityBand(priority: number, band: AlarmTableProps["priorityBand"]): boolean {
  switch (band) {
    case "critical":
      return priority <= 2;
    case "warning":
      return priority === 3;
    case "info":
      return priority >= 4;
    default:
      return true;
  }
}

function priorityStyle(priority: number): React.CSSProperties {
  const band = priority <= 2
    ? { color: "var(--on-error, #991b1b)", background: "var(--error, #fee2e2)" }
    : priority === 3
      ? warningStyle
      : { color: "var(--on-primary, #1f4e79)", background: "var(--primary-color, #dbeafe)" };
  return {
    display: "inline-flex",
    justifyContent: "center",
    width: 24,
    padding: "2px 0",
    borderRadius: 999,
    ...band,
    fontWeight: 700,
  };
}

function formatValue(value: AlarmEvent["value"]): string {
  return String(value.value);
}

function formatTime(ts: number): string {
  if (ts <= 0) {
    return "--";
  }
  return new Date(ts).toLocaleTimeString();
}

// The theme has no on-warning foreground. Keep text on a known background.
const warningStyle = {
  background: "var(--surface, #fef3c7)",
  color: "var(--text-primary, #92400e)",
  boxShadow: "inset 0 0 0 2px var(--warning, transparent)",
};

const styles = {
  shell: {
    display: "grid",
    gap: 10,
    minWidth: 0,
    padding: 12,
    border: "1px solid var(--secondary-color, #cbd2d9)",
    borderRadius: 8,
    background: "var(--surface, #ffffff)",
    color: "var(--text-primary, #1f2933)",
    fontFamily: baseFont,
  },
  header: {
    display: "grid",
    gridTemplateColumns: "minmax(160px, 1fr) auto",
    gap: 12,
    alignItems: "start",
  },
  title: {
    margin: 0,
    fontSize: 16,
  },
  meta: {
    overflowWrap: "anywhere" as const,
    marginTop: 3,
    color: "var(--text-secondary, #697586)",
    fontSize: 12,
  },
  filters: {
    display: "flex",
    flexWrap: "wrap" as const,
    gap: 6,
    justifyContent: "flex-end",
  },
  chip: {
    minHeight: 28,
    padding: "4px 8px",
    borderStyle: "solid",
    borderWidth: 1,
    borderColor: "var(--text-secondary, #cbd2d9)",
    borderRadius: 999,
    background: "var(--surface, #ffffff)",
    color: "var(--text-secondary, #52606d)",
    font: "inherit",
    fontSize: 12,
  },
  chipActive: {
    borderColor: "var(--primary-color, #1f4e79)",
    background: "var(--primary-color, #e0f2fe)",
    color: "var(--on-primary, #1f4e79)",
  },
  sortBar: {
    display: "flex",
    gap: 6,
    flexWrap: "wrap" as const,
  },
  sortButton: {
    minHeight: 28,
    padding: "4px 8px",
    borderStyle: "solid",
    borderWidth: 1,
    borderColor: "var(--text-secondary, #d9e2ec)",
    borderRadius: 6,
    background: "var(--surface, #ffffff)",
    color: "var(--text-secondary, #52606d)",
    fontSize: 12,
  },
  sortActive: {
    borderColor: "var(--primary-color, #1f4e79)",
    color: "var(--text-primary, #1f4e79)",
  },
  table: {
    display: "grid",
    overflowX: "auto" as const,
  },
  row: {
    display: "grid",
    gridTemplateColumns: "42px minmax(180px, 1.4fr) minmax(90px, 0.8fr) 84px 92px",
    gap: 10,
    alignItems: "center",
    minWidth: 620,
    padding: "8px 10px",
    border: 0,
    borderTop: "1px solid var(--secondary-color, #eef2f7)",
    background: "var(--surface, #ffffff)",
    color: "inherit",
    textAlign: "left" as const,
    font: "inherit",
    fontSize: 13,
  },
  headRow: {
    borderTop: 0,
    color: "var(--text-secondary, #52606d)",
    fontSize: 12,
    fontWeight: 700,
    textTransform: "uppercase" as const,
  },
  selected: {
    background: "var(--background, #eef6ff)",
  },
  selectAlarm: {
    padding: 0,
    border: 0,
    width: "100%",
    font: "inherit",
    color: "inherit",
    textAlign: "left" as const,
    background: "transparent",
    cursor: "pointer",
  },
  cleared: {
    opacity: 0.58,
  },
  path: {
    display: "block",
    overflowWrap: "anywhere" as const,
    marginTop: 2,
    color: "var(--text-secondary, #697586)",
    fontSize: 11,
  },
  value: {
    display: "inline-flex",
    flexWrap: "wrap" as const,
    overflowWrap: "anywhere" as const,
    gap: 6,
    alignItems: "center",
  },
  quality: {
    display: "inline-flex",
    justifyContent: "center",
    padding: "0 5px",
    fontSize: 11,
    alignItems: "center",
    height: 18,
    borderRadius: 999,
    ...warningStyle,
    fontWeight: 700,
  },
  empty: {
    padding: 18,
    border: "1px dashed var(--secondary-color, #cbd2d9)",
    borderRadius: 6,
    color: "var(--text-secondary, #697586)",
    textAlign: "center" as const,
  },
  ackPanel: {
    display: "grid",
    gridTemplateColumns: "minmax(180px, 1fr) minmax(160px, 260px) auto auto",
    gap: 8,
    alignItems: "center",
    padding: 10,
    border: "1px solid var(--secondary-color, #d9e2ec)",
    borderRadius: 6,
    background: "var(--background, #f8fafc)",
  },
  note: {
    minHeight: 32,
    border: "1px solid var(--text-secondary, #9aa5b1)",
    background: "var(--surface, #ffffff)",
    color: "var(--text-primary, #1f2933)",
    borderRadius: 6,
    padding: "4px 8px",
  },
  ack: {
    minHeight: 32,
    padding: "4px 10px",
    border: "1px solid var(--primary-color, #1f4e79)",
    borderRadius: 6,
    background: "var(--button-primary, var(--primary-color, #1f4e79))",
    color: "var(--on-button-primary, var(--on-primary, #ffffff))",
    fontWeight: 700,
  },
  secondary: {
    minHeight: 32,
    padding: "4px 10px",
    border: "1px solid var(--text-secondary, #cbd2d9)",
    color: "var(--text-primary, #1f2933)",
    borderRadius: 6,
    background: "var(--surface, #ffffff)",
  },
};
