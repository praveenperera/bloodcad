// what the harness measures and how close two measurements must be

type Numeric = "Volume" | "Area" | "Length" | "Distance" | "Angle";
/** The same kinds as `Measured` in cases/record.blood */
export type Measured =
  | { kind: Numeric; value: number }
  | { kind: "Bounds" | "Point"; value: number[] }
  | { kind: "Count"; value: number }
  | { kind: "Flag"; value: boolean }
  | { kind: "Text"; value: string };
export type Kind = Measured["kind"];

const numeric = (kind: Numeric) => (value: number): Measured => ({ kind, value });
export const volume = numeric("Volume"), area = numeric("Area"), length = numeric("Length");
export const distance = numeric("Distance"), angle = numeric("Angle");
export const bounds = (value: number[]): Measured => ({ kind: "Bounds", value });
export const point = (value: number[]): Measured => ({ kind: "Point", value });
export const count = (value: number): Measured => ({ kind: "Count", value });
export const flag = (value: boolean): Measured => ({ kind: "Flag", value });
export const text = (value: string): Measured => ({ kind: "Text", value });

/** Millimeters or degrees, plus a share of the expected value. Counts, flags and texts must be equal */
export const TOLERANCE = {
  Volume: { fixed: 1e-6, share: 1e-6 },
  Area: { fixed: 1e-6, share: 1e-6 },
  Length: { fixed: 1e-6, share: 1e-6 },
  Distance: { fixed: 1e-6, share: 1e-6 },
  Angle: { fixed: 1e-6, share: 0 },
  Bounds: { fixed: 1e-5, share: 0 },
  Point: { fixed: 1e-5, share: 0 },
} as const;
export type Loose = Partial<Record<keyof typeof TOLERANCE, number>>;

const show = (m: Measured) => Array.isArray(m.value) ? `(${m.value.join(", ")})` : String(m.value);

/** Explains why two measurements differ, or returns undefined when they agree. `loose` widens the fixed part */
export function difference(got: Measured, want: Measured, loose: Loose = {}): string | undefined {
  if (got.kind !== want.kind) return `is a ${got.kind}, expected a ${want.kind}`;
  const wrong = `is ${show(got)}, expected ${show(want)}`;
  if (!(want.kind in TOLERANCE)) return got.value === want.value ? undefined : wrong;
  const kind = want.kind as keyof typeof TOLERANCE;
  const a = [got.value].flat() as number[], b = [want.value].flat() as number[];
  if (a.length !== b.length) return wrong;
  const allowed = (x: number) => Math.max(loose[kind] ?? 0, TOLERANCE[kind].fixed + TOLERANCE[kind].share * Math.abs(x));
  // the comparison is written so that NaN fails it
  return a.every((x, i) => Math.abs(x - b[i]!) <= allowed(b[i]!)) ? undefined : `${wrong}, which is outside the tolerance`;
}

export type Facts = Record<string, Measured>;
