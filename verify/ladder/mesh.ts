// reads triangle meshes and measures them, with nothing but the triangles to go by
import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { apply, parse3mf } from "../threemf.ts";
import { add, cross, dot, length, place, scale, sub, unit, type Move, type Vec } from "./vec.ts";

/** Nine numbers per triangle, counterclockwise seen from outside */
export type Triangles = Float64Array;

/** How far from the origin a corner may be, in mm. All parts are smaller than 256 mm, so this file has another unit or is broken */
const FARTHEST = 1000;
/** The most triangles that a mesh may have, so that no file can take the memory of the machine */
const MOST_TRIANGLES = 3_000_000;

/** Reads a binary or text STL file, or a 3MF file with all that it puts on the bed as one mesh */
export function readMesh(path: string): Triangles {
  const data = readFileSync(path);
  return isZip(data) ? merged(objectsOf(data, path).map((o) => o.triangles)) : stlOf(data, path);
}

/**
 * Reads the pieces with these names from a 3MF file. A piece is an object or a group, and its inner names do not matter.
 * Anything else on the bed is refused, as no fact would look at it
 */
export function read3mf(path: string, pieces: string[]): Map<string, Triangles> {
  const objects = objectsOf(readFileSync(path), path), found = Map.groupBy(objects, (o) => o.names.findLast((name) => pieces.includes(name)));
  const told = (some: typeof objects) => [...new Set(some.map((o) => o.names.map((name) => `"${name}"`).join(" with ") || "one without a name"))].join(", ");
  const pick = new Map(pieces.map((piece) => {
    const own = found.get(piece);
    if (!own) throw new Error(`${basename(path)} has no object "${piece}", only ${told(objects)}`);
    return [piece, merged(own.map((o) => o.triangles))];
  }));
  const strange = found.get(undefined);
  if (strange) throw new Error(`${basename(path)} has more than the pieces that were asked for: ${told(strange)}`);
  return pick;
}

const isZip = (data: Buffer) => data.length > 4 && data.readUInt32LE(0) === 0x04034b50;
const merged = (meshes: Triangles[]): Triangles => {
  const out = new Float64Array(meshes.reduce((sum, m) => sum + m.length, 0));
  meshes.reduce((at, m) => { out.set(m, at); return at + m.length; }, 0);
  return out;
};
const UNITS: Record<string, number> = { micron: 0.001, millimeter: 1, centimeter: 10, inch: 25.4, foot: 304.8, meter: 1000 };

/** Every mesh on the bed, with its own name and those of the groups around it, the outermost first */
function objectsOf(data: Buffer, path: string): { names: string[]; triangles: Triangles }[] {
  const file = parse3mf(data, path, true), size = UNITS[file.unit ?? "millimeter"];
  if (!size) throw new Error(`${path} has the unknown unit "${file.unit}"`);
  const out: { names: string[]; triangles: Triangles }[] = [];
  let count = 0;
  /** `moves` holds the transforms to apply, the innermost first */
  const add = (id: string, moves: number[][], groups: string[], inside: string[]) => {
    const object = file.objects.get(id);
    if (!object) throw new Error(`${path} has no object ${id}`);
    if (inside.includes(id)) throw new Error(`${path}: object ${id} contains itself`);
    const names = object.name ? [...groups, object.name] : groups;
    for (const c of object.components) add(c.id, [c.transform, ...moves], names, [...inside, id]);
    const { mesh } = object;
    if (!mesh || mesh.triangles.length === 0) return;
    if ((count += mesh.triangles.length) > MOST_TRIANGLES) throw new Error(`${path} has more than ${MOST_TRIANGLES} triangles`);
    const points = mesh.points.map((p) => moves.reduce<Vec>((q, move) => apply(move, q), p).map((x) => Math.fround(x * size) + 0));
    // a mirror turns every triangle inside out
    const mirrored = moves.filter(([a, b, c, d, e, f, g, h, i]) => a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g) < 0).length % 2 === 1;
    const triangles = Float64Array.from(mesh.triangles.flatMap((t) => (mirrored ? [t[0], t[2], t[1]] : t).flatMap((v) => points[v] ?? [NaN, NaN, NaN])));
    out.push({ names, triangles: finite(triangles, path) });
  };
  for (const item of file.items) add(item.id, [item.transform], [], []);
  if (out.length === 0) throw new Error(`${path} puts nothing on the bed`);
  return out;
}

/** Reads a binary or text STL file */
export const readStl = (path: string): Triangles => stlOf(readFileSync(path), path);

function stlOf(data: Buffer, path: string): Triangles {
  const count = data.length >= 84 ? data.readUInt32LE(80) : -1;
  if (data.length > 84 + MOST_TRIANGLES * 50 * 8) throw new Error(`${path} is too large`);
  if (data.length === 84 + count * 50 && count > MOST_TRIANGLES) throw new Error(`${path} has more than ${MOST_TRIANGLES} triangles`);
  if (data.length === 84 + count * 50) {
    const out = new Float64Array(count * 9);
    for (let i = 0; i < count; i++) for (let j = 0; j < 9; j++) out[i * 9 + j] = data.readFloatLE(96 + i * 50 + j * 4) + 0;
    return finite(out, path);
  }
  const text = data.toString("utf8");
  if (!/^\s*solid\b/.test(text)) throw new Error(`${path} is not an STL or 3MF file`);
  const numbers = [...text.matchAll(/\bvertex\s+(\S+)\s+(\S+)\s+(\S+)/g)].flatMap((m) => [m[1], m[2], m[3]].map((n) => Math.fround(Number(n)) + 0));
  if (numbers.length === 0 || numbers.length % 9 !== 0) throw new Error(`${path} has broken triangles`);
  return finite(Float64Array.from(numbers), path);
}

function finite(triangles: Triangles, path: string): Triangles {
  if (triangles.length === 0) throw new Error(`${path} is empty`);
  if (!triangles.every(Number.isFinite)) throw new Error(`${path} has a corner that is not a number`);
  const far = triangles.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
  if (far > FARTHEST) throw new Error(`${path} reaches ${far.toPrecision(3)} mm from the origin, and no part is larger than 256 mm. Its unit may be wrong`);
  return triangles;
}

export function writeStl(path: string, triangles: Triangles): void {
  const count = triangles.length / 9;
  const data = Buffer.alloc(84 + count * 50);
  data.writeUInt32LE(count, 80);
  for (let i = 0; i < count; i++) for (let j = 0; j < 9; j++) data.writeFloatLE(triangles[i * 9 + j], 96 + i * 50 + j * 4);
  writeFileSync(path, data);
}

