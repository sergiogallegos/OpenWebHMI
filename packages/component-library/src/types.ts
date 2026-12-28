import type React from "react";
import type { CommandStatus, HistoryPoint, Quality, ServerMessage, SetpointSpec, TagValue } from "@openwebhmi/protocol";

export type PropSchemaField = {
  type:
    | "string"
    | "number"
    | "boolean"
    | "color"
    | "select"
    | "stringList"
    | "objectList";
  label?: string;
  options?: string[];
  default?: unknown;
};

export type PropSchema<Props> = {
  [Key in keyof Props & string]: PropSchemaField;
};

export type BindableProp<Props = any> = keyof Props & string;

export type BoundValue = {
  value: TagValue;
  quality: Quality;
  ts: number;
};

export type AlarmEvent = Extract<ServerMessage, { kind: "alarm.event" }>;

export type AlarmSubscribeOptions = {
  projectId: string;
  priorityMin?: number | null;
  priorityMax?: number | null;
};

export type HistoryReadOptions = {
  tagPath: string;
  tStartMs: number;
  tEndMs: number;
  aggregation: string;
  maxPoints: number;
};

export interface MachineAction {
  request: (value?: number, confirmed?: boolean) => void;
  setpoint?: SetpointSpec;
  offerId?: string;
  requestId?: string;
  requested?: number;
  accepted?: number;
  unit?: string;
  observed?: CommandStatus;
  unavailable?: string;
  detail?: string;
  result?: "pending" | "unknown" | "accepted" | "rejected" | "timeout";
}

export interface CameraSource {
  frame?: {
    image: React.ReactElement;
    capturedAt: number;
    part: string;
    result?: string;
  };
  refresh?: () => void;
}

export interface SessionIdentity {
  name: string;
  roles: readonly string[];
}

export type RuntimeContext = {
  projectTheme?: string;
  onLogout?: () => void;
  machineFrame?: {
    icons: Record<string, string>;
    renderHeader: (navigate: (page: string) => void) => React.ReactNode;
    commandStatus?: React.ReactNode;
    footerDetail?: React.ReactNode;
    production?: React.ReactElement;
    alarmHistory?: React.ReactNode;
    overviewDetail?: React.ReactNode;
    commandIcons?: ReadonlyMap<string, React.ReactNode>;
  };
  operatorSession?: SessionIdentity;
  cameras?: ReadonlyMap<string, CameraSource>;
  connected?: boolean;
  simulation?: boolean;
  onMachinePageChange?: (index: number) => void;
  machineActions?: ReadonlyMap<string, MachineAction>;
  mode: "runtime";
  onWriteTag: (path: string, value: TagValue) => void;
  liveValues?: Record<string, BoundValue | undefined>;
  onReadHistory?: (options: HistoryReadOptions) => Promise<HistoryPoint[]>;
  projectId?: string;
  onSubscribeAlarms?: (
    options: AlarmSubscribeOptions,
    callback: (event: AlarmEvent) => void,
  ) => () => void;
  onAckAlarm?: (alarmId: string, occurrenceId: string, note?: string | null) => void;
};

export type DesignerContext = {
  mode: "designer";
  isSelected: boolean;
};

export type RenderProps<Props> = {
  props: Props;
  bindings: Record<string, BoundValue | undefined>;
  context: RuntimeContext | DesignerContext;
  children?: React.ReactNode;
};

export type ComponentDefinition<Props = any> = {
  kind: string;
  defaultProps: Props;
  propsSchema: PropSchema<Props>;
  bindableProps: BindableProp<Props>[];
  Render: React.FC<RenderProps<Props>>;
  ThumbnailIcon?: React.FC;
};
