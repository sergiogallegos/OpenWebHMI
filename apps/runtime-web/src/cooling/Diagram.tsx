import { useId } from "react";
import {
  instruments,
  limit,
  tags,
  type PlantTag,
  type PlantValues,
} from "./model";
import "./diagram.css";

interface DiagramProps {
  values: PlantValues;
  onSelect: (tag: PlantTag) => void;
}

interface MeterPosition {
  label: string;
  x: number;
  y: number;
}

const positions: Record<PlantTag, MeterPosition> = {
  supply: { label: "Rack supply", x: 1000, y: 516 },
  returnTemp: { label: "Rack return", x: 778, y: 80 },
  primaryIn: { label: "Chiller supply", x: 215, y: 516 },
  primaryOut: { label: "Chiller return", x: 234, y: 80 },
  flow: { label: "Loop flow", x: 680, y: 207 },
  pressure: { label: "Pressure", x: 840, y: 207 },
  level: { label: "Tank level", x: 402, y: 315 },
  valve: { label: "Valve position", x: 393, y: 204 },
  pumpA: { label: "Pump A", x: 768, y: 387 },
  pumpB: { label: "Pump B", x: 768, y: 518 },
  load: { label: "Cooling load", x: 1000, y: 80 },
  power: { label: "Chiller power", x: 173, y: 396 },
  ambient: { label: "Ambient", x: 79, y: 80 },
};

interface PumpProps {
  y: number;
  speed: number | null;
}

function Pump({ y, speed }: PumpProps) {
  const running = speed !== null && speed > 0;
  return (
    <g transform={`translate(742 ${y})`}>
      <path className="cooling-housing" d="M-16 13 -23 31H23L16 13Z" />
      <circle className="cooling-housing" r="26" />
      {speed === null ? (
        <text className="cooling-machine-name" y="6">
          ?
        </text>
      ) : (
        <path
          d="M-9 -14 15 0 -9 14Z"
          className={running ? "cooling-ink" : "cooling-housing"}
        />
      )}
      {running && <path className="cooling-ink" d="M88 -8 105 0 88 8Z" />}
      <text className="cooling-machine-name" x="73" y="-14">
        {speed === null ? "Unknown" : running ? "Running" : "Stopped"}
      </text>
    </g>
  );
}

function Chiller() {
  return (
    <g transform="translate(85 280)">
      <text className="cooling-machine-name" x="47" y="-82">
        Chiller
      </text>
      <rect
        className="cooling-housing"
        x="-65"
        y="-62"
        width="130"
        height="124"
        rx="5"
      />
      {[-31, 31].map((x) => (
        <g key={x} transform={`translate(${x} -28)`}>
          <circle r="23" className="cooling-detail" />
          {[0, 90, 180, 270].map((angle) => (
            <path
              key={angle}
              transform={`rotate(${angle})`}
              className="cooling-ink"
              d="M0 -2Q-8 -14 0 -19Q9 -20 9 -14L3 -1Z"
            />
          ))}
          <circle r="4" className="cooling-housing" />
        </g>
      ))}
      <path
        className="cooling-detail"
        d="M-65 4H65 M-53 18H45a6 6 0 0 1 0 12H-45a6 6 0 0 0 0 12H53"
      />
      <path className="cooling-ink" d="M-56 62h27v6h-27zM29 62h27v6H29z" />
    </g>
  );
}

function RackBank() {
  return (
    <g transform="translate(1000 280)">
      <text className="cooling-machine-name" x="-97" y="-15">
        Server
      </text>
      <text className="cooling-machine-name" x="-97" y="9">
        racks
      </text>
      <path className="cooling-pipe" d="M-33 -78V-89H33V-78M-33 78V95H33V78" />
      {[-33, 33].map((x) => (
        <g key={x} transform={`translate(${x} 0)`}>
          <rect
            className="cooling-housing"
            x="-29"
            y="-78"
            width="58"
            height="156"
            rx="3"
          />
          {Array.from({ length: 8 }, (_, row) => (
            <g key={row} transform={`translate(0 ${row * 18 - 63})`}>
              <rect
                className="cooling-detail"
                x="-22"
                y="-6"
                width="44"
                height="12"
                rx="1"
              />
              <path className="cooling-detail" d="M-17 0H4" />
              <circle className="cooling-ink" cx="15" r="2" />
            </g>
          ))}
          <path className="cooling-ink" d="M-24 78h48v5h-48z" />
        </g>
      ))}
    </g>
  );
}

function Exchanger() {
  return (
    <g transform="translate(550 291)">
      <text className="cooling-machine-name" y="-142">
        Plate heat
      </text>
      <text className="cooling-machine-name" y="-118">
        exchanger
      </text>
      <path
        className="cooling-pipe"
        d="M-70 -156V-69H-50M-70 160V69H-50M70 -156V-69H50M70 160V69H50"
      />
      <rect
        className="cooling-housing"
        x="-50"
        y="-96"
        width="100"
        height="192"
        rx="3"
      />
      {[-42, 42].map((x) => (
        <path key={x} className="cooling-detail" d={`M${x} -96v192`} />
      ))}
      {Array.from({ length: 10 }, (_, index) => (
        <path
          key={index}
          className="cooling-detail"
          transform={`translate(0 ${index * 16 - 81})`}
          d="M-33 0 0 15 33 0"
        />
      ))}
      <path
        className="cooling-housing"
        d="M-57 -92H57v10H-57ZM-57 82H57v10H-57Z"
      />
    </g>
  );
}