export const corner = (t: Triangles, i: number, j: number): Vec => [t[i * 9 + j * 3], t[i * 9 + j * 3 + 1], t[i * 9 + j * 3 + 2]];

export function moved(triangles: Triangles, move: Move): Triangles {
  const out = new Float64Array(triangles.length);
  for (let i = 0; i < triangles.length; i += 3) out.set(place(move, [triangles[i], triangles[i + 1], triangles[i + 2]]), i);
  return out;
}

export function boundsOf(t: Triangles): { low: Vec; high: Vec } {
  const low: Vec = [Infinity, Infinity, Infinity], high: Vec = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < t.length; i++) {
    const axis = i % 3;
    if (t[i] < low[axis]) low[axis] = t[i];
    if (t[i] > high[axis]) high[axis] = t[i];
  }
  return { low, high };
}

export function volumeOf(t: Triangles): number {
  // measured from a corner of the part, so that a part far from the origin loses no digits
  const base = corner(t, 0, 0);
  let sum = 0;
  for (let i = 0; i < t.length / 9; i++) {
    const [a, b, c] = [0, 1, 2].map((j) => sub(corner(t, i, j), base));
    sum += dot(a, cross(b, c)) / 6;
  }
  return sum;
}

/** Twice the area times the outward direction */
const facing = (t: Triangles, i: number): Vec => cross(sub(corner(t, i, 1), corner(t, i, 0)), sub(corner(t, i, 2), corner(t, i, 0)));

/** A line cut into stretches of material and air */
export type Stretch = { from: number; to: number; depth: number };

/** A box tree over the triangles of a mesh */
export class Tree {
  readonly triangles: Triangles;
  readonly order: Int32Array;
  readonly boxes: Float64Array;
  // a node holds triangles from..to of `order`, and its first child follows it
  readonly nodes: { from: number; to: number; second: number }[];

  constructor(triangles: Triangles, shape?: Tree) {
    this.triangles = triangles;
    if (shape) {
      this.order = shape.order;
      this.nodes = shape.nodes;
      this.boxes = new Float64Array(shape.boxes.length);
    } else {
      const count = triangles.length / 9;
      const middle = new Float64Array(count * 3);
      for (let i = 0; i < count; i++) for (let k = 0; k < 3; k++) middle[i * 3 + k] = triangles[i * 9 + k] + triangles[i * 9 + 3 + k] + triangles[i * 9 + 6 + k];
      this.order = Int32Array.from({ length: count }, (_, i) => i);
      this.nodes = [];
      this.split(0, count, middle);
      this.boxes = new Float64Array(this.nodes.length * 6);
    }
    this.fit();
  }

  /** The same mesh somewhere else */
  moved(move: Move): Tree {
    return new Tree(moved(this.triangles, move), this);
  }

  private split(from: number, to: number, middle: Float64Array): void {
    const index = this.nodes.push({ from, to, second: -1 }) - 1;
    if (to - from <= 4) return;
    const half = this.divide(from, to, middle);
    this.split(from, half, middle);
    this.nodes[index].second = this.nodes.length;
    this.split(half, to, middle);
  }

  /**
   * Puts triangles that lie together on the same side, and gives the start of the second side. Of a few dozen cuts it
   * takes the one with the least surface around both sides, so the faces of a plate part before its long triangles mix
   */
  private divide(from: number, to: number, middle: Float64Array): number {
    const { order, triangles: t } = this, BINS = 12;
    let best = { cost: Infinity, axis: 0, cut: 0 }, low = [0, 0, 0], size = [0, 0, 0];
    const bin = (i: number, k: number) => Math.min(BINS - 1, Math.floor(((middle[i * 3 + k] - low[k]) / size[k]) * BINS));
    for (let k = 0; k < 3; k++) {
      let least = Infinity, most = -Infinity;
      for (let i = from; i < to; i++) { const m = middle[order[i] * 3 + k]; if (m < least) least = m; if (m > most) most = m; }
      low[k] = least;
      size[k] = most - least;
      if (size[k] === 0) continue;
      const counts = new Int32Array(BINS), boxes = Array.from({ length: BINS }, () => [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity]);
      for (let i = from; i < to; i++) {
        const at = bin(order[i], k), box = boxes[at];
        counts[at]++;
        for (let j = 0; j < 9; j++) { const x = t[order[i] * 9 + j], a = j % 3; if (x < box[a]) box[a] = x; if (x > box[a + 3]) box[a + 3] = x; }
      }
      const costs = new Float64Array(BINS);
      for (const upward of [true, false]) {
        const all = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
        let count = 0;
        for (let n = 0; n < BINS - 1; n++) {
          const at = upward ? n : BINS - 1 - n;
          count += counts[at];
          for (let a = 0; a < 3; a++) { all[a] = Math.min(all[a], boxes[at][a]); all[a + 3] = Math.max(all[a + 3], boxes[at][a + 3]); }
          const [x, y, z] = [all[3] - all[0], all[4] - all[1], all[5] - all[2]];
          costs[upward ? at + 1 : at] += count ? count * (x * y + y * z + z * x) : Infinity;
        }
      }
      for (let cut = 1; cut < BINS; cut++) if (costs[cut] < best.cost) best = { cost: costs[cut], axis: k, cut };
    }
    // triangles with one and the same middle cannot be told apart
    if (best.cost === Infinity) return (from + to) >> 1;
    let i = from, j = to - 1;
    while (i <= j) {
      if (bin(order[i], best.axis) < best.cut) { i++; continue; }
      [order[i], order[j]] = [order[j], order[i]];
      j--;
    }
    return i;
  }

  private fit(): void {
    const { boxes, nodes, triangles: t, order } = this;
    for (let n = nodes.length - 1; n >= 0; n--) {
      const node = nodes[n], at = n * 6;
      for (let k = 0; k < 3; k++) {
        let low = Infinity, high = -Infinity;
        if (node.second < 0) {
          for (let i = node.from; i < node.to; i++) for (let j = 0; j < 3; j++) { const x = t[order[i] * 9 + j * 3 + k]; if (x < low) low = x; if (x > high) high = x; }
        } else {
          for (const child of [n + 1, node.second]) { low = Math.min(low, boxes[child * 6 + k]); high = Math.max(high, boxes[child * 6 + 3 + k]); }
        }
        boxes[at + k] = low;
        boxes[at + 3 + k] = high;
      }
    }
  }

