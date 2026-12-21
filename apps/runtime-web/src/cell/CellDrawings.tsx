import { useId } from "react";

export function RotorDrawing({ rejected }: { rejected: boolean }) {
  const metal = useId();
  const holes = Array.from({ length: 8 }, (_, index) => (index * Math.PI) / 4);
  return (
    <svg
      viewBox="0 0 560 350"
      role="img"
      aria-label="Rotor inspection drawing"
      className="engineering"
    >
      <defs>
        <linearGradient id={metal}>
          <stop stopColor="#92a9bc" />
          <stop offset=".28" stopColor="#e5edf3" />
          <stop offset=".65" stopColor="#99adbc" />
          <stop offset=".93" stopColor="#6d8394" />
          <stop offset="1" stopColor="#a7bac6" />
        </linearGradient>
      </defs>
      <g transform="translate(273 174)" stroke="#63869f" strokeWidth="1.2">
        <ellipse cy="59" rx="185" ry="96" fill="#223d5712" stroke="none" />
        <path d="M-184 0v43a184 96 0 0 0 368 0V0" fill={`url(#${metal})`} />
        <path d="M-184 34a184 96 0 0 0 368 0" fill="none" />
        <ellipse rx="184" ry="96" fill="#d9e5ee" />
        <ellipse rx="176" ry="91" fill="none" stroke="white" strokeWidth="2" />
        <ellipse rx="132" ry="69" fill="none" strokeDasharray="8 4 2 4" />
        {holes.map((angle) => (
          <g
            key={angle}
            transform={`translate(${132 * Math.cos(angle)} ${69 * Math.sin(angle)})`}
          >
            <ellipse rx="17" ry="9" fill="#fff" />
            <ellipse rx="15" ry="8" fill="#577183" />
            <path
              d="M-13 4q13-10 26 0Q0 13-13 4"
              fill="#8ca6b8"
              stroke="none"
            />
          </g>
        ))}
        <path
          d="M-89 -3v-24h178v24a89 46 0 0 1-178 0"
          fill={`url(#${metal})`}
        />
        <ellipse cy="-27" rx="89" ry="46" fill="#ecf3f9" />
        <ellipse cy="-27" rx="61" ry="32" fill="#526b80" />
        <path d="M-60 -21Q0 -50 60 -21A61 32 0 0 1-60 -21" fill="#9fb4c4" />
        <path
          d="M-205 0h410M0 -124v247"
          strokeDasharray="13 4 2 4"
          stroke="#34658b"
          fill="none"
        />
      </g>
      <g fill="none" stroke="var(--ink)" strokeWidth="1.5">
        <path d="M273 117L345 40h85M177 124L116 50H34M394 247l65 42h66" />
        <circle cx="273" cy="117" r="4" />
        <circle cx="177" cy="124" r="4" />
        <circle cx="394" cy="247" r="4" />
      </g>
      <g fill="currentColor" fontSize="15" fontWeight="600">
        <text x="34" y="42">
          8 × bores
        </text>
        <text x="345" y="32">
          Hub profile
        </text>
        <text x="450" y="310">
          Outer rim
        </text>
      </g>
      <path
        d="M89 169a184 96 0 0 0 368 0"
        fill="none"
        strokeWidth="3"
        stroke={rejected ? "var(--error)" : "var(--ink)"}
      />
    </svg>
  );
}

