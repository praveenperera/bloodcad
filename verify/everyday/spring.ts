// tells how much the plastic is strained when a part springs open around something that is too wide for it
import { boundsOf, surfacePoints, type Tree, type Triangles } from "../ladder/mesh.ts";
import { add, dot, length, place, scale, sub, unit, type Move, type Vec } from "../ladder/vec.ts";

/** How much plastic may be stretched for years, as a share of its length. PLA stays bent or cracks from about 2% on */
export const STRETCH = 0.01;
/** Layers come apart at half of that */
const LAYERED = 0.5;
/**
 * About how many cubes a part is cut into, and how wide they are at most, in mm. Against beams the fine one is off by up to a quarter.
 * The rough one takes a small part of the time and is off from the fine one by up to 30%
 */
const DETAIL = { rough: { cubes: 1000, widest: 5 }, fine: { cubes: 3000, widest: 2.5 } }, FINEST = 0.5;
export type Detail = keyof typeof DETAIL;
/** What is strained over less than this many mm³ does not count, such as a sharp inner corner */
const SPECK = 4;
/** How much a pulled piece of plastic gets thinner */
const POISSON = 0.35;
/** Places this close to the other body may come to rest on it, in mm. A place that has to go further than this to get out of it does not snap */
const REACH = 3;

const CORNERS: Vec[] = [0, 1, 2, 3, 4, 5, 6, 7].map((k) => [k & 1 ? 1 : -1, k & 2 ? 1 : -1, k & 4 ? 1 : -1]);
/** Each cube is looked at in so many places along each side, since a wall may fill only a part of it */
const FINE = 4;
const INSIDE: Vec[] = Array.from({ length: FINE ** 3 }, (_, k): Vec => [k % FINE, Math.floor(k / FINE) % FINE, Math.floor(k / FINE ** 2)].map((i) => (2 * i + 1) / FINE - 1) as unknown as Vec);
/** What is left of the stiffness where there is air, so that a cube with little in it still has an answer */
const AIR = 1e-5;