  /**
   * Where a line enters (+1) and leaves (-1) the surface, or nothing if it runs through an edge.
   * `facing` is the cosine between the line and the way the surface faces. `reach` asks for the part of the
   * line from its start to there, and no `reach` for the whole line
   */
  private crossings(from: Vec, way: Vec, reach?: number): { at: number; turn: number; facing: number }[] | undefined {
    const hits: { at: number; turn: number; facing: number }[] = [];
    const stack = [0], { boxes, nodes, order, triangles } = this;
    while (stack.length) {
      const n = stack.pop()!;
      let near = reach === undefined ? -Infinity : 0, far = reach ?? Infinity;
      for (let k = 0; k < 3; k++) {
        const low = boxes[n * 6 + k] - 1e-7, high = boxes[n * 6 + 3 + k] + 1e-7;
        if (Math.abs(way[k]) < 1e-14) { if (from[k] < low || from[k] > high) far = -Infinity; continue; }
        const a = (low - from[k]) / way[k], b = (high - from[k]) / way[k];
        near = Math.max(near, Math.min(a, b));
        far = Math.min(far, Math.max(a, b));
      }
      if (near > far) continue;
      const node = nodes[n];
      if (node.second >= 0) { stack.push(n + 1, node.second); continue; }
      for (let i = node.from; i < node.to; i++) {
        const t = order[i];
        const a = sub(corner(triangles, t, 0), from), b = sub(corner(triangles, t, 1), from), c = sub(corner(triangles, t, 2), from);
        // which side of each edge the line passes on, as signed volumes
        const u = dot(way, cross(c, b)), v = dot(way, cross(a, c)), w = dot(way, cross(b, a));
        if ((u > 0 || v > 0 || w > 0) && (u < 0 || v < 0 || w < 0)) continue;
        const sum = u + v + w;
        if (sum === 0) continue;
        if (Math.min(Math.abs(u), Math.abs(v), Math.abs(w)) < 1e-9 * Math.abs(sum)) return undefined;
        const normal = cross(sub(b, a), sub(c, a)), at = dot(normal, a) / dot(normal, way);
        if (reach !== undefined && (at < 0 || at > reach)) continue;
        hits.push({ at, turn: sum > 0 ? 1 : -1, facing: dot(normal, way) / length(normal) });
      }
    }
    return hits.sort((a, b) => a.at - b.at || b.turn - a.turn);
  }

  /**
   * The material straight below a place on the surface, up to `most`. Nothing if the far side leans by more
   * than `lean` degrees, since that is an edge and not the other side of a wall
   */
  wall(point: Vec, out: Vec, most: number, lean: number): number | undefined {
    // sides that lean by exactly the limit still make a wall, whatever the rounding
    const straight = Math.cos((lean * Math.PI) / 180) - 1e-9;
    const way = scale(out, -1), side = unit(cross(way, Math.abs(way[0]) < 0.6 ? [1, 0, 0] : [0, 1, 0])), other = cross(way, side);
    // the line starts just outside, so that a wall thinner than any step inward is still met
    const lead = 1e-3;
    for (let attempt = 0; attempt < 24; attempt++) {
      const step = 2.1e-4 * attempt, angle = 2.399963 * attempt;
      const hits = this.crossings(add(add(point, scale(out, lead)), add(scale(side, step * Math.cos(angle)), scale(other, step * Math.sin(angle)))), way, most + lead);
      if (!hits) continue;
      let depth = 0;
      for (const hit of hits) {
        // beside an inner corner the start lies in the material next to it, which is left before the surface itself
        if (hit.turn < 0 && depth === 0) continue;
        depth += hit.turn;
        if (depth === 0) return hit.facing >= straight ? hit.at - lead : undefined;
      }
      return undefined;
    }
    return undefined;
  }

  /** Material and air along a line, in millimeters from its start, with how many times each stretch is covered */
  stretches(from: Vec, to: Vec): Stretch[] {
    const whole = length(sub(to, from)), way = unit(sub(to, from));
    const side = unit(cross(way, Math.abs(way[0]) < 0.6 ? [1, 0, 0] : [0, 1, 0])), other = cross(way, side);
    for (let attempt = 0; attempt < 24; attempt++) {
      // a line through an edge can count a face twice, so it steps aside by up to a few micrometers
      const step = 2.1e-4 * attempt, angle = 2.399963 * attempt;
      const hits = this.crossings(add(from, add(scale(side, step * Math.cos(angle)), scale(other, step * Math.sin(angle)))), way);
      if (!hits) continue;
      const sign = hits.reduce((sum, hit) => sum + hit.turn, 0);
      if (sign !== 0) continue;
      const out: Stretch[] = [];
      let depth = 0, last = -Infinity;
      for (const hit of [...hits, { at: Infinity, turn: 0 }]) {
        const [a, b] = [Math.max(0, last), Math.min(whole, hit.at)];
        if (b - a > 1e-6) {
          if (out.length && out[out.length - 1].depth === depth) out[out.length - 1].to = b;
          else out.push({ from: a, to: b, depth });
        }
        depth += hit.turn;
        last = hit.at;
      }
      return out;
    }
    throw new Error(`the mesh is open along the line from ${from} to ${to}`);
  }

  /** How many times a point is covered: 1 in material, 0 in air */
  depth(point: Vec): number {
    const found = this.stretches(point, add(point, [0.00123, 0.00077, 0.00171]));
    return found[0].depth;
  }
}

/** One closed skin of a mesh */
type Skin = { triangles: number[]; volume: number; tunnels: number };

export type Body = {
  triangles: Triangles;
  tree: Tree;
  volume: number;
  tunnels: number;
  cavities: number;
  /** The volume of its largest cavity, in mm³ */
  hollow: number;
};

/** Triangles with their equal corners joined: `points` holds each corner once, and `faces` numbers them */
type Net = { points: number[]; faces: [number, number, number][]; openEdges: number; root: (face: number) => number };

