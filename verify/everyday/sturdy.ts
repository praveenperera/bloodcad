// tells whether a part stands and whether it carries, from its shape alone
import { boundsOf, surfacePoints, type Tree, type Triangles } from "../ladder/mesh.ts";
import { add, scale, sub, type Vec } from "../ladder/vec.ts";

/** By how many degrees something may be tilted before it falls over. Below 0 it falls by itself */
export function tipOf(triangles: Triangles, middle: Vec): number {
  const floor = boundsOf(triangles).low[2], feet: [number, number][] = [];
  for (let i = 0; i < triangles.length; i += 3) if (triangles[i + 2] < floor + 0.1) feet.push([triangles[i], triangles[i + 1]]);
  const hull = hullOf(feet);
  if (hull.length < 3) return 0;
  const room = Math.min(...hull.map(([ax, ay], i) => { const [bx, by] = hull[(i + 1) % hull.length]; return ((bx - ax) * (middle[1] - ay) - (by - ay) * (middle[0] - ax)) / Math.hypot(bx - ax, by - ay); }));
  return (Math.atan2(room, middle[2] - floor) * 180) / Math.PI;
}

function hullOf(points: [number, number][]): [number, number][] {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const half = (list: [number, number][]) => {
    const out: [number, number][] = [];
    for (const p of list) {
      while (out.length > 1) { const [a, b] = out.slice(-2); if ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 1e-9) break; out.pop(); }
      out.push(p);
    }
    return out.slice(0, -1);
  };
  return [...half(sorted), ...half(sorted.reverse())];
}

/** The most that plastic takes for years, in N/mm², with a normal amount of infill. Between layers it takes less */
export const ALONG = 12, ACROSS = 6;

/**
 * How much of its strength a weight uses, at the weakest of all straight cuts between the weight and the place where the part is
 * held. Above 1 it may break. What sits in a hole of a `fixed` body cannot bend there. `up` is the way in which the layers lie on each other, and the weight pulls toward -z
 */
export function strainOf(tree: Tree, load: Vec, hold: Vec, fixed: Tree[], newtons: number, up: Vec): { used: number; at: Vec } {
  const { low, high } = boundsOf(tree.triangles), STEP = 0.5;
  let worst = { used: 0, at: hold };
  for (const axis of [0, 1, 2]) {
    const [from, to] = [Math.min(load[axis], hold[axis]), Math.max(load[axis], hold[axis])];
    const [u, v] = axis === 2 ? [0, 1] : [1 - axis, 2];
    for (let at = Math.max(from, low[axis]) + 0.51; at < Math.min(to, high[axis]) - 0.5; at += 1.5) {
      // small columns of the cut, each with its place and its size
      const columns: { u: number; from: number; to: number }[] = [];
      for (let q = low[u] + STEP / 2 + 0.013; q < high[u]; q += STEP) {
        const a: Vec = [0, 0, 0], b: Vec = [0, 0, 0];
        a[axis] = b[axis] = at; a[u] = b[u] = q; a[v] = low[v] - 1; b[v] = high[v] + 1;
        for (const s of tree.stretches(a, b)) if (s.depth > 0) columns.push({ u: q, from: low[v] - 1 + s.from, to: low[v] - 1 + s.to });
      }
      const area = columns.reduce((sum, c) => sum + (c.to - c.from) * STEP, 0);
      if (area < 0.1) continue;
      const mu = columns.reduce((sum, c) => sum + c.u * (c.to - c.from) * STEP, 0) / area, mv = columns.reduce((sum, c) => sum + ((c.to ** 2 - c.from ** 2) / 2) * STEP, 0) / area;
      const middle: Vec = [0, 0, 0];
      middle[axis] = at; middle[u] = mu; middle[v] = mv;
      if (enclosed(middle, axis, [u, v], columns.length * STEP, fixed)) continue;
      // in an upright cut the weight bends around the level line, in a level one around the line across its arm
      const arm: Vec = sub(load, [0, 0, 0]), way = axis === 2 ? [arm[u] - mu, arm[v] - mv] : [0, 1], lever = axis === 2 ? Math.hypot(way[0], way[1]) : Math.abs(load[axis] - at);
      const [cu, cv] = axis === 2 && lever > 1e-6 ? [way[0] / lever, way[1] / lever] : axis === 2 ? [1, 0] : [0, 1];
      let bend = 0, far = 0;
      for (const c of columns) {
        const p = (c.from - mv) * cv + (c.u - mu) * cu, q = (c.to - mv) * cv + (c.u - mu) * cu, long = (c.to - c.from) * STEP;
        // the square of the distance, averaged along the column
        bend += (long * (p * p + p * q + q * q)) / 3 + (long * STEP * STEP * cu * cu) / 12;
        far = Math.max(far, Math.abs(p), Math.abs(q));
      }
      const pull = (newtons * lever * far) / bend + newtons / area, limit = Math.abs(up[axis]) > 0.7 ? ACROSS : ALONG;
      if (pull / limit > worst.used) worst = { used: pull / limit, at: middle };
    }
  }
  return worst;
}

/** Whether other bodies are close on all four sides of a cut, so that it lies in a hole */
const enclosed = (middle: Vec, axis: number, sides: number[], wide: number, fixed: Tree[]): boolean => sides.every((side) => [1, -1].every((sign) => {
  const end: Vec = [...middle];
  end[side] += sign * (wide + 1);
  return fixed.some((tree) => tree.stretches(middle, end).some((s) => s.depth > 0));
}));

/** The middle of the places where a surface comes within `near` mm of other bodies */
export function touchOf(triangles: Triangles, others: Tree[], near: number): Vec | undefined {
  let sum: Vec = [0, 0, 0], count = 0;
  for (const { point, out } of surfacePoints(triangles, 20000)) if (others.some((tree) => tree.depth(add(point, scale(out, near))) > 0)) { sum = add(sum, point); count++; }
  return count ? scale(sum, 1 / count) : undefined;
}