/** The strain at each of these places when a corner moves (the first 24) or the cube bends inside (the other 9), for a side of 2 */
const SLOPES = INSIDE.map((p): Float64Array[] => {
  const slope = [...CORNERS.map((c): Vec => [0, 1, 2].map((k) => (c[k] / 8) * (1 + p[(k + 1) % 3] * c[(k + 1) % 3]) * (1 + p[(k + 2) % 3] * c[(k + 2) % 3])) as unknown as Vec), ...[0, 1, 2].map((k): Vec => [0, 1, 2].map((j) => (j === k ? -2 * p[k] : 0)) as unknown as Vec)];
  const b = Array.from({ length: 6 }, () => new Float64Array(33));
  slope.forEach(([x, y, z], i) => { const c = 3 * i; b[0][c] = x; b[1][c + 1] = y; b[2][c + 2] = z; b[3][c] = y; b[3][c + 1] = x; b[4][c + 1] = z; b[4][c + 2] = y; b[5][c] = z; b[5][c + 2] = x; });
  return b;
});
/** The stress that belongs to a strain, for plastic of stiffness 1 */
const stressOf = (e: number[]): number[] => {
  const f = 1 / ((1 + POISSON) * (1 - 2 * POISSON));
  return [0, 1, 2].map((k) => f * ((1 - POISSON) * e[k] + POISSON * (e[(k + 1) % 3] + e[(k + 2) % 3]))).concat([3, 4, 5].map((k) => e[k] / (2 * (1 + POISSON))));
};
/** The stiffness that each place adds, 33 by 33 */
const PLACES = SLOPES.map((b) => {
  const out = new Float64Array(33 * 33);
  for (let j = 0; j < 33; j++) {
    const s = stressOf(b.map((r) => r[j]));
    for (let i = 0; i < 33; i++) { let sum = 0; for (let k = 0; k < 6; k++) sum += b[k][i] * s[k]; out[33 * i + j] = (8 * sum) / INSIDE.length; }
  }
  return out;
});
type Cube = { /** The numbers of its corners */ at: Int32Array; /** 24 by 24 */ stiff: Float64Array; /** How the inside bends with the corners, 9 by 33 */ inner: Float64Array; full: Float64Array; /** The strain of the inner bending on average, 6 by 9 */ mean: Float64Array[] };
/** How a cube resists that has plastic in some places only. The bending inside follows the corners, or thin walls would seem too stiff */
function cubeOf(full: Float64Array): Omit<Cube, "at"> {
  const k = new Float64Array(33 * 33);
  full.forEach((share, p) => { const w = share + AIR, from = PLACES[p]; for (let i = 0; i < k.length; i++) k[i] += w * from[i]; });
  // on average over the plastic that is there, the bending inside must not stretch it, or a cube that is half full gives wrong answers
  const whole = full.reduce((sum, share) => sum + share + AIR, 0), sums = Array.from({ length: 6 }, (_, e) => { const sum = new Float64Array(33); full.forEach((share, p) => { const row = SLOPES[p][e]; for (let j = 0; j < 33; j++) sum[j] += (share + AIR) * row[j]; }); return sum; });
  const mean = sums.map((row) => row.subarray(24).map((x) => x / whole)), pulls = Array.from({ length: 33 }, (_, j) => stressOf(sums.map((row) => row[j])));
  for (let m = 0; m < 9; m++) for (let j = 0; j < 33; j++) { let sum = 0; for (let e = 0; e < 6; e++) sum += mean[e][m] * pulls[j][e]; const cut = (8 * sum) / INSIDE.length; k[33 * (24 + m) + j] -= cut; if (j < 24) k[33 * j + 24 + m] -= cut; }
  const inner = new Float64Array(9 * 33);
  for (let i = 0; i < 9; i++) for (let j = 0; j < 33; j++) inner[33 * i + j] = k[33 * (24 + i) + j];
  for (let i = 0; i < 9; i++) {
    const d = inner[33 * i + 24 + i];
    for (let j = 0; j < 33; j++) inner[33 * i + j] /= d;
    for (let m = 0; m < 9; m++) if (m !== i) { const q = inner[33 * m + 24 + i]; for (let j = 0; j < 33; j++) inner[33 * m + j] -= q * inner[33 * i + j]; }
  }
  const stiff = new Float64Array(576);
  for (let i = 0; i < 24; i++) for (let j = 0; j < 24; j++) { let sum = k[33 * i + j]; for (let m = 0; m < 9; m++) sum -= k[33 * i + 24 + m] * inner[33 * m + j]; stiff[24 * i + j] = sum; }
  return { stiff, inner, full, mean };
}

export type Bent = { /** The strain as a share of what the plastic takes. Above 1 it may break or stay bent */ used: number; at: Vec; /** How far the furthest place gives way, in mm */ far: number; /** How hard it pushes, to compare two bodies */ force: number };

/** A place of the surface in its cube, which has to move by at least `need` mm along `way` */
type Touch = { at: Int32Array; share: number[]; way: Vec; need: number };

/** A few equations at once, by elimination */
function solved(rows: number[][], right: number[]): number[] {
  const m = rows.map((r, i) => [...r, right[i]]), n = m.length;
  for (let i = 0; i < n; i++) {
    let best = i;
    for (let k = i + 1; k < n; k++) if (Math.abs(m[k][i]) > Math.abs(m[best][i])) best = k;
    [m[i], m[best]] = [m[best], m[i]];
    for (let k = i + 1; k < n; k++) { const q = m[k][i] / m[i][i]; if (q) for (let j = i; j <= n; j++) m[k][j] -= q * m[i][j]; }
  }
  const out = new Array<number>(n).fill(0);
  for (let i = n - 1; i >= 0; i--) { let sum = m[i][n]; for (let j = i + 1; j < n; j++) sum -= m[i][j] * out[j]; out[i] = sum / m[i][i]; }
  return out;
}