function netOf(raw: Triangles): Net {
  const ids = new Map<string, number>();
  const points: number[] = [];
  const name = (at: number) => {
    const key = `${raw[at]},${raw[at + 1]},${raw[at + 2]}`;
    let id = ids.get(key);
    if (id === undefined) { id = ids.size; ids.set(key, id); points.push(raw[at], raw[at + 1], raw[at + 2]); }
    return id;
  };
  const faces: [number, number, number][] = [];
  for (let at = 0; at < raw.length; at += 9) {
    const face: [number, number, number] = [name(at), name(at + 3), name(at + 6)];
    // rounding to 32 bits can squeeze a sliver flat, and its neighbors still meet without it
    if (face[0] !== face[1] && face[1] !== face[2] && face[2] !== face[0]) faces.push(face);
  }
  if (faces.length === 0) throw new Error("the mesh has no area");
  const parent = Int32Array.from(faces, (_, i) => i);
  const root = (i: number): number => { while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i]; } return i; };
  const edges = new Map<number, { face: number; forward: boolean; uses: number; paired: boolean }>();
  const total = ids.size;
  faces.forEach((face, i) => face.forEach((a, j) => {
    const b = face[(j + 1) % 3], forward = a < b;
    const key = forward ? a * total + b : b * total + a;
    const seen = edges.get(key);
    if (!seen) { edges.set(key, { face: i, forward, uses: 1, paired: false }); return; }
    seen.uses++;
    if (seen.uses === 2 && seen.forward !== forward) seen.paired = true;
    parent[root(i)] = root(seen.face);
  }));
  let openEdges = 0;
  for (const edge of edges.values()) if (edge.uses !== 2 || !edge.paired) openEdges++;
  return { points, faces, openEdges, root };
}

/** What `joinNear` did to a mesh */
export type Joining = { corners: number; most: number };

/** The distance between two 32-bit numbers next to each other at `x` */
const step32 = (x: number) => 2 ** (Math.max(-126, Math.floor(Math.log2(Math.abs(x) || 1e-30))) - 23);
/** Corners this close were one before the file rounded them, in mm */
const SAME = 1e-6;

/**
 * Closes a mesh whose corners were split by rounding: a program that computes one corner twice gets two numbers that
 * differ in their last digits, and 32 bits can round them to different sides. So corners join if they are within 1e-6 mm,
 * or within one step of 32-bit numbers more. A mesh that is closed, or that this does not help, stays as it is
 */
export function joinNear(raw: Triangles): { triangles: Triangles; joining?: Joining } {
  const net = netOf(raw), { points } = net;
  if (net.openEdges === 0) return { triangles: raw };
  const count = points.length / 3, reach = (x: number) => SAME + step32(x);
  const cell = 2 * points.reduce((most, x) => Math.max(most, reach(x)), 0);
  const cells = new Map<string, number[]>(), first = Int32Array.from({ length: count }, (_, i) => i);
  let corners = 0, most = 0;
  for (let i = 0; i < count; i++) {
    const p = points.slice(3 * i, 3 * i + 3) as Vec, at = p.map((x) => Math.floor(x / cell));
    let found = -1;
    for (let n = 0; n < 27 && found < 0; n++) {
      const near = cells.get(`${at[0] + (n % 3) - 1},${at[1] + (Math.floor(n / 3) % 3) - 1},${at[2] + Math.floor(n / 9) - 1}`);
      found = near?.find((j) => p.every((x, k) => Math.abs(x - points[3 * j + k]) <= reach(x))) ?? -1;
    }
    if (found >= 0) {
      first[i] = found;
      corners++;
      most = Math.max(most, length(sub(p, points.slice(3 * found, 3 * found + 3) as Vec)));
      continue;
    }
    const key = at.join(), own = cells.get(key);
    if (own) own.push(i); else cells.set(key, [i]);
  }
  if (corners === 0) return { triangles: raw };
  const triangles = Float64Array.from(net.faces.flatMap((face) => face.flatMap((id) => [0, 1, 2].map((k) => points[3 * first[id] + k]))));
  return netOf(triangles).openEdges < net.openEdges ? { triangles, joining: { corners, most } } : { triangles: raw };
}

export type Solid = {
  triangles: Triangles;
  tree: Tree;
  /** Edges that do not join exactly two triangles facing the same way */
  openEdges: number;
  bodies: Body[];
};

/** Joins equal corners, then finds the open edges and the separate bodies */
export function solidOf(raw: Triangles): Solid {
  const { points, faces, openEdges, root } = netOf(raw);
  const triangles = new Float64Array(faces.length * 9);
  faces.forEach((face, i) => face.forEach((id, j) => { for (let k = 0; k < 3; k++) triangles[i * 9 + j * 3 + k] = points[id * 3 + k]; }));
  const tree = new Tree(triangles);
  if (openEdges > 0) return { triangles, tree, openEdges, bodies: [] };

  const groups = new Map<number, number[]>();
  faces.forEach((_, i) => { const r = root(i); const group = groups.get(r); if (group) group.push(i); else groups.set(r, [i]); });
  const pick = (list: number[]) => { const out = new Float64Array(list.length * 9); list.forEach((t, i) => out.set(triangles.subarray(t * 9, t * 9 + 9), i * 9)); return out; };
  const skins: Skin[] = [...groups.values()].map((list) => {
    const corners = new Set(list.flatMap((i) => faces[i]));
    // two cones that touch in one corner share a point but not a surface, so each fan around it counts
    const fans = corners.size + extraFans(list, faces);
    const euler = fans - (list.length * 3) / 2 + list.length;
    return { triangles: list, volume: volumeOf(pick(list)), tunnels: (2 - euler) / 2 };
  });
  const outer = skins.filter((skin) => skin.volume > 0), inner = skins.filter((skin) => skin.volume <= 0);
  const bodies = outer.map((skin) => ({ parts: [skin], tree: new Tree(pick(skin.triangles)) }));
  for (const cavity of inner) {
    // the smallest body around a cavity owns it
    const point = corner(triangles, cavity.triangles[0], 0);
    const owner = bodies.filter((body) => body.tree.depth(point) > 0).sort((a, b) => a.parts[0].volume - b.parts[0].volume)[0];
    if (owner) owner.parts.push(cavity);
    else bodies.push({ parts: [cavity], tree: new Tree(pick(cavity.triangles)) });
  }
  return {
    triangles, tree, openEdges,
    bodies: bodies.map(({ parts }) => {
      const own = pick(parts.flatMap((skin) => skin.triangles));
      return {
        triangles: own, tree: new Tree(own), cavities: parts.length - 1, hollow: parts.reduce((most, skin) => Math.max(most, -skin.volume), 0),
        volume: parts.reduce((sum, skin) => sum + skin.volume, 0), tunnels: parts.reduce((sum, skin) => sum + skin.tunnels, 0),
      };
    }).sort((a, b) => b.volume - a.volume),
  };
}