function Tank({ level }: { level: number | null }) {
  const clipId = useId();
  const height =
    level === null ? 0 : 125 * Math.min(1, Math.max(0, level / 100));
  const outline = "M-47 -41C-47 -70 47 -70 47 -41V41C47 70 -47 70 -47 41Z";
  return (
    <g transform="translate(276 305)">
      <text className="cooling-machine-name" y="-78">
        Buffer tank
      </text>
      <clipPath id={clipId}>
        <path d={outline} />
      </clipPath>
      <path className="cooling-housing" d={outline} />
      <g clipPath={`url(#${clipId})`}>
        <rect
          className="cooling-liquid"
          x="-47"
          y={62.5 - height}
          width="94"
          height={height}
        />
        {level === null ? (
          <text className="cooling-machine-name" y="6">
            ?
          </text>
        ) : (
          <path className="cooling-detail" d={`M-47 ${62.5 - height}h94`} />
        )}
      </g>
      <path className="cooling-detail" d={outline} />
      <path
        className="cooling-detail"
        d="M-47 -41H47M-47 41H47M-47 -21h10m-10 21h16m-16 21h10"
      />
    </g>
  );
}

export function Diagram({ values, onSelect }: DiagramProps) {
  const high = values.supply !== null && values.supply > limit;
  return (
    <svg
      className="cooling-diagram"
      viewBox="0 0 1100 590"
      role="group"
      aria-label="Cooling plant process diagram"
    >
      <g aria-hidden="true">
        <text className="cooling-loop-title" x="20" y="29">
          PRIMARY · CHILLED WATER
        </text>
        <text className="cooling-loop-title" x="620" y="29">
          SECONDARY · RACK COOLING
        </text>
        <path className="cooling-rule" d="M265 24H480M897 24H1080" />
        <path
          className="cooling-pipe"
          d="M480 135H85V451H480M276 451V365M620 135H1000V191M1000 375V451H620M653 451V323H883V451"
        />
        <path
          className="cooling-detail"
          d="M234 135V114M778 135V114M680 135V170M840 135V170M215 451V480M1000 451V480"
        />
        {[
          [234, 135],
          [778, 135],
          [680, 135],
          [840, 135],
          [215, 451],
          [1000, 451],
        ].map(([x, y]) => (
          <circle key={x} cx={x} cy={y} r="5" className="cooling-housing" />
        ))}
        {[
          [276, 451],
          [653, 451],
          [883, 451],
        ].map(([x, y]) => (
          <circle key={x} cx={x} cy={y} r="5.5" className="cooling-ink" />
        ))}
        {[
          [155, 135, 180],
          [316, 135, 180],
          [724, 135, 180],
          [921, 135, 180],
          [155, 451, 0],
          [390, 451, 0],
          [944, 451, 0],
        ].map(([x, y, angle]) => (
          <path
            key={`${x}-${y}`}
            className="cooling-ink"
            transform={`translate(${x} ${y}) rotate(${angle})`}
            d="M-8 -8 9 0 -8 8Z"
          />
        ))}
        <Chiller />
        <Tank level={values.level} />
        <g className="cooling-valve" transform="translate(393 135)">
          <path
            className="cooling-housing"
            d="M-24 -16 24 16V-16L-24 16ZM0 0V-33M-18 -33V-44H18V-33Z"
          />
          {values.valve === null ? (
            <text className="cooling-machine-name" y="-33">?</text>
          ) : (
            <rect
              x="-17"
              y="-43"
              width={Math.max(0, Math.min(100, values.valve)) * 0.34}
              height="9"
              className="cooling-liquid"
            />
          )}
        </g>
        <Exchanger />
        <RackBank />
        <Pump y={323} speed={values.pumpA} />
        <Pump y={451} speed={values.pumpB} />
      </g>
      {tags.map((tag) => {
        const { x, y, label } = positions[tag];
        const [code, description, unit] = instruments[tag];
        const reading = values[tag];
        const alarm = tag === "supply" && high;
        const formatted =
          reading === null ? "—" : reading.toFixed(unit === "°C" ? 1 : 0);
        const name = alarm ? "High supply" : label;
        return (
          <g
            key={tag}
            className="cooling-instrument"
            transform={`translate(${x} ${y})`}
            role="button"
            tabIndex={0}
            data-tag={tag}
            aria-label={`${description} · ${code} · ${alarm ? "High · " : ""}${reading === null ? "Unavailable" : formatted + " " + unit}`}
            data-status={
              alarm ? "high" : reading === null ? "unknown" : "normal"
            }
            onClick={() => onSelect(tag)}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                if (!event.repeat) onSelect(tag);
              }
            }}
          >
            <title>
              {code} · {description}
            </title>
            <rect x="-70" y="-32" width="140" height="64" rx="5" />
            <text className="cooling-reading-label" y="-10">
              {name}
            </text>
            <text className="cooling-reading" y="20">
              {formatted}
              <tspan> {unit}</tspan>
            </text>
          </g>
        );
      })}
    </svg>
  );
}
