// tells whether a mesh prints with a nozzle of 0.4 mm and without supports, whatever its shape
import { bedArea, boundsOf, surfacePoints, Tree, type Solid, type Triangles } from "../ladder/mesh.ts";
import { scale, type Vec } from "../ladder/vec.ts";

/** The distance between two columns that are looked at, in mm */
const CELL = 0.4;
/** The widest gap that plastic may span between two sides */
export const BRIDGE = 25;
/** The widest hole on its side that prints with a round top */
const ARCH = 12;
/** How far an underside may step out for each mm that it rises. That is 50° from upright */
const LEAN = Math.tan((50 * Math.PI) / 180);
/** Beside a bridge, plastic holds on to it this far. So there may be a hole in the bridge */
const BESIDE = 1.7;
/** A layer may stick out by one line more than that, since its outer line sticks to the one beside it */
const LINE = 0.4;
/** Two lines may stick out where that is no longer than this, in mm, since the outer one is held where it turns back. On a long ledge it hangs down */
const SHORT = 10;
/** This much of a wall is judged at a time, in mm of height, and layer by layer */
const RISE = 1, LAYER = 0.2;
/** The first layers rest on the bed even where an edge is rounded */
const FOOT = 0.45;

export type Air = { /** What hangs in the air, in mm² */ area: number; at?: Vec; /** Material that is counted twice or inside out, in mm */ doubled: number };

/** Looks for undersides that nothing holds: neither something close below, nor two sides that a bridge can reach */
export function airUnder(tree: Tree): Air {
  const { low, high } = boundsOf(tree.triangles), floor = low[2];
  // a small part of a cell to the side, so that no column runs along a wall
  const nx = Math.ceil((high[0] - low[0]) / CELL) + 1, ny = Math.ceil((high[1] - low[1]) / CELL) + 1;
  const x = (i: number) => low[0] + (i + 0.0371) * CELL, y = (j: number) => low[1] + (j + 0.0613) * CELL;
  const columns: Float64Array[] = new Array(nx * ny), NONE = new Float64Array(0);
  let doubled = 0;
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const found: number[] = [];
    for (const s of tree.stretches([x(i), y(j), floor - 1], [x(i), y(j), high[2] + 1])) {
      if (s.depth > 1 || s.depth < 0) doubled = Math.max(doubled, s.to - s.from);
      if (s.depth <= 0) continue;
      const [from, to] = [s.from - 1, s.to - 1];
      if (found.length && from - found[found.length - 1] < 1e-6) found[found.length - 1] = to; else found.push(from, to);
    }
    columns[j * nx + i] = found.length ? Float64Array.from(found) : NONE;
  }
  const solid = (i: number, j: number, from: number, to: number): boolean => {
    if (i < 0 || j < 0 || i >= nx || j >= ny) return false;
    const c = columns[j * nx + i];
    for (let k = 0; k < c.length; k += 2) if (c[k] <= from && c[k + 1] >= to) return true;
    return false;
  };
  /** Whether there is material at a height within `reach` mm of a column. The columns are too coarse to say no if there is some a little further */
  const near = (i: number, j: number, reach: number, z: number): boolean => {
    const most = Math.floor(reach / CELL) + 1;
    let maybe = false;
    for (let a = -most; a <= most; a++) for (let b = -most; b <= most; b++) if (solid(i + a, j + b, z, z)) { if (Math.sqrt(a * a + b * b) * CELL <= reach) return true; maybe = true; }
    if (!maybe) return false;
    for (let r = reach; r > 0; r -= 0.2) for (let k = 0; k < 16; k++) if (tree.depth([x(i) + r * Math.cos((k * Math.PI) / 8), y(j) + r * Math.sin((k * Math.PI) / 8), z + floor]) > 0) return true;
    return false;
  };
  /** Whether each layer below an underside reaches far enough to hold the next one with so many lines, down to the bed or for 1 mm */
  const held = (i: number, j: number, z: number, lines = 1): boolean => {
    for (let down = LAYER; down < RISE + LAYER / 2 && down < z + LAYER; down += LAYER) if (!near(i, j, LEAN * Math.min(down, z) + lines * LINE, Math.max(0.02, z - down))) return false;
    return true;
  };
  const bridged = (i: number, j: number, z: number): boolean => {
    /** How many mm it takes to a place that is held, through material or over anything */
    const side = (cos: number, sin: number, over: boolean): number => {
      for (let far = 1; far * CELL <= (over ? ARCH : BRIDGE); far++) {
        const [a, b] = [Math.round(i + far * cos), Math.round(j + far * sin)];
        if (!over && !solid(a, b, z + 0.1, z + 0.1)) return Infinity;
        if (solid(a, b, Math.max(0.02, z - RISE / 2), z + 0.1)) return far * CELL;
      }
      return Infinity;
    };
    /** Whether the underside goes down toward this side, as in an arch */
    const sinks = (cos: number, sin: number) => solid(Math.round(i + 2 * cos), Math.round(j + 2 * sin), z - 0.08, z + 0.1);
    for (let k = 0; k < 12; k++) {
      const [x, y] = [Math.cos((k * Math.PI) / 12), Math.sin((k * Math.PI) / 12)];
      if (side(x, y, false) + side(-x, -y, false) <= BRIDGE) return true;
      if ((sinks(x, y) || sinks(-x, -y)) && side(x, y, true) + side(-x, -y, true) <= ARCH) return true;
    }
    return false;
  };
  const loose: { i: number; j: number; z: number }[] = [], bridges = new Map<number, number[]>();
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const c = columns[j * nx + i];
    for (let k = 0; k < c.length; k += 2) {
      if (c[k] < FOOT || held(i, j, c[k])) continue;
      if (bridged(i, j, c[k])) bridges.set(j * nx + i, [...(bridges.get(j * nx + i) ?? []), c[k]]); else loose.push({ i, j, z: c[k] });
    }
  }
  const beside = ({ i, j, z }: { i: number; j: number; z: number }): boolean => {
    const reach = BESIDE / CELL, most = Math.floor(reach);
    for (let a = -most; a <= most; a++) for (let b = -most; b <= most; b++) if (a * a + b * b <= reach * reach && bridges.get((j + b) * nx + i + a)?.some((other) => Math.abs(other - z) < 0.1)) return true;
    return false;
  };
  // what hangs together is looked at as a whole, since it depends on its length whether it holds
  const open = new Map<number, typeof loose>();
  for (const it of loose) if (!beside(it)) { const key = it.j * nx + it.i; open.set(key, [...(open.get(key) ?? []), it]); }
  let cells = 0, place: Vec | undefined;
  for (const [key, own] of open) while (own.length) {
    const patch = [own.pop()!];
    if (!own.length) open.delete(key);
    for (const { i, j, z } of patch) for (let b = -1; b <= 1; b++) for (let a = -1; a <= 1; a++) {
      const there = open.get((j + b) * nx + i + a), next = there?.findIndex((other) => Math.abs(other.z - z) <= LAYER) ?? -1;
      if (next >= 0) patch.push(...there!.splice(next, 1));
    }
    const wide = (of: (it: { i: number; j: number }) => number) => patch.reduce((most, it) => Math.max(most, of(it)), -Infinity) - patch.reduce((least, it) => Math.min(least, of(it)), Infinity) + 1;
    if (Math.hypot(wide((it) => it.i), wide((it) => it.j)) * CELL <= SHORT && patch.every(({ i, j, z }) => held(i, j, z, 2))) continue;
    cells += patch.length;
    for (const it of patch) if (!place || it.z + floor < place[2]) place = [x(it.i), y(it.j), it.z + floor];
  }
  return { area: cells * CELL * CELL, at: place, doubled };
}

