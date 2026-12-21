/** Local illustration for the simulated camera capability. */
export function InspectionFrame({ rejected }: { rejected: boolean }) {
  const color = rejected ? "#ff9677" : "#61f0bd";
  return (
    <svg viewBox="0 0 800 360" aria-hidden="true">
      <defs>
        <pattern id="mesh" width="24" height="24" patternUnits="userSpaceOnUse">
          <path d="M0 24V0H24" stroke="#263a51" fill="none" />
        </pattern>
        <radialGradient id="steel">
          <stop stopColor="#586b80" />
          <stop offset=".62" stopColor="#c6cfda" />
          <stop offset="1" stopColor="#75869c" />
        </radialGradient>
      </defs>
      <rect width="800" height="360" fill="url(#mesh)" />
      <g transform="translate(400 180)">
        <circle r="136" fill="url(#steel)" stroke="#52657c" strokeWidth="8" />
        <circle r="123" stroke="#ecf1f8" fill="none" />
        <circle r="65" fill="#8296aa" stroke="#445569" strokeWidth="6" />
        <circle r="45" fill="#102033" stroke="#d4deea" strokeWidth="4" />
        {Array.from({ length: 8 }, (_, index) => (
          <circle
            key={index}
            transform={"rotate(" + index * 45 + ")"}
            cy="-94"
            r="16"
            fill="#142436"
            stroke="#d3dce6"
            strokeWidth="3"
          />
        ))}
        {rejected && (
          <path
            d="M75 -111L56 -92L70 -88L46 -61"
            fill="none"
            stroke="#411926"
            strokeWidth="6"
          />
        )}
        <path
          d="M-118 -156H-156V-118M118 -156H156V-118M-118 156H-156V118M118 156H156V118"
          fill="none"
          stroke={color}
          strokeWidth="3"
        />
        <path d="M-20 0H20M0 -20V20" stroke={color} />
      </g>
      <g fill={color} fontFamily="monospace" fontSize="16">
        <text x="32" y="40">
          CAM 01
        </text>
        <text x="32" y="333">
          ROTOR R4
        </text>
        {rejected ? (
          <>
            <rect
              x="438"
              y="58"
              width="50"
              height="68"
              fill="none"
              stroke={color}
              strokeWidth="2"
            />
            <path d="M488 58H600" stroke={color} />
            <text x="610" y="64">
              Surface defect
            </text>
          </>
        ) : (
          <text x="610" y="40">
            Profile OK
          </text>
        )}
      </g>
    </svg>
  );
}