function Conveyor({ x, y }: { x: number; y: number }) {
  return (
    <g
      transform={`translate(${x} ${y})`}
      stroke="#526c82"
      strokeLinejoin="round"
    >
      {[0, 136].map((dx) => (
        <g key={dx} transform={`translate(${dx} ${-dx * 0.4})`}>
          <path d="M5 8v75h7V8M78 39v74h8V39" fill="#7b96a8" />
          <path d="M2 84h14m58 30h16" strokeWidth="4" />
        </g>
      ))}
      <path d="M0 0l73 33 159-64-73-33Z" fill="#dae5ed" />
      {Array.from({ length: 15 }, (_, i) => (
        <path
          key={i}
          d={`M${i * 10 + 6} ${-(i * 10 + 6) * 0.4}l71 32`}
          stroke="#91aab9"
          strokeWidth="4"
        />
      ))}
      <path d="M73 33l159-64v34L73 67Z" fill="#54768d" />
      <path d="M0 0l73 33v34L0 34Z" fill="#9cb0bf" />
      <path d="M73 39l159-64M73 58l159-64" stroke="#bed1de" />
      <path d="M0 0v-7l159-64v7Z" fill="#bdcdd8" />
      <ellipse cx="111" cy="-15" rx="36" ry="15" fill="#344f63" />
      <ellipse cx="111" cy="-21" rx="36" ry="15" fill="#e4edf4" />
      <ellipse cx="111" cy="-21" rx="14" ry="6" fill="#658497" />
    </g>
  );
}

export function EquipmentDrawing({ blocked }: { blocked: boolean }) {
  return (
    <svg
      role="img"
      aria-label="Inspection cell equipment model"
      className="engineering"
      viewBox="0 0 800 365"
    >
      <path d="M12 277L540 68l243 108-530 178Z" fill="#819bad1a" />
      <g stroke="#91aabc" strokeDasharray="5 5">
        <path d="M45 299L684 45M143 348L782 95M343 333L60 206M552 255L271 129M754 175L476 50" />
      </g>
      <Conveyor x={42} y={214} />
      <Conveyor x={452} y={151} />
      <g stroke="#4c6578" strokeLinejoin="round">
        <path d="M251 189l190-75 121 54-190 78Z" fill="#dae5ed" />
        <path d="M251 189l121 57v72l-121-58Z" fill="#9eb4c5" />
        <path d="M372 246l190-78v73l-190 77Z" fill="#59788d" />
        <path
          d="M372 250l190-77m-190 132 190-77m-96-17v62"
          stroke="#c9d9e3"
          strokeWidth="2"
        />
        <path d="M251 188V89l190-75v100Z" fill="#c4dfed" opacity=".65" />
        <ellipse cx="405" cy="180" rx="67" ry="27" fill="#7095aa" />
        <ellipse cx="405" cy="174" rx="67" ry="27" fill="#d9ebf3" />
        <ellipse cx="405" cy="174" rx="31" ry="12" fill="#506e84" />
        <path
          d="M392 104l-40 67q55 22 105 0l-40-67Z"
          fill="#39cffa33"
          stroke="#41a9d6"
          strokeDasharray="5 4"
        />
        <path d="M382 57h46v38h-46z" fill="#365769" />
        <path d="M390 95v12h30V95" fill="#68869b" />
        <path
          d="M251 89l190-75 121 54-190 77Z"
          fill="#d4e6ee"
          fillOpacity=".55"
          stroke="#648299"
          strokeWidth="8"
        />
        <path
          d="M251 89v100M441 14v100M562 68v100M372 145v101"
          stroke="#6b889b"
          strokeWidth="10"
        />
        <path d="M372 145l190-77v100l-190 78Z" fill="#9ecae02f" />
        <path d="M280 131l59 27v44l-59-27Z" fill="#2c516d" strokeWidth="5" />
        <path d="M288 145l42 19m-42-10 19 9" stroke="#82ddff" strokeWidth="3" />
        <path d="M520 56V17" strokeWidth="6" />
        <rect
          x="514"
          y="6"
          width="12"
          height="22"
          rx="2"
          fill={blocked ? "#e45847" : "#8bc34a"}
        />
      </g>
      <g fontSize="16" fill="currentColor" fontWeight="600">
        <text x="52" y="349">
          01 · Infeed
        </text>
        <text x="305" y="349">
          02 · Vision station
        </text>
        <text x="601" y="265">
          03 · {blocked ? "Blocked" : "Outfeed"}
        </text>
      </g>
    </svg>
  );
}
