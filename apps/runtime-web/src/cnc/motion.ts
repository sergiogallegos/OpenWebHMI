export const tags = [
  "Xmm",
  "Ymm",
  "Zmm",
  "Rpm",
  "Block",
  "PhaseMs",
  "Parts",
] as const;
export type Frame = Record<(typeof tags)[number], number>;
export const blocks = [
  "Spin up",
  "Plunge",
  "Circular cut",
  "Retract",
  "Spin down",
];

export function sample(elapsed: number): Frame {
  const phase = Math.floor(elapsed % 20000);
  const angle = Math.max(0, Math.min(1, (phase - 4000) / 12000)) * 2 * Math.PI;
  return {
    PhaseMs: phase,
    Parts: Math.floor(elapsed / 20000),
    Xmm: 55 + 25 * Math.cos(angle),
    Ymm: 40 + 25 * Math.sin(angle),
    Zmm: 5 - Math.max(0, Math.min(2000, phase - 2000, 18000 - phase)) * 0.0035,
    Rpm: Math.min(phase, 20000 - phase, 2000) * 3,
    Block:
      phase < 2000
        ? 10
        : phase < 4000
          ? 20
          : phase < 16000
            ? 30
            : phase < 18000
              ? 40
              : 50,
  };
}

export function decode(values: Partial<Frame>, age: number): Frame | null {
  if (age > 2000 || tags.some((tag) => !Number.isFinite(values[tag])))
    return null;
  const frame = values as Frame;
  return [10, 20, 30, 40, 50].includes(frame.Block) &&
    frame.PhaseMs >= 0 &&
    frame.PhaseMs < 20000 &&
    frame.Xmm >= 0 &&
    frame.Xmm <= 110 &&
    frame.Ymm >= 0 &&
    frame.Ymm <= 80 &&
    frame.Zmm >= -2 &&
    frame.Zmm <= 5 &&
    frame.Rpm >= 0 &&
    frame.Rpm <= 6000 &&
    frame.Parts >= 0
    ? { ...frame }
    : null;
}
