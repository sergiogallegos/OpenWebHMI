import type { Frame } from "./motion";

interface MillProps {
  frame: Frame;
  radius: number;
  top: boolean;
  dry: boolean;
  coolant: boolean;
  reverse: boolean;
}

export function Mill({ frame, radius, top, dry, coolant, reverse }: MillProps) {
  const a = top ? 4 : 3.3,
    b = top ? 0 : 1.5,
    c = top ? 1 : 0.58;
  const x = frame.Xmm - 55,
    y = frame.Ymm - 40;
  const u = 260 + x * a - y * b,
    v = (top ? 180 : 204) - (x * b + y * a) * c;
  const tip = v - (top ? 0 : frame.Zmm * 3.3);
  const progress = Math.min(100, Math.max(0, (frame.PhaseMs - 4000) / 120));
  const plane =
    "matrix(" + [a, -b * c, -b, -a * c, 260, top ? 180 : 204].join(" ") + ")";
  return (
    <svg
      viewBox="0 0 520 360"
      className="mill"
      aria-label="Projected tool position and cycle trace"
      role="img"
    >
      <defs>
        <clipPath id="flutes">
          <rect x="-11" y="-42" width="22" height="42" rx="4" />
        </clipPath>
        {Object.entries({
          steel: [
            "#384755",
            "#93a7b7",
            "#fafcff",
            "#90a5b7",
            "#516373",
            "#26323f",
            "#95a7b4",
            "#374654",
          ],
          brass: ["#99530b", "#ffda74", "#fff5b5", "#bd7409", "#f5b940"],
          face: ["#9cabb6", "#f7fafc", "#afbdc8", "#e2e9ee"],
          bed: ["#798894", "#c8d0d7", "#778795"],
        }).map(([id, colors]) => (
          <linearGradient
            key={id}
            id={id}
            x2="100%"
            y2={id === "face" ? "65%" : "0%"}
          >
            {colors.map((color, index) => (
              <stop
                key={index}
                offset={index / (colors.length - 1)}
                stopColor={color}
              />
            ))}
          </linearGradient>
        ))}
        <pattern
          id="slots"
          width="200"
          height="22"
          patternUnits="userSpaceOnUse"
        >
          <rect width="200" height="22" fill="url(#bed)" />
          <rect width="200" height="3" fill="#404d59" />
          <path d="M0 3.2H200" stroke="#fafcff" strokeWidth=".4" />
        </pattern>
        <pattern id="grain" width="2" height=".8" patternUnits="userSpaceOnUse">
          <path d="M0 0H2" stroke="white" opacity=".2" strokeWidth=".22" />
        </pattern>
      </defs>
      <g transform={plane}>
        <rect x="-280" y="-280" width="560" height="560" fill="url(#slots)" />
        {!top && (
          <>
            <path d="M-55 -40h110l-3.7 -8.2H-58.7Z" fill="#556b7e" />
            <path d="M-55 -40v80l-3.7 -8.2v-80Z" fill="#394958" />
          </>
        )}
        <rect
          x="-55"
          y="-40"
          width="110"
          height="80"
          rx="1"
          fill="url(#face)"
          stroke="#ecf6ff"
          strokeWidth=".45"
        />
        <rect x="-55" y="-40" width="110" height="80" fill="url(#grain)" />
        {[-46, 46].flatMap((i) =>
          [-31, 31].map((j) => (
            <g key={i + ":" + j} transform={"translate(" + i + " " + j + ")"}>
              <circle r="4" fill="#1a2733" stroke="white" strokeWidth=".3" />
              <circle r="3.2" fill="url(#steel)" />
              <path d="M-2 0l1 -1.7h2l1 1.7 -1 1.7h-2Z" fill="#192432" />
            </g>
          )),
        )}
        <path
          d="M-35 0H35 M0 -30V30"
          stroke="#445a69"
          strokeWidth=".28"
          strokeDasharray="3 1 .5 1"
        />
        <circle
          r={radius}
          fill="none"
          stroke="#344958"
          strokeDasharray="1 1"
          strokeWidth=".65"
        />
        {progress > 0 && (
          <g fill="none" strokeDasharray={progress + " 100"}>
            {!dry && (
              <circle
                r={radius}
                pathLength="100"
                stroke="#314655"
                strokeWidth="6"
                strokeLinecap="round"
              />
            )}
            <circle
              r={radius}
              pathLength="100"
              stroke={dry ? "#8a3e00" : "#6de7ff"}
              strokeWidth="1.25"
            />
          </g>
        )}
        <ellipse cx={x} cy={y} rx="8" ry="7" opacity=".22" />
      </g>
      <g transform={"translate(" + u + " " + tip + ")"}>
        {top ? (
          <>
            <circle r="12" fill="url(#brass)" stroke="#35240b" />
            <path d="M-18 0H18M0 -18V18" stroke="#183341" />
          </>
        ) : (
          <>
            <rect
              x="-11"
              y="-65"
              width="22"
              height="65"
              rx="4"
              fill="url(#brass)"
            />
            <g clipPath="url(#flutes)">
              <g
                className="rotation"
                style={{
                  animationDuration: 1800 / Math.max(500, frame.Rpm) + "s",
                  animationPlayState: frame.Rpm ? "running" : "paused",
                  animationDirection: reverse ? "reverse" : "normal",
                }}
              >
                {[-1, 0, 1, 2, 3, 4].map((i) => (
                  <path
                    key={i}
                    d={"M-11 " + (-i * 13 - 2) + "q19 -7 22 -16v8q-5 8 -22 12Z"}
                    fill="#683c0b"
                    stroke="#ffe39a"
                  />
                ))}
              </g>
            </g>
            <path
              d="M-27 -85h54v33l-8 11q-19 7 -38 0l-8 -11Z"
              fill="url(#steel)"
              stroke="#1c2933"
            />
            <path
              d="M-38 -450h76v365l-10 14q-28 9 -56 0l-10 -14Z"
              fill="url(#steel)"
              stroke="#1d2f3f"
            />
            {[86, 94, 102, 124, 130].map((i) => (
              <path
                key={i}
                d={"M-38 -" + i + "q38 11 76 0"}
                stroke="#142331"
                strokeWidth="4"
                fill="none"
              />
            ))}
            <path
              d="M-26 -57q26 8 52 0"
              stroke="#121e29"
              strokeWidth="7"
              fill="none"
            />
            {coolant && (
              <path
                d="M-44 -75L-10 2M44 -75L10 2"
                stroke="#50ccff"
                strokeWidth="4"
                opacity=".85"
              />
            )}
          </>
        )}
      </g>
      <g transform="translate(40 309)" fontSize="12" fontWeight="700">
        <rect
          x="-33"
          y="-58"
          width="86"
          height="71"
          rx="4"
          fill="#f8fafc"
          opacity=".94"
        />
        <path d="M0 0l32 -8" stroke="#a01e26" />
        <text x="35" y="-5" fill="#a01e26">
          X
        </text>
        <path d="M0 0l-17 -22" stroke="#00653a" />
        <text x="-25" y="-24" fill="#00653a">
          Y
        </text>
        {!top && (
          <>
            <path d="M0 0v-40" stroke="#004e98" />
            <text x="-4" y="-43" fill="#004e98">
              Z
            </text>
          </>
        )}
      </g>
    </svg>
  );
}
