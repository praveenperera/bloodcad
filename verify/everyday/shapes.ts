// simple closed bodies for the gauges, which stand in for the real things
import { moved, type Triangles } from "../ladder/mesh.ts";
import { shift, turn, type Move, type Vec } from "../ladder/vec.ts";

/** How many flat pieces go around a gauge */
const AROUND = 72;

/** Puts bodies into one mesh. They may overlap, as a gauge only has to know where there is material */
export function together(...meshes: Triangles[]): Triangles {
  const out = new Float64Array(meshes.reduce((sum, m) => sum + m.length, 0));
  meshes.reduce((at, m) => { out.set(m, at); return at + m.length; }, 0);
  return out;
}
export const at = (mesh: Triangles, x: number, y: number, z: number): Triangles => moved(mesh, shift(x, y, z));
export const turned = (mesh: Triangles, axis: Vec, degrees: number): Triangles => moved(mesh, turn(axis, degrees));
export const placed = (mesh: Triangles, move: Move): Triangles => moved(mesh, move);

export const block = (low: Vec, high: Vec): Triangles => prism([[low[0], low[1]], [high[0], low[1]], [high[0], high[1]], [low[0], high[1]]], low[2], high[2]);

/** A convex outline, counterclockwise, raised from `from` to `to` */
export function prism(outline: [number, number][], from: number, to: number): Triangles {
  const out: number[] = [], count = outline.length, p = (i: number, z: number) => [...outline[i % count], z];
  for (let i = 0; i < count; i++) {
    out.push(...p(i, from), ...p(i + 1, from), ...p(i + 1, to), ...p(i, from), ...p(i + 1, to), ...p(i, to));
    if (i > 0 && i < count - 1) out.push(...p(0, from), ...p(i + 1, from), ...p(i, from), ...p(0, to), ...p(i, to), ...p(i + 1, to));
  }
  return Float64Array.from(out);
}

/**
 * A closed outline of radius and height, turned around z. It runs up on the outside. The flat pieces lie around the true
 * surface, so that no gauge is smaller than it says
 */
export function lathe(outline: [radius: number, height: number][], around = AROUND): Triangles {
  const out: number[] = [], grow = 1 / Math.cos(Math.PI / around);
  const p = ([r, z]: [number, number], k: number) => { const a = (2 * Math.PI * (k % around)) / around; return [r * grow * Math.cos(a), r * grow * Math.sin(a), z]; };
  outline.forEach((low, i) => {
    const high = outline[(i + 1) % outline.length];
    for (let k = 0; k < around; k++) {
      if (low[0] > 0) out.push(...p(low, k), ...p(low, k + 1), ...p(high, k + 1));
      if (high[0] > 0) out.push(...p(low, k), ...p(high, k + 1), ...p(high, k));
    }
  });
  return Float64Array.from(out);
}
/** A round body that stands on z = 0 */
export const rod = (diameter: number, height: number, from = 0): Triangles => lathe([[0, from], [diameter / 2, from], [diameter / 2, from + height], [0, from + height]]);
export const tube = (outside: number, inside: number, height: number): Triangles => lathe([[inside / 2, 0], [outside / 2, 0], [outside / 2, height], [inside / 2, height]]);
export const ball = (diameter: number): Triangles => lathe(Array.from({ length: 25 }, (_, i) => { const a = -Math.PI / 2 + (Math.PI * i) / 24; return [i % 24 ? (diameter / 2) * Math.cos(a) : 0, (diameter / 2) * Math.sin(a)]; }), 48);
/** A hexagon with this size across its flats, which face x */
export const hexagon = (flats: number): [number, number][] => Array.from({ length: 6 }, (_, i) => { const a = ((i * 60 + 30) * Math.PI) / 180; return [(flats / Math.sqrt(3)) * Math.cos(a), (flats / Math.sqrt(3)) * Math.sin(a)]; });
/** A rectangle with round corners around the middle */
export const rounded = (x: number, y: number, radius: number): [number, number][] =>
  [[1, 1], [-1, 1], [-1, -1], [1, -1]].flatMap(([a, b], q) => Array.from({ length: 9 }, (_, i): [number, number] => { const t = ((q * 90 + i * 11.25) * Math.PI) / 180; return [a * (x / 2 - radius) + radius * Math.cos(t), b * (y / 2 - radius) + radius * Math.sin(t)]; }));
/** A convex outline raised from z = 0, with a round hole through its middle */
export function bored(outline: [number, number][], hole: number, thick: number): Triangles {
  const out: number[] = [], AROUND = 48;
  /** Where a ray from the middle leaves the outline */
  const edge = (a: number): [number, number] => {
    const [x, y] = [Math.cos(a), Math.sin(a)];
    let far = Infinity;
    outline.forEach(([ax, ay], i) => { const [bx, by] = outline[(i + 1) % outline.length], [dx, dy] = [bx - ax, by - ay], t = (ax * dy - ay * dx) / (x * dy - y * dx); if (t > 0) far = Math.min(far, t); });
    return [x * far, y * far];
  };
  // the corners of the outline get a ray of their own, so that none is cut off
  const rays = [...new Set([...Array.from({ length: AROUND }, (_, i) => (2 * Math.PI * i) / AROUND), ...outline.map(([x, y]) => (Math.atan2(y, x) + 2 * Math.PI) % (2 * Math.PI))].map((a) => Number(a.toFixed(6))))].sort((a, b) => a - b);
  rays.forEach((a, i) => {
    const b = rays[(i + 1) % rays.length], [p, q] = [edge(a), edge(b)], [r, s] = [a, b].map((t): [number, number] => [(hole / 2) * Math.cos(t), (hole / 2) * Math.sin(t)]);
    const quad = (one: number[], two: number[], three: number[], four: number[]) => out.push(...one, ...two, ...three, ...one, ...three, ...four);
    quad([...p, 0], [...q, 0], [...q, thick], [...p, thick]);
    quad([...s, 0], [...r, 0], [...r, thick], [...s, thick]);
    quad([...r, thick], [...p, thick], [...q, thick], [...s, thick]);
    quad([...p, 0], [...r, 0], [...s, 0], [...q, 0]);
  });
  return Float64Array.from(out);
}