/** Many equations at once, where each unknown only has to do with those shortly before it. They are split once (Cholesky) */
class Skyline {
  private readonly first: Int32Array;
  private readonly rows: Float64Array[] = [];
  private readonly rank: Int32Array;
  constructor(count: number, rank: Int32Array) { this.first = Int32Array.from({ length: count }, (_, i) => i - (i % 3)); this.rank = rank; }
  /** Says that three unknowns from `i` on have to do with one as early as `first` */
  reach(i: number, first: number): void { for (let a = 0; a < 3; a++) this.first[i + a] = Math.min(this.first[i + a], first); }
  open(hint: number): void { this.first.forEach((from, i) => { const row = new Float64Array(i - from + 1); row[i - from] = hint; this.rows.push(row); }); }
  add(i: number, j: number, x: number): void { if (j <= i) this.rows[i][j - this.first[i]] += x; }
  split(): void {
    const { rows, first } = this;
    for (let i = 0; i < rows.length; i++) {
      const own = rows[i], from = first[i];
      for (let j = from; j <= i; j++) {
        const other = rows[j], start = Math.max(from, first[j]), sum = own[j - from] - along(own, start - from, other, start - first[j], j - start);
        own[j - from] = j === i ? Math.sqrt(sum) : sum / other[j - first[j]];
      }
    }
  }
  /** The first half of solving, for a right side that is 0 at most places. What it gives is in the order of the rows */
  half(right: Map<number, number>): Half {
    const { rows, first, rank } = this, x = new Float64Array(rows.length);
    let from = x.length;
    for (const [i, value] of right) { const k = 3 * rank[(i / 3) | 0] + (i % 3); x[k] = value; from = Math.min(from, k); }
    for (let i = from; i < x.length; i++) { const start = Math.max(first[i], from), r = rows[i]; x[i] = (x[i] - along(r, start - first[i], x, start, i - start)) / r[i - first[i]]; }
    return { x, from };
  }
  /** The other half. It spoils what it is given */
  rest(x: Float64Array): Float64Array {
    const { rows, first, rank } = this, out = new Float64Array(x.length);
    for (let i = x.length - 1; i >= 0; i--) { const r = rows[i], f = first[i], v = x[i] /= r[i - f]; for (let k = 0; k < i - f; k++) x[f + k] -= r[k] * v; }
    for (let i = 0; i < x.length; i++) out[i] = x[3 * rank[(i / 3) | 0] + (i % 3)];
    return out;
  }
}
/** Half of an answer, which is 0 before `from` */
type Half = { x: Float64Array; from: number };
/** The sum of the products of two rows, from a place in each. Nearly all of the time goes in here, so it adds up four sums that need not wait for each other */
function along(a: Float64Array, i: number, b: Float64Array, j: number, count: number): number {
  let s = 0, t = 0, u = 0, v = 0, k = 0;
  for (; k + 3 < count; k += 4) { s += a[i + k] * b[j + k]; t += a[i + k + 1] * b[j + k + 1]; u += a[i + k + 2] * b[j + k + 2]; v += a[i + k + 3] * b[j + k + 3]; }
  for (; k < count; k++) s += a[i + k] * b[j + k];
  return s + t + u + v;
}

/** A part, cut into cubes that are as stiff as they are full */
export class Springy {
  private readonly nodes: Vec[] = [];
  private readonly cubes: Cube[] = [];
  private readonly byCell = new Map<number, number>();
  private readonly low: Vec;
  private readonly size: number;
  private readonly count: Vec;
  private readonly points: { point: Vec; out: Vec }[];
  private readonly up: Vec;