/** What a nozzle of 0.4 mm can do: two lines beside each other, two layers on top of each other, and a gap that stays open */
export const LINES = 0.8, LAYERS = 0.4, SLIT = 0.2;
export type Narrow = { /** In mm² */ area: number; least: number; at?: Vec };

/** The surface with less than `limit` between it and the other side. `lean` is the most that the two sides may lean */
function narrow(tree: Tree, points: Triangles, limit: (up: number) => number, flip: boolean): Narrow {
  let whole = 0;
  for (let i = 0; i < points.length; i += 9) {
    const u = [3, 4, 5].map((k) => points[i + k] - points[i + k - 3]), v = [6, 7, 8].map((k) => points[i + k] - points[i + k - 6]);
    whole += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
  }
  const count = Math.round(Math.min(40000, Math.max(4000, whole)));
  let found = 0, least = Infinity, place: Vec | undefined;
  for (const { point, out } of surfacePoints(points, count)) {
    const most = limit(Math.abs(out[2])), wide = tree.wall(point, flip ? scale(out, -1) : out, most, 25);
    if (wide === undefined || wide >= most - 0.02) continue;
    found++;
    if (wide < least) { least = wide; place = point; }
  }
  return { area: (found / count) * whole, least, at: place };
}
/** Walls that are too thin. A floor may be thinner than a wall */
export const thinWalls = (solid: Solid): Narrow => narrow(solid.tree, solid.triangles, (up) => (up > 0.7 ? LAYERS : LINES), false);
/** Gaps so narrow that both sides stick together. What counts is the air, so the mesh is turned inside out */
export function slits(triangles: Triangles): Narrow {
  const back = new Float64Array(triangles.length);
  for (let i = 0; i < triangles.length; i += 9) { back.set(triangles.subarray(i, i + 3), i); back.set(triangles.subarray(i + 6, i + 9), i + 3); back.set(triangles.subarray(i + 3, i + 6), i + 6); }
  return narrow(new Tree(back), triangles, () => SLIT, true);
}
export { bedArea };
