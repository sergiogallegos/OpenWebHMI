import { InspectionConveyor } from "./components/InspectionConveyor";
import {
  CommandBar,
  OperatorSession,
  IoMonitor,
  CameraViewer,
  InspectionTable,
} from "./components/Operations";
import {
  MachineStatusBar,
  OperatorMessage,
  ModeSelector,
  DeviceCard,
  KpiCard,
  ResultIndicator,
} from "./components/Industrial";
import { PermissiveList, SignalChip } from "./components/SignalChip";
import { MachineCommand } from "./components/MachineCommand";
import { MachineLayout } from "./components/MachineLayout";
import type { ComponentDefinition } from "./types";
import { AlarmBanner } from "./components/AlarmBanner";
import { AlarmTable } from "./components/AlarmTable";
import { BarChart } from "./components/BarChart";
import { Button } from "./components/Button";
import { Card } from "./components/Card";
import { Container } from "./components/Container";
import { DataGrid } from "./components/DataGrid";
import { Divider } from "./components/Divider";
import { Dropdown } from "./components/Dropdown";
import { Gauge } from "./components/Gauge";
import { Image } from "./components/Image";
import { Indicator } from "./components/Indicator";
import { Label } from "./components/Label";
import { Modal } from "./components/Modal";
import { MultiState } from "./components/MultiState";
import { NumericInput } from "./components/NumericInput";
import { PieChart } from "./components/PieChart";
import { ProgressBar } from "./components/ProgressBar";
import { Slider } from "./components/Slider";
import { Spinner } from "./components/Spinner";
import { Stepper } from "./components/Stepper";
import { Tabs } from "./components/Tabs";
import { ToggleSwitch } from "./components/ToggleSwitch";
import { Trend } from "./components/Trend";
import { ValueDisplay } from "./components/ValueDisplay";
import { PressureBadge } from "./extensions/pressure-badge/PressureBadge";
import { materialPack } from "./packs/material";

export const components: readonly ComponentDefinition[] = [
  Label,
  ValueDisplay,
  PressureBadge,
  NumericInput,
  Indicator,
  InspectionConveyor,
  Image,
  Container,
  AlarmTable,
  Trend,
  Gauge,
  ProgressBar,
  Slider,
  Dropdown,
  ToggleSwitch,
  Button,
  MultiState,
  AlarmBanner,
  Tabs,
  Modal,
  DataGrid,
  BarChart,
  PieChart,
  Card,
  Spinner,
  Divider,
  Stepper,
  CommandBar,
  OperatorSession,
  IoMonitor,
  CameraViewer,
  InspectionTable,
  MachineLayout,
  MachineCommand,
  SignalChip,
  PermissiveList,
  MachineStatusBar,
  OperatorMessage,
  ModeSelector,
  DeviceCard,
  KpiCard,
  ResultIndicator,
] as const;

export const componentRegistry: Record<string, ComponentDefinition> =
  Object.fromEntries(
    components.map((component) => [component.kind, component]),
  );

const packs: Record<string, Record<string, ComponentDefinition>> = {
  default: componentRegistry,
  material: materialPack,
};

const warnedFallbacks = new Set<string>();

export function getComponentDefinition(
  typeId: string,
  packId: string | null | undefined = null,
): ComponentDefinition | undefined {
  const normalizedPackId = packId || "default";
  const pack = packs[normalizedPackId] ?? componentRegistry;
  if (Object.prototype.hasOwnProperty.call(pack, typeId)) {
    return pack[typeId];
  }
  if (!Object.prototype.hasOwnProperty.call(componentRegistry, typeId)) {
    return undefined;
  }
  const fallback = componentRegistry[typeId];
  if (fallback && normalizedPackId !== "default") {
    const warningKey = `${normalizedPackId}:${typeId}`;
    if (!warnedFallbacks.has(warningKey)) {
      warnedFallbacks.add(warningKey);
      console.warn(
        `${normalizedPackId} pack: ${typeId} rendered with default style; not in pack`,
      );
    }
  }
  return fallback;
}