function extraFans(list: number[], faces: [number, number, number][]): number {
  const around = new Map<number, [number, number][]>();
  for (const i of list) for (let j = 0; j < 3; j++) {
    const id = faces[i][j], pair: [number, number] = [faces[i][(j + 1) % 3], faces[i][(j + 2) % 3]];
    const seen = around.get(id);
    if (seen) seen.push(pair); else around.set(id, [pair]);
  }
  let extra = 0;
  for (const pairs of around.values()) {
    const next = new Map(pairs);
    let fans = 0;
    while (next.size) { fans++; let at = next.keys().next().value!; while (next.has(at)) { const to = next.get(at)!; next.delete(at); at = to; } }
    extra += fans - 1;
  }
  return extra;
}

export type Section = {
  area: number;
  outlines: number;
  holes: number;
  /** How many holes each outline has, in order along the first of x, y, z that lies in the cut */
  holesInEach: number[];
  /** How far each outline goes, in the same order */
  boxes: { low: Vec; high: Vec }[];
  /** The corners of each hole, along the two other axes in the order x, y, z, x */
  rings: [number, number][][];
  low: Vec;
  high: Vec;
};

/** Cuts a mesh with the plane where one coordinate has a value */
export function sectionOf(t: Triangles, axis: 0 | 1 | 2, value: number): Section {
  const [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
  const next = new Map<string, { to: string; a: [number, number]; b: [number, number] }>();
  for (let i = 0; i < t.length / 9; i++) {
    const p = [corner(t, i, 0), corner(t, i, 1), corner(t, i, 2)];
    // a corner in the plane counts as above it, so every triangle is crossed twice or not at all
    const above = p.map((q) => q[axis] >= value);
    const ends: Partial<Record<"up" | "down", { key: string; at: [number, number] }>> = {};
    for (let j = 0; j < 3; j++) {
      const k = (j + 1) % 3;
      if (above[j] === above[k]) continue;
      const [low, high] = above[j] ? [p[k], p[j]] : [p[j], p[k]];
      const s = (value - low[axis]) / (high[axis] - low[axis]);
      ends[above[k] ? "up" : "down"] = { key: `${low}|${high}`, at: [low[u] + s * (high[u] - low[u]), low[v] + s * (high[v] - low[v])] };
    }
    if (ends.up && ends.down) next.set(ends.down.key, { to: ends.up.key, a: ends.down.at, b: ends.up.at });
  }
  const loops: { area: number; points: [number, number][] }[] = [];
  const low: Vec = [Infinity, Infinity, Infinity], high: Vec = [-Infinity, -Infinity, -Infinity];
  let whole = 0;
  while (next.size) {
    let area = 0;
    const points: [number, number][] = [];
    let key = next.keys().next().value!;
    for (let step = next.get(key); step; step = next.get(key)) {
      next.delete(key);
      area += (step.a[0] * step.b[1] - step.a[1] * step.b[0]) / 2;
      points.push(step.a);
      key = step.to;
    }
    whole += area;
    // a plane that grazes a rounding leaves specks that are no outline
    if (Math.abs(area) < 1e-3) continue;
    loops.push({ area, points });
    for (const p of points) { low[u] = Math.min(low[u], p[0]); high[u] = Math.max(high[u], p[0]); low[v] = Math.min(low[v], p[1]); high[v] = Math.max(high[v], p[1]); }
  }
  low[axis] = high[axis] = value;
  const first = axis === 0 ? 0 : u === 0 ? 0 : 1;
  const start = (loop: { points: [number, number][] }) => loop.points.reduce((least, p) => Math.min(least, p[first]), Infinity);
  const outlines = loops.filter((loop) => loop.area > 0).sort((a, b) => start(a) - start(b)), holes = loops.filter((loop) => loop.area < 0);
  const holesInEach = outlines.map(() => 0);
  for (const hole of holes) {
    const owner = outlines.map((outline, i) => ({ outline, i })).filter(({ outline }) => encloses(outline.points, hole.points[0])).sort((a, b) => a.outline.area - b.outline.area)[0];
    if (owner) holesInEach[owner.i]++;
  }
  const boxes = outlines.map(({ points }) => {
    const box = { low: [value, value, value] as Vec, high: [value, value, value] as Vec };
    [u, v].forEach((k, i) => { box.low[k] = Math.min(...points.map((p) => p[i])); box.high[k] = Math.max(...points.map((p) => p[i])); });
    return box;
  });
  return { area: whole, outlines: outlines.length, holes: holes.length, holesInEach, boxes, rings: holes.map((hole) => hole.points), low, high };
}

/** Whether an outline goes around a place and stays between two distances from it */
export function isRound(outline: [number, number][], [x, y]: [number, number], least: number, most: number): boolean {
  const far = Math.hypot(outline[0][0] - x, outline[0][1] - y);
  if (far < least || far > most) return false;
  return encloses(outline, [x, y]) && outline.every(([ax, ay], i) => {
    const [bx, by] = outline[(i + 1) % outline.length], [dx, dy] = [bx - ax, by - ay];
    // the nearest place of a side may lie between its ends
    const s = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
    return Math.hypot(ax - x, ay - y) <= most && Math.hypot(ax + s * dx - x, ay + s * dy - y) >= least;
  });
}

function encloses(loop: [number, number][], [x, y]: [number, number]): boolean {
  let inside = false;
  loop.forEach(([ax, ay], i) => {
    const [bx, by] = loop[(i + 1) % loop.length];
    if (ay > y !== by > y && x < ax + ((y - ay) / (by - ay)) * (bx - ax)) inside = !inside;
  });
  return inside;
}

/** Points spread evenly over the surface, each with the way out */
export function* surfacePoints(t: Triangles, count: number): Generator<{ point: Vec; out: Vec }> {
  const areas = Array.from({ length: t.length / 9 }, (_, i) => length(facing(t, i)) / 2);
  const whole = areas.reduce((a, b) => a + b, 0);
  let i = 0, before = 0;
  for (let n = 0; n < count; n++) {
    const target = ((n + 0.5) / count) * whole;
    while (i < areas.length - 1 && before + areas[i] < target) before += areas[i++];
    let r = (n * 0.7548776662466927 + 0.137) % 1, s = (n * 0.5698402909980532 + 0.291) % 1;
    if (r + s > 1) { r = 1 - r; s = 1 - s; }
    const [a, b, c] = [corner(t, i, 0), corner(t, i, 1), corner(t, i, 2)];
    yield { point: add(a, add(scale(sub(b, a), r), scale(sub(c, a), s))), out: unit(facing(t, i)) };
  }
}

/** The share of the surface, from 0 to 1, with less than `limit` of material straight below it */
export function thinShare(solid: Solid, limit: number, count: number): number {
  let thin = 0, asked = 0;
  // the line starts just outside, so that a wall thinner than any step inward is still met
  const lead = 1e-3;
  for (const { point, out } of surfacePoints(solid.triangles, count)) {
    const wall = solid.tree.stretches(add(point, scale(out, lead)), sub(point, scale(out, limit))).find((s) => s.depth > 0 && s.to > lead + 1e-6);
    asked++;
    if (wall && wall.to - lead < limit - 1e-3) thin++;
  }
  return thin / asked;
}

/**
 * How a part lies against another one that shares its faces: how much of its surface has nothing of the other within
 * `off` mm, and a place where the two overlap by more than that
 */
export function seamOf(part: Solid, other: Tree, off: number, count: number): { open: number; overlap?: Vec } {
  let open = 0, asked = 0, area = 0, overlap: Vec | undefined;
  for (let i = 0; i < part.triangles.length / 9; i++) area += length(facing(part.triangles, i)) / 2;
  for (const { point, out } of surfacePoints(part.triangles, count)) {
    asked++;
    if (other.depth(add(point, scale(out, off))) <= 0) open++;
    // straight below the edge of a face lies another shared face, or already the other part if the edge is sharp.
    // So the places right around it have to agree, and to lie in both
    const below = sub(point, scale(out, off)), side = unit(cross(out, Math.abs(out[0]) < 0.6 ? [1, 0, 0] : [0, 1, 0])), across = cross(out, side);
    if (!overlap && [side, across].every((way) => [0.01, -0.01].every((mm) => [part.tree, other].every((tree) => tree.depth(add(below, scale(way, mm))) > 0)))) overlap = point;
  }
  return { open: (area * open) / asked, overlap };
}

/** The middle of each triangle and, if it is large, a place near each of its corners. Each with the way out */
function* facePoints(t: Triangles): Generator<{ point: Vec; out: Vec }> {
  for (let i = 0; i < t.length / 9; i++) {
    const p = [corner(t, i, 0), corner(t, i, 1), corner(t, i, 2)], normal = facing(t, i);
    const longest = Math.max(...p.map((q, j) => length(sub(p[(j + 1) % 3], q))));
    if (length(normal) < SLIVER * longest) continue;
    const out = unit(normal), middle = scale(add(p[0], add(p[1], p[2])), 1 / 3);
    yield { point: middle, out };
    // the corners of a small triangle are so close to its middle that they tell nothing new
    if (longest > 1) for (const q of p) yield { point: add(q, scale(sub(middle, q), 0.1)), out };
  }
}

/**
 * The thinnest wall, or `most`. It looks below `count` places spread over the surface and below every triangle,
 * since a small dent is easily missed by the first. Only places between `low` and `high` count, and only walls
 * with sides that lean by at most `lean` degrees
 */
export function thinnestWall(solid: Solid, most: number, count: number, low: Vec, high: Vec, lean = 45): number {
  let least = most;
  const look = ({ point, out }: { point: Vec; out: Vec }) => {
    if (point.some((x, k) => x < low[k] || x > high[k])) return;
    least = Math.min(least, solid.tree.wall(point, out, most, lean) ?? most);
  };
  for (const place of surfacePoints(solid.triangles, count)) look(place);
  for (const place of facePoints(solid.triangles)) look(place);
  return least;
}

/** The area that hangs more than `limit` degrees from upright, without the underside on the bed */
export function hangingArea(t: Triangles, limit: number): number {
  const floor = boundsOf(t).low[2], steep = -Math.sin((limit * Math.PI) / 180);
  let sum = 0;
  for (let i = 0; i < t.length / 9; i++) {
    const out = facing(t, i), size = length(out);
    if (size === 0 || out[2] / size >= steep) continue;
    if ([0, 1, 2].every((j) => corner(t, i, j)[2] < floor + 0.05)) continue;
    sum += size / 2;
  }
  return sum;
}

/** The area that lies on the bed */
export function bedArea(t: Triangles): number {
  const floor = boundsOf(t).low[2];
  let sum = 0;
  for (let i = 0; i < t.length / 9; i++) if ([0, 1, 2].every((j) => corner(t, i, j)[2] < floor + 0.05)) sum += Math.max(0, -facing(t, i)[2]) / 2;
  return sum;
}

// a file holds places to about 0.00001 mm, so a triangle this narrow has no direction worth trusting
const SLIVER = 1e-4;
// slivers join two faces in an edge only if they are this close, and wider they are a face of their own
const EDGE = 1e-3;

/** The length of all edges where the surface bends by more than `degrees` */
export function sharpLength(t: Triangles, degrees: number): number {
  const limit = Math.cos((degrees * Math.PI) / 180), count = t.length / 9;
  const sides = new Map<string, number>(), across = new Int32Array(count * 3).fill(-1);
  const out: Vec[] = [], sliver: boolean[] = [];
  for (let i = 0; i < count; i++) {
    const p = [corner(t, i, 0), corner(t, i, 1), corner(t, i, 2)], n = facing(t, i);
    sliver.push(length(n) < SLIVER * Math.max(...p.map((q, j) => length(sub(p[(j + 1) % 3], q)))));
    out.push(n);
    for (let j = 0; j < 3; j++) {
      const back = `${p[(j + 1) % 3]}|${p[j]}`, other = sides.get(back);
      if (other === undefined) { sides.set(`${p[j]}|${p[(j + 1) % 3]}`, i * 3 + j); continue; }
      sides.delete(back);
      across[i * 3 + j] = other;
      across[other] = i * 3 + j;
    }
  }
  const bends = (i: number, k: number) => dot(out[i], out[k]) < limit * length(out[i]) * length(out[k]);
  /** The first triangle with a direction, straight across the slivers beside a point of an edge */
  const beyond = (side: number, point: Vec, along: Vec): number | undefined => {
    for (let at = across[side], steps = 0; at >= 0 && steps < 1000; steps++) {
      const i = Math.floor(at / 3), j = at % 3;
      if (!sliver[i]) return i;
      const ahead = (k: number) => dot(along, sub(corner(t, i, k), point));
      const last = (j + 2) % 3, exit = ahead(last) < 0 === ahead(j) < 0 ? (j + 1) % 3 : last, end = (exit + 1) % 3;
      const from = corner(t, i, exit), leaves = add(from, scale(sub(corner(t, i, end), from), ahead(exit) / (ahead(exit) - ahead(end))));
      if (length(sub(leaves, point)) > EDGE) return undefined;
      at = across[i * 3 + exit];
    }
    return undefined;
  };
  let sum = 0;
  for (let side = 0; side < across.length; side++) {
    const i = Math.floor(side / 3), other = across[side];
    if (sliver[i] || other < 0) continue;
    const a = corner(t, i, side % 3), way = sub(corner(t, i, ((side % 3) + 1) % 3), a), long = length(way), next = Math.floor(other / 3);
    if (!sliver[next]) { if (side < other && bends(i, next)) sum += long; continue; }
    // the edge is met again from the far side of the slivers, so each side counts half
    const pieces = Math.min(400, Math.ceil(long / 0.25));
    for (let k = 0; k < pieces; k++) {
      const far = beyond(side, add(a, scale(way, (k + 0.4837) / pieces)), way);
      if (far !== undefined && bends(i, far)) sum += long / pieces / 2;
    }
  }
  return sum;
}

/**
 * A place where a layer starts with nothing below it. An `edge` or `point` widens on its way up, and a `patch` starts
 * with its full width. The length is all along an edge, around its bends too, or the longest way across a patch
 */
export type Start = { what: "point" | "edge" | "patch"; height: number; length: number; at: Vec };

// flat pieces leave dents this deep in a curve, and a layer that starts so little below its surroundings rests on them
const DENT = 0.05;
// the first two layers sag no further than the bed
const BED = 0.3;
// a layer of 0.2 mm on an edge that rises more slowly than this reaches more than 1 mm beyond the one below
const LEVEL = Math.tan((10 * Math.PI) / 180), LEVEL_FACE = Math.cos((10 * Math.PI) / 180);
// a layer may reach this far beyond the one below, like the 1 mm of a small ledge with some room for flat pieces
const REACH = 1.05;

/**
 * Every place above the bed where a layer starts in the air, from the lowest up.
 *
 * Most of them are lower than everything around them on the surface. Others are held at their ends or on some sides, like
 * a bridge, a wide ledge, or the ridge of a roof turned over. An edge counts if both faces beside it rise from it over more
 * than 2 mm, and an almost level underside counts if some of it is more than 1 mm away from what the layer below holds
 */
export function startsOf(t: Triangles): Start[] {
  const ids = new Map<string, number>(), points: Vec[] = [], faces: [number, number, number][] = [];
  // rounding leaves slivers along some edges, and corners this close together count as one
  const name = (p: Vec) => {
    const key = p.map((x) => Math.round(x * 1000)).join();
    let id = ids.get(key);
    if (id === undefined) { id = points.length; ids.set(key, id); points.push(p); }
    return id;
  };
  for (let i = 0; i < t.length / 9; i++) {
    const face: [number, number, number] = [name(corner(t, i, 0)), name(corner(t, i, 1)), name(corner(t, i, 2))];
    if (new Set(face).size === 3) faces.push(face);
  }
  const z = (i: number) => points[i][2], floor = points.reduce((low, p) => Math.min(low, p[2]), Infinity);
  const beside: number[][] = points.map(() => []);
  faces.forEach((face, f) => face.forEach((a) => beside[a].push(f)));
  const found: Start[] = [], started = new Set<number>();
  const acrossOf = (places: Vec[]) => Math.max(...Array.from({ length: 36 }, (_, k) => {
    const x = Math.cos((k * Math.PI) / 36), y = Math.sin((k * Math.PI) / 36);
    let least = Infinity, most = -Infinity;
    for (const p of places) { const at = p[0] * x + p[1] * y; least = Math.min(least, at); most = Math.max(most, at); }
    return most - least;
  }));
  /** Along everything between these corners. Around a narrow strip it goes there and back, so its outline counts half */
  const alongOf = (own: Set<number>) => {
    const strips = new Map<string, number>();
    for (const f of new Set([...own].flatMap((i) => beside[i]))) faces[f].forEach((a, j) => {
      const b = faces[f][(j + 1) % 3], key = a < b ? `${a} ${b}` : `${b} ${a}`;
      if (own.has(a) && own.has(b)) strips.set(key, (strips.get(key) ?? 0) + (own.has(faces[f][(j + 2) % 3]) ? 1 : 0));
    });
    let sum = 0;
    for (const [key, inside] of strips) { const [a, b] = key.split(" ").map(Number); sum += (length(sub(points[b], points[a])) * Math.max(0, 2 - inside)) / 2; }
    return sum;
  };

  /** Looks at the lowest place of a pool that is filled up to `top`, where it runs into a deeper one */
  const lowest = (first: number, top: number) => {
    const from = z(first), high = from + DENT;
    if (top <= high || from < floor + DENT) return;
    const own = new Set([first]);
    for (const i of own) for (const f of beside[i]) for (const j of faces[f]) if (z(j) <= high) own.add(j);
    // a cut just above it runs one way around material, and the other way around the bottom of a hole
    let turning = 0, flat = 0;
    for (const f of new Set([...own].flatMap((i) => beside[i]))) {
      const p = faces[f].map((i) => points[i]);
      if (p.every((q) => q[2] <= high)) { flat += Math.max(0, -cross(sub(p[1], p[0]), sub(p[2], p[0]))[2]) / 2; continue; }
      const [up, down] = [true, false].map((rises) => {
        const j = p.findIndex((a, j) => a[2] <= high === rises && p[(j + 1) % 3][2] <= high !== rises), a = p[j], b = p[(j + 1) % 3];
        return sub(add(a, scale(sub(b, a), (high - a[2]) / (b[2] - a[2]))), points[first]);
      });
      turning += cross(down, up)[2];
    }
    if (turning <= 0) return;
    for (const i of own) started.add(i);
    // a layer is 0.4 mm wide, and what starts narrower than that is no patch
    const across = acrossOf([...own].map((i) => points[i])), along = alongOf(own), what = across <= 0.4 ? "point" : flat > 0.4 * along ? "patch" : "edge";
    found.push({ what, height: from - floor, length: what === "edge" ? along : across, at: points[first] });
  };

  // like water that rises on the outside of the surface: a pool starts at each low place, and ends where it meets a deeper one
  const parent = new Int32Array(points.length).fill(-1), pools = new Set<number>();
  const root = (i: number): number => { while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i]; } return i; };
  for (const i of points.map((_, i) => i).sort((a, b) => z(a) - z(b))) {
    parent[i] = i;
    pools.add(i);
    for (const f of beside[i]) for (const j of faces[f]) {
      if (parent[j] < 0) continue;
      const [low, high] = [root(i), root(j)].sort((a, b) => z(a) - z(b));
      if (low === high) continue;
      lowest(high, z(i));
      parent[high] = low;
      pools.delete(high);
    }
  }
  for (const pool of pools) lowest(pool, Infinity);

  // what goes on from a start that is found already is held by it, as far as a layer may reach
  const outs = faces.map(([a, b, c]) => cross(sub(points[b], points[a]), sub(points[c], points[a])));
  // most parts have no other underside than the one on the bed
  if (!outs.some((out, f) => out[2] < -1e-3 * length(out) && faces[f].some((i) => z(i) > floor + DENT))) return found.sort((a, b) => a.height - b.height);
  const level = outs.map((out, f) => -out[2] > length(out) * LEVEL_FACE && faces[f].some((i) => z(i) > floor + DENT) && !faces[f].every((i) => started.has(i))), sides = new Map<string, number>();
  faces.forEach((face, f) => face.forEach((a, j) => sides.set(`${a} ${face[(j + 1) % 3]}`, f)));
  /** How a face goes on from the edge between its corners a and b: 1 is up, -1 is down */
  const rise = (f: number, a: number, b: number) => Math.sign(cross(outs[f], sub(points[b], points[a]))[2]);

  // almost level undersides, as far as they are joined
  const seen = new Set<number>();
  for (let start = 0; start < faces.length; start++) {
    if (!level[start] || seen.has(start)) continue;
    const own = new Set([start]), held: [Vec, Vec][] = [];
    for (const f of own) faces[f].forEach((a, j) => {
      const b = faces[f][(j + 1) % 3], other = sides.get(`${b} ${a}`), begun = started.has(a) && started.has(b);
      if (started.has(a)) held.push([points[a], points[a]]);
      if (begun) held.push([points[a], points[b]]);
      else if (other !== undefined && level[other]) own.add(other);
      else if (other === undefined || rise(other, b, a) < 0 || Math.max(z(a), z(b)) < floor + DENT) held.push([points[a], points[b]]);
    });
    for (const f of own) seen.add(f);
    const corners = new Set([...own].flatMap((f) => faces[f]));
    const loose = [...own].flatMap((f) => beyond(faces[f].map((i) => points[i]), held)).filter((p) => p[2] > floor + BED);
    if (loose.length === 0) continue;
    const low = loose.reduce((a, b) => (b[2] < a[2] ? b : a)), along = alongOf(corners);
    // a long underside may hang only in one place, so its corners elsewhere do not count
    const across = acrossOf([...loose, ...[...corners].map((i) => points[i]).filter(closeTo(loose, 2 * REACH))]);
    // rounding leaves tiny faces that lean any way
    if (across <= 0.4) continue;
    const area = [...own].reduce((sum, f) => sum - outs[f][2] / 2, 0), what = area > 0.4 * along ? "patch" : "edge";
    found.push({ what, height: low[2] - floor, length: what === "edge" ? along : across, at: low });
  }

  // edges between two faces that both rise from them
  const next = new Map<number, number[]>();
  for (const [key, f] of sides) {
    const [a, b] = key.split(" ").map(Number), other = sides.get(`${b} ${a}`), way = sub(points[b], points[a]);
    if (a > b || other === undefined || (started.has(a) && started.has(b)) || z(a) < floor + DENT || Math.abs(way[2]) > LEVEL * Math.hypot(way[0], way[1])) continue;
    if (level[f] || level[other] || rise(f, a, b) <= 0 || rise(other, b, a) <= 0) continue;
    // one side may stand upright or face up, like that of a leaning blade. Above the bottom of a groove there is only air
    const apex = faces[other].find((i) => i !== a && i !== b)!;
    if (Math.min(outs[f][2], outs[other][2]) >= 0 || dot(outs[f], sub(points[apex], points[a])) >= 0) continue;
    for (const [from, to] of [[a, b], [b, a]]) next.set(from, [...(next.get(from) ?? []), to]);
  }
  const walked = new Set<number>();
  for (const first of next.keys()) {
    if (walked.has(first)) continue;
    const own = new Set([first]);
    let long = 0, low = first;
    for (const i of own) for (const j of next.get(i)!) { long += length(sub(points[i], points[j])) / 2; own.add(j); }
    for (const i of own) { walked.add(i); if (z(i) < z(low)) low = i; }
    // both ends are held, or the edge would be the lowest place
    if (long > 2 * REACH) found.push({ what: "edge", height: z(low) - floor, length: long, at: points[low] });
  }
  return found.sort((a, b) => a.height - b.height);
}

