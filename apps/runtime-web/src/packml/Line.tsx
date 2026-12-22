import { stations, type Frame } from "./model";

interface ToolProps {
  index: number;
  stroke: number;
  active: boolean;
}
function Tool({ index, stroke, active }: ToolProps) {
  return (
    <g
      transform={`translate(${160 + index * 275} 0)`}
      className={active ? "pc-current" : ""}
    >
      <rect
        className="pc-shade"
        x="-128"
        y="6"
        width="256"
        height="230"
        rx="10"
      />
      <text y="33" textAnchor="middle" className="pc-label">
        {String(index + 1).padStart(2, "0")} {stations[index]}
      </text>
      <path fill="#cad5df" d="M-74 208V70h12v138m124 0V70h12v138" />
      <rect x="-87" y="58" width="174" height="17" rx="3" fill="#acbdca" />
      <path d="M-78 66h8m140 0h8M-62 106h124" stroke="#718396" />
      <path
        d="M-5 86H5v70H-5Z"
        fill="#e8eff3"
        transform={`translate(0 ${stroke})`}
      />
      <rect x="-23" y="50" width="46" height="67" rx="4" fill="#f5f8fb" />
      <path className="pc-head" d="M-23 52h46v8h-46zM-23 108h46v8h-46z" />
      <path d="M-12 66v36M12 66v36" stroke="#afbbc7" />
      <circle cx="0" cy="85" r="5" className="pc-head" />
      <g transform={`translate(0 ${stroke})`} fill="#dbe5ed">
        {index === 0 && (
          <>
            <path d="M-43 133h86v7h-86zM-28 140v7h-6l-3 5h18l-3-5h-6M28 140v7h6l3 5H19l3-5h6" />
            <path d="M-5 141h10v15H-5Z" fill="white" />
          </>
        )}
        {index === 1 && <path d="M-36 131H36V139H26V156H-26V139H-36Z" />}
        {index === 2 && (
          <>
            <path d="M-31 132h62v8h-62zM-28 140v15h5v-15m46 0v15h5v-15" />
            <rect
              x="-18"
              y="141"
              width="36"
              height="15"
              rx="2"
              fill="#9bbdd5"
            />
          </>
        )}
        {index === 3 && <path d="M-47 133h94v12H-47ZM-44 145h88v8h-88z" />}
        {index === 4 && <path d="M-28 134h56v8h-56zM-18 142h36v13h-36z" />}
      </g>
      {index === 0 && (
        <g transform="translate(-120 164)">
          <path d="M0 31V-6m44 0v37" />
          {[0, 1, 2, 3, 4].map((i) => (
            <rect
              key={i}
              x="3"
              y={i * 6}
              width="38"
              height="5"
              fill="#e6c397"
            />
          ))}
        </g>
      )}
      {index === 1 && (
        <path d="M-53 165v31h12v-31Zm94 0v31h12v-31Z" fill="#b5c3d0" />
      )}
      {index === 2 && (
        <path
          d="M87 123h23v72H87Zm0 18h23m-23 18h23m-23 18h23"
          fill="#c9dceb"
        />
      )}
      {index === 3 && (
        <g transform="translate(85 128) rotate(30)">
          <path
            d="M0 25l-9 36m28-36 9 36"
            stroke="#588cb7"
            strokeDasharray="4 4"
          />
          <rect width="19" height="20" rx="3" fill="#d5e3ef" />
          <path d="M3 20h13v6H3Z" fill="#35465b" />
        </g>
      )}
      {index === 4 && (
        <path d="M89 155h15v-9l16 16-16 16v-9H89Z" fill="#aec2d1" />
      )}
    </g>
  );
}

export function Line({ frame }: { frame: Frame }) {
  const stroke = Math.min(frame.phase, 200 - frame.phase);
  const x = 160 + (frame.track * 275) / 560;
  const flat =
    frame.station === 1 || (frame.station === 2 && frame.phase < 100);
  return (
    <div className="pc-line-scroll">
      <svg
        className="pc-line"
        viewBox="0 0 1420 268"
        role="img"
        aria-label={`Carrier at ${frame.track} millimetres. ${stations[frame.station - 1] ?? "Home"}. Stroke ${stroke} percent.`}
        stroke="#536778"
        strokeWidth="1.8"
        strokeLinejoin="round"
        strokeLinecap="round"
        fill="none"
      >
        {stations.map((name, index) => (
          <Tool
            key={name}
            index={index}
            active={frame.station === index + 1}
            stroke={frame.station === index + 1 ? stroke * 0.08 : 0}
          />
        ))}
        <path
          fill="#a8bac8"
          d="M53 230h24v23H53zm436 0h24v23h-24zm416 0h24v23h-24zm436 0h24v23h-24z"
        />
        <rect x="23" y="205" width="1374" height="33" rx="16" fill="#e0e7ed" />
        {Array.from({ length: 43 }, (_, i) => (
          <g key={i}>
            <circle cx={40 + i * 31.9} cy="221.5" r="10.5" fill="#fff" />
            <circle
              cx={40 + i * 31.9}
              cy="221.5"
              r="3"
              fill="#879cae"
              stroke="none"
            />
          </g>
        ))}
        {frame.station > 0 && (
          <g transform={`translate(${x} 196)`}>
            <rect x="-54" y="0" width="108" height="12" rx="3" fill="#26638c" />
            {flat ? (
              <path d="M-39 0h78v-6h-78z" fill="#edc898" />
            ) : (
              <g stroke="#866235">
                <path d="M-34 0H34V-31H-34Z" fill="#e5b574" />
                <path d="M20 0h14v-31H20z" fill="#c59253" />
                {frame.station < 4 ||
                (frame.station === 4 && frame.phase < 100) ? (
                  <path
                    d="M-34 -31l-12 -8H-5l10 8m15 0 7-8h14l-7 8"
                    fill="#edc898"
                  />
                ) : (
                  frame.inspection === 1 && (
                    <path d="M-12 -31h13v12h-13Z" fill="#fff0c4" />
                  )
                )}
                <path d="M-26 -8h17" strokeWidth="3" />
              </g>
            )}
          </g>
        )}
      </svg>
    </div>
  );
}