  /** `up` is the way in which its layers lie on each other */
  constructor(triangles: Triangles, tree: Tree, volume: number, up: Vec, detail: Detail) {
    this.up = up;
    const { cubes, widest } = DETAIL[detail];
    const { low, high } = boundsOf(triangles), size = this.size = Math.min(widest, Math.max(FINEST, Math.cbrt(volume / cubes)));
    // the cubes end where the part does, if they can
    this.count = high.map((h, k) => Math.max(1, Math.ceil((h - low[k]) / size - 0.02))) as unknown as Vec;
    this.low = low.map((l, k) => (l + high[k] - this.count[k] * size) / 2) as unknown as Vec;
    const [nx, ny, nz] = this.count, full = new Map<number, Float64Array>();
    for (let i = 0; i < nx * FINE; i++) for (let j = 0; j < ny * FINE; j++) {
      const x = this.low[0] + ((i + 0.503) / FINE) * size, y = this.low[1] + ((j + 0.497) / FINE) * size, z = this.low[2] - 1;
      for (const s of tree.stretches([x, y, z], [x, y, z + nz * size + 2])) if (s.depth > 0) {
        const [from, to] = [((s.from - 1) * FINE) / size, ((s.to - 1) * FINE) / size];
        for (let k = Math.max(0, Math.floor(from)); k < Math.min(nz * FINE, to); k++) {
          const key = this.cell(Math.floor(i / FINE), Math.floor(j / FINE), Math.floor(k / FINE));
          let own = full.get(key);
          if (!own) full.set(key, own = new Float64Array(FINE ** 3));
          own[((k % FINE) * FINE + (j % FINE)) * FINE + (i % FINE)] += Math.min(k + 1, to) - Math.max(k, from);
        }
      }
    }
    const ids = new Map<number, number>();
    const node = (i: number, j: number, k: number) => { const key = (k * (ny + 1) + j) * (nx + 1) + i; let id = ids.get(key); if (id === undefined) { id = this.nodes.length; ids.set(key, id); this.nodes.push(add(this.low, [i * size, j * size, k * size])); } return id; };
    let solid: Omit<Cube, "at"> | undefined;
    for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
      const own = full.get(this.cell(i, j, k));
      if (!own || own.reduce((a, b) => a + b, 0) < 0.02 * FINE ** 3) continue;
      const whole = own.every((x) => x > 0.999);
      this.byCell.set(this.cell(i, j, k), this.cubes.length);
      this.cubes.push({ at: Int32Array.from(CORNERS, ([a, b, c]) => node(i + (a > 0 ? 1 : 0), j + (b > 0 ? 1 : 0), k + (c > 0 ? 1 : 0))), ...(whole ? (solid ??= cubeOf(own)) : cubeOf(own)) });
    }
    this.points = [...surfacePoints(triangles, 6000)];
  }
  private cell(i: number, j: number, k: number): number { return (k * this.count[1] + j) * this.count[0] + i; }

  /** The cube at a place or next to it, and how much each of its corners counts there */
  private cubeAt(p: Vec): { cube: number; share: number[] } | undefined {
    const at = p.map((x, k) => (x - this.low[k]) / this.size);
    let best: { cube: number; share: number[]; off: number } | undefined;
    for (let n = 0; n < 27; n++) {
      const [i, j, k] = [Math.floor(at[0]) + (n % 3) - 1, Math.floor(at[1]) + (Math.floor(n / 3) % 3) - 1, Math.floor(at[2]) + Math.floor(n / 9) - 1];
      if (i < 0 || j < 0 || k < 0 || i >= this.count[0] || j >= this.count[1] || k >= this.count[2]) continue;
      const cube = this.byCell.get(this.cell(i, j, k));
      if (cube === undefined) continue;
      const local = [at[0] - i, at[1] - j, at[2] - k], inside = local.map((x) => Math.min(1, Math.max(0, x))), off = Math.hypot(...local.map((x, a) => x - inside[a]));
      if (!best || off < best.off) best = { cube, off, share: CORNERS.map((c) => c.reduce((m, side, a) => m * (side > 0 ? inside[a] : 1 - inside[a]), 1)) };
    }
    return best;
  }

  /**
   * Bends the part until it no longer overlaps bodies that stand still while the part is at a place. If it is on its way, `goes` is its
   * next small move. Then the plastic has to get out of the way to the side, since a wall right ahead is no catch
   */
  clear(move: Move, still: Tree[], goes?: Move): Bent {
    const turned = [...move.slice(0, 3), [0, 0, 0]] as unknown as Move, back = (v: Vec): Vec => [0, 1, 2].map((k) => v[0] * move[0][k] + v[1] * move[1][k] + v[2] * move[2][k]) as unknown as Vec;
    // each place of the surface that is in the other body has to leave it, and one that faces it must not get in
    const touch: Touch[] = [];
    for (const { point, out } of this.points) {
      const p = place(move, point), facing = place(turned, out);
      for (const tree of still) {
        let way = scale(facing, -1), need: number | undefined;
        if (tree.depth(p) > 0) {
          const by = goes && sub(place(goes, p), p), far = by ? length(by) : 0;
          for (const w of [way, ...SIDES]) { if (far > 1e-9 && Math.abs(dot(w, by!)) > 0.6 * far) continue; const s = tree.stretches(p, add(p, scale(w, REACH)))[0]; if (s && s.depth > 0 && s.to < REACH - 1e-6 && (need === undefined || s.to < need)) { need = s.to; way = w; } }
          if (need === undefined) return { used: Infinity, at: point, far: 0, force: Infinity };
        } else { const s = tree.stretches(p, add(p, scale(facing, REACH))).find((s) => s.depth > 0); if (s) need = -s.from; }
        const cube = need === undefined ? undefined : this.cubeAt(point);
        if (cube) touch.push({ at: this.cubes[cube.cube].at, share: cube.share, way: back(way), need: need! });
      }
    }
    // one place for each cube is enough, the one that has to give way most
    const most = new Map<Int32Array, Touch>();
    for (const t of touch) { const other = most.get(t.at); if (!other || t.need > other.need) most.set(t.at, t); }
    const places = [...most.values()], count = 3 * this.nodes.length, soft = 1 / (0.2 * this.size), halves = new Map<Touch, Half>(), moved = new Map<Touch, Map<Touch, number>>();
    let u: Float64Array = new Float64Array(count);
    const give = (t: Touch, v: Float64Array) => t.share.reduce((sum, s, k) => sum + s * (v[3 * t.at[k]] * t.way[0] + v[3 * t.at[k] + 1] * t.way[1] + v[3 * t.at[k] + 2] * t.way[2]), 0);
    let active = places.filter((t) => t.need > 0), pushes: number[] = [];
    if (active.length === 0) return { used: 0, at: this.nodes[0], far: 0, force: 0 };
    for (let round = 0; round < 30; round++) {
      for (const t of active) if (!halves.has(t)) { const right = new Map<number, number>(); t.share.forEach((s, k) => { for (let a = 0; a < 3; a++) right.set(3 * t.at[k] + a, s * t.way[a]); }); halves.set(t, this.stiffness().half(right)); moved.set(t, new Map()); }
      // each push moves all the other places too, and two halves tell how far
      const by = (t: Touch, other: Touch): number => {
        const known = moved.get(t)!.get(other);
        if (known !== undefined) return known;
        const a = halves.get(t)!, b = halves.get(other)!, from = Math.max(a.from, b.from), far = along(a.x, from, b.x, from, count - from);
        moved.get(t)!.set(other, far); moved.get(other)!.set(t, far);
        return far;
      };
      pushes = solved(active.map((t, i) => active.map((other, j) => by(t, other) + (i === j ? soft : 0))), active.map((t) => t.need));
      const all = new Float64Array(count);
      active.forEach((t, j) => { const { x, from } = halves.get(t)!, f = pushes[j]; for (let i = from; i < count; i++) all[i] += f * x[i]; });
      u = this.stiffness().rest(all);
      const now = places.filter((t) => t.need > give(t, u));
      if (now.length === active.length && now.every((t, i) => t === active[i])) break;
      active = now;
    }
    return { ...this.worst(u, active.flatMap((t) => [...t.at])), force: pushes.reduce((sum, f) => sum + f, 0) };
  }
  private ready?: Skyline;
  /** How the whole part resists. A hint of a spring holds it where it is, since nothing else does */
  private stiffness(): Skyline {
    if (this.ready) return this.ready;
    const { nodes, cubes, size } = this, long = this.count.indexOf(Math.max(...this.count)), order = nodes.map((_, i) => i).sort((a, b) => nodes[a][long] - nodes[b][long] || a - b), rank = new Int32Array(nodes.length);
    order.forEach((node, i) => { rank[node] = i; });
    const sky = new Skyline(3 * nodes.length, rank);
    for (const { at } of cubes) { const first = Math.min(...Array.from(at, (n) => rank[n])); for (const n of at) sky.reach(3 * rank[n], 3 * first); }
    sky.open(1e-7 * size);
    for (const { at, stiff } of cubes) for (let i = 0; i < 24; i++) for (let j = 0; j < 24; j++) sky.add(3 * rank[at[i / 3 | 0]] + (i % 3), 3 * rank[at[j / 3 | 0]] + (j % 3), (stiff[24 * i + j] * size) / 2);
    sky.split();
    return this.ready = sky;
  }

  /** The largest strain that more than a tiny bit of the plastic has. Right where something pushes it says nothing */
  private worst(u: Float64Array, pushed: number[]): Omit<Bent, "force"> {
    const { nodes, cubes, size, up } = this, skip = new Set(pushed), all = new Float64Array(33), found: { used: number; amount: number; cube: number }[] = [];
    let far = 0, whole = 0;
    const lean = [up[0] ** 2, up[1] ** 2, up[2] ** 2, up[0] * up[1], up[1] * up[2], up[0] * up[2]];
    cubes.forEach(({ at, inner, full, mean }, cube) => {
      for (let k = 0; k < 8; k++) for (let a = 0; a < 3; a++) all[3 * k + a] = u[3 * at[k] + a];
      for (let m = 0; m < 9; m++) { let sum = 0; for (let j = 0; j < 24; j++) sum -= inner[33 * m + j] * all[j]; all[24 + m] = sum; }
      const shift = mean.map((row) => row.reduce((sum, x, m) => sum + x * all[24 + m], 0));
      const near = at.some((n) => skip.has(n));
      full.forEach((amount, p) => {
        whole += amount;
        if (amount < 0.5 || near) return;
        const e = SLOPES[p].map((row, k) => { let sum = -shift[k]; for (let j = 0; j < 33; j++) sum += row[j] * all[j]; return (2 * sum) / size; });
        found.push({ used: Math.max(largest(e), Math.abs(e.reduce((sum, x, k) => sum + x * lean[k], 0)) / LAYERED) / STRETCH, amount, cube });
      });
    });
    for (let i = 0; i < u.length; i += 3) far = Math.max(far, Math.hypot(u[i], u[i + 1], u[i + 2]));
    found.sort((a, b) => b.used - a.used);
    let left = Math.min(whole * 0.0005, SPECK / (size / FINE) ** 3), k = 0;
    while (k < found.length - 1 && (left -= found[k].amount) > 0) k++;
    return found.length ? { used: found[k].used, at: nodes[cubes[found[k].cube].at[0]], far } : { used: 0, at: nodes[0], far };
  }
}
/** The largest stretch or squeeze in any direction, from the strains along x, y, z and between xy, yz, zx */
function largest([x, y, z, xy, yz, zx]: number[]): number {
  const [a, b, c] = [xy / 2, yz / 2, zx / 2], mean = (x + y + z) / 3, p = Math.sqrt(((x - mean) ** 2 + (y - mean) ** 2 + (z - mean) ** 2 + 2 * (a * a + b * b + c * c)) / 6);
  if (p < 1e-15) return Math.abs(mean);
  const [i, j, k] = [x, y, z].map((v) => (v - mean) / p), [d, e, f] = [a, b, c].map((v) => v / p);
  const turn = Math.acos(Math.min(1, Math.max(-1, (i * (j * k - e * e) - d * (d * k - e * f) + f * (d * e - j * f)) / 2))) / 3;
  return Math.max(Math.abs(mean + 2 * p * Math.cos(turn)), Math.abs(mean + 2 * p * Math.cos(turn + (2 * Math.PI) / 3)));
}
/** Straight and slanted ways to all sides */
const SIDES: Vec[] = [-1, 0, 1].flatMap((x) => [-1, 0, 1].flatMap((y) => [-1, 0, 1].map((z): Vec => [x, y, z]))).filter((v) => v.some((x) => x)).map(unit);