/** Tells whether a place lies within `reach` of one of these, seen from above */
function closeTo(places: Vec[], reach: number): (p: Vec) => boolean {
  const cells = new Map<string, Vec[]>(), cell = (x: number) => Math.floor(x / reach);
  for (const p of places) { const key = `${cell(p[0])} ${cell(p[1])}`, list = cells.get(key); if (list) list.push(p); else cells.set(key, [p]); }
  return ([x, y]) => [-1, 0, 1].some((i) => [-1, 0, 1].some((j) => cells.get(`${cell(x) + i} ${cell(y) + j}`)?.some((q) => Math.hypot(x - q[0], y - q[1]) <= reach)));
}

/** Places in a triangle that are further than `REACH` from all of these edges, seen from above */
function beyond(triangle: Vec[], held: [Vec, Vec][]): Vec[] {
  const from = ([a, b]: [Vec, Vec], [x, y]: Vec) => {
    const dx = b[0] - a[0], dy = b[1] - a[1], size = dx * dx + dy * dy, k = size === 0 ? 0 : Math.max(0, Math.min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / size));
    return Math.hypot(x - a[0] - k * dx, y - a[1] - k * dy);
  };
  const found: Vec[] = [];
  const look = (p: Vec[], near: [Vec, Vec][]) => {
    const middle = scale(add(add(p[0], p[1]), p[2]), 1 / 3), wide = Math.max(...p.map((a) => Math.hypot(a[0] - middle[0], a[1] - middle[1])));
    const away = near.map((edge) => from(edge, middle));
    // every place in the triangle is about as far from an edge as its middle, give or take `wide`
    if (away.some((d) => d + wide <= REACH)) return;
    const left = near.filter((_, i) => away[i] - wide <= REACH);
    if (left.length === 0) { found.push(...p); return; }
    if (wide < 0.15) { if (away.every((d) => d > REACH)) found.push(middle); return; }
    const sides = p.map((a, i) => length(sub(p[(i + 1) % 3], a))), i = sides.indexOf(Math.max(...sides));
    const [a, b, c] = [p[i], p[(i + 1) % 3], p[(i + 2) % 3]], half = scale(add(a, b), 0.5);
    look([a, half, c], left);
    look([half, b, c], left);
  };
  look(triangle, held);
  return found;
}
