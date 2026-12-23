// areas and volumes worked out from the sizes alone, without a geometry kernel
const { PI, acos, cos, sqrt, tan } = Math;

/** Adds up thin slices of a function, taking each at its middle */
export function sum(from: number, to: number, slices: number, f: (x: number) => number): number {
  const step = (to - from) / slices;
  let total = 0;
  for (let i = 0; i < slices; i++) total += f(from + (i + 0.5) * step) * step;
  return total;
}
export const disk = (r: number) => PI * r * r;
export const hexagon = (acrossFlats: number) => (acrossFlats ** 2 * sqrt(3)) / 2;
/** A rectangle with rounded corners */
export const rounded = (x: number, y: number, r: number) => x * y - (4 - PI) * r * r;
/** A cone without its tip */
export const frustum = (a: number, b: number, h: number) => (PI * h * (a * a + a * b + b * b)) / 3;
/** What two circles with their middles `d` apart have in common */
export function lens(a: number, b: number, d: number): number {
  const x = (d * d + a * a - b * b) / (2 * d);
  return a * a * acos(x / a) - x * sqrt(a * a - x * x) + b * b * acos((d - x) / b) - (d - x) * sqrt(b * b - (d - x) ** 2);
}
/** The part of a circle beyond a straight cut `d` from its middle */
export const cap = (r: number, d: number) => r * r * acos(d / r) - d * sqrt(r * r - d * d);

/**
 * A spur gear with involute teeth. At radius r, a tooth is as wide as the involute says, and straight below the base circle.
 * `thinner` is taken off the width of each tooth at the pitch circle
 */
export const gearArea = (teeth: number, module: number, thinner: number): number => toothed(teeth, module, -thinner, 1.25, 1);
/** The opening of a ring gear. The spaces between its teeth have the shape of teeth, wider by `thinner` */
export const ringOpening = (teeth: number, module: number, thinner: number): number => toothed(teeth, module, thinner, 1, 1.25);

/** The angle in degrees that a gear tooth takes at radius r */
export function toothAngle(teeth: number, module: number, thinner: number, r: number): number {
  const pitch = (module * teeth) / 2, base = pitch * cos(PI / 9), involute = (r: number) => { const a = acos(Math.min(1, base / r)); return tan(a) - a; };
  return (2 * (PI / (2 * teeth) - thinner / (2 * pitch) + involute(pitch) - involute(r)) * 180) / PI;
}

function toothed(teeth: number, module: number, wider: number, below: number, above: number): number {
  const pitch = (module * teeth) / 2, base = pitch * cos(PI / 9), root = pitch - below * module, tip = pitch + above * module;
  const involute = (r: number) => { const a = acos(Math.min(1, base / r)); return tan(a) - a; };
  const half = (r: number) => PI / (2 * teeth) + wider / (2 * pitch) + involute(pitch) - involute(r);
  return disk(root) + teeth * sum(root, tip, 4000, (r) => 2 * r * half(r));
}
/** The area of all places that `inside` says yes to, by small squares between two corners */
export function areaOf(inside: (x: number, y: number) => boolean, [fromX, fromY]: readonly [number, number], [toX, toY]: readonly [number, number], step = 0.05): number {
  let count = 0;
  const across = Math.round((toX - fromX) / step), up = Math.round((toY - fromY) / step);
  for (let i = 0; i < across; i++) for (let j = 0; j < up; j++) if (inside(fromX + (i + 0.5) * step, fromY + (j + 0.5) * step)) count++;
  return count * step * step;
}
