// reads triangle meshes, checks what a slicer needs from them and compares them with exact shapes in brepjs
import {
  curvePointAt, exportSTL, getBounds, getEdges, getFaces, getSolids, isValid, measureCurvatureAt,
  measureLinearProps, measureSurfaceProps, measureVolumeProps, unwrap, uvBounds,
} from "brepjs/quick";
import { area, bounds, count, difference, point, volume, type Facts } from "./measure.ts";

export type Vec = [number, number, number];
/** Three corners in the order that the file gives them */
export type Triangle = [Vec, Vec, Vec];

const minus = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const along = (a: Vec, b: Vec, t: number): Vec => [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t];
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const size = ([a, b, c]: Triangle) => Math.hypot(...cross(minus(b, a), minus(c, a))) / 2;

/** Reads a binary STL file */
export function readStl(data: Buffer): Triangle[] {
  const length = data.length < 84 ? 0 : data.readUInt32LE(80);
  if (length === 0 || data.length !== 84 + length * 50) throw new Error("the STL file has no triangles or the wrong length");
  const corner = (at: number): Vec => [data.readFloatLE(at), data.readFloatLE(at + 4), data.readFloatLE(at + 8)];
  return Array.from({ length }, (_, i) => [corner(96 + i * 50), corner(108 + i * 50), corner(120 + i * 50)]);
}

/** Measures a mesh of any origin, where corners at the same place are one point */
export function inspect(triangles: Triangle[]) {
  /** Per edge, how many triangles use it, and how many more run one way than the other */
  const edges = new Map<string, { uses: number; turn: number }>();
  const low: Vec = [Infinity, Infinity, Infinity], high: Vec = [-Infinity, -Infinity, -Infinity];
  /** Leads from each point to another of the same surface, and in the end to one that stands for it */
  const next = new Map<string, string>();
  const top = (key: string): string => {
    let at = key;
    while (next.get(at) !== at) { const up = next.get(next.get(at)!)!; next.set(at, up); at = up; }
    return at;
  };
  // measuring from a corner of the mesh keeps the sums accurate far from the origin
  const origin = triangles[0]?.[0] ?? [0, 0, 0];
  let flat = 0, sum = 0, skin = 0, middle: Vec = [0, 0, 0];
  /** A point of each triangle, and six times the volume between the triangle and the origin */
  const wedges: [string, number][] = [];
  for (const triangle of triangles) {
    const keys = triangle.map(String);
    triangle.forEach((q, j) => {
      q.forEach((x, axis) => { low[axis] = Math.min(low[axis]!, x); high[axis] = Math.max(high[axis]!, x); });
      if (!next.has(keys[j]!)) next.set(keys[j]!, keys[j]!);
    });
    const own = size(triangle);
    if (own === 0) flat++;
    skin += own;
    for (let j = 0; j < 3; j++) {
      const [start, end] = [keys[j]!, keys[(j + 1) % 3]!];
      const key = start < end ? `${start}|${end}` : `${end}|${start}`;
      const edge = edges.get(key) ?? { uses: 0, turn: 0 };
      edge.uses++;
      edge.turn += start < end ? 1 : -1;
      edges.set(key, edge);
      next.set(top(start), top(end));
    }
    const [a, b, c] = triangle.map((q) => minus(q, origin)) as Triangle;
    const six = dot(a, cross(b, c));
    sum += six / 6;
    wedges.push([keys[0]!, six]);
    middle = along(middle, along(along(a, b, 1), c, 1), six / 24);
  }
  const uses = [...edges.values()];
  const rooms = new Map<string, number>();
  for (const [key, six] of wedges) rooms.set(top(key), (rooms.get(top(key)) ?? 0) + six);
  return {
    count: triangles.length,
    /** Edges of a single triangle, which leave a hole */
    open: uses.filter((e) => e.uses === 1).length,
    /** Edges of more than two triangles, which leave inside and outside unclear */
    crowded: uses.filter((e) => e.uses > 2).length,
    /** Edges between two triangles that face opposite ways */
    turned: uses.filter((e) => e.uses === 2 && e.turn !== 0).length,
    /** Triangles without an area */
    flat,
    /** Negative when the mesh faces in */
    volume: sum,
    area: skin,
    center: along(origin, middle, 1 / sum),
    box: [...low, ...high],
    /** Surfaces that do not hang together, where a sealed cavity counts as one */
    surfaces: [...next.keys()].filter((key) => next.get(key) === key).length,
    /** Those of them that face out, so without the cavities */
    bodies: [...rooms.values()].filter((six) => six > 0).length,
    /** Points - edges + triangles: 2 for each surface like a ball, less 2 for each tunnel */
    euler: next.size - edges.size + triangles.length,
  };
}

/** Spreads points evenly over the area of a mesh, the same ones every time */
export function spread(triangles: Triangle[], amount: number): Vec[] {
  const ends: number[] = [];
  let total = 0;
  for (const triangle of triangles) ends.push(total += size(triangle));
  let at = 0;
  return Array.from({ length: amount }, (_, i) => {
    const wanted = (i + 0.5) / amount * total;
    while (ends[at]! < wanted && at < ends.length - 1) at++;
    // steps of two irrational shares never line up with the triangles
    let u = (i * 0.7548776662) % 1, v = (i * 0.5698402910) % 1;
    if (u + v > 1) [u, v] = [1 - u, 1 - v];
    const [a, b, c] = triangles[at]!;
    return along(along(a, minus(b, a), u), minus(c, a), v);
  });
}

/** The nearest place of a triangle to a point, by the region of the triangle's plane that the point is over */
function squaredDistance(p: Vec, [a, b, c]: Triangle): number {
  const ab = minus(b, a), ac = minus(c, a), ap = minus(p, a), n = cross(ab, ac), most = dot(n, n);
  const v = dot(cross(ap, ac), n) / most, w = dot(cross(ab, ap), n) / most;
  // written so that a flat triangle, which divides by zero, falls through to its edges
  if (v >= 0 && w >= 0 && v + w <= 1) return dot(ap, n) ** 2 / most;
  let best = Infinity;
  for (const [from, to] of [[a, b], [b, c], [c, a]] as const) {
    const way = minus(to, from), all = dot(way, way);
    const t = all === 0 ? 0 : Math.min(1, Math.max(0, dot(minus(p, from), way) / all));
    const rest = minus(p, along(from, way, t));
    best = Math.min(best, dot(rest, rest));
  }
  return best;
}

/** The longest way from any of the points to the nearest place of a mesh */
export function farthest(points: Vec[], triangles: Triangle[]): number {
  const boxes = triangles.map((t) => [0, 1, 2].flatMap((axis) => {
    const all = t.map((q) => q[axis]!);
    return [Math.min(...all), Math.max(...all)];
  }));
  let worst = 0;
  for (const p of points) {
    let best = Infinity;
    for (let i = 0; i < triangles.length; i++) {
      const box = boxes[i]!;
      let least = 0;
      for (let axis = 0; axis < 3; axis++) least += Math.max(0, box[2 * axis]! - p[axis]!, p[axis]! - box[2 * axis + 1]!) ** 2;
      if (least < best) best = Math.min(best, squaredDistance(p, triangles[i]!));
    }
    worst = Math.max(worst, best);
  }
  return Math.sqrt(worst);
}

/** The largest gap in mm between facets and the curve they follow, unless a case states another one */
export const CHORD = 0.01;
/**
 * How far facets may be from surfaces of each kind, in chords, and the share of area that they may lose at 8 degrees per facet.
 * On a surface that curves both ways, such as a ball, the gaps along both curves add up
 */
const CURVED = {
  flat: { chords: 0, area: 0 },
  "one way": { chords: 1, area: 0.002 },
  "both ways": { chords: 2, area: 0.005 },
} as const;
/** Points for the distance in each direction */
const SAMPLES = 400;

/**
 * Finds the kind of the most curved face or edge, where a bend counts once it moves the surface by more than `least` mm.
 * It measures, because brepjs also keeps flat faces as free-form surfaces, for example after a shear
 */
function kindOf(faces: any[], edges: any[], across: number, least: number): keyof typeof CURVED {
  // uneven steps, so that a surface that repeats does not look the same at each of them
  const steps = [0.07, 0.23, 0.41, 0.62, 0.79, 0.94];
  // an arc with this curvature is `least` away from its chord, if it reaches across the whole part
  const bend = 8 * least / across ** 2;
  let most = 0, second = 0;
  for (const face of faces) {
    const { uMin, uMax, vMin, vMax } = uvBounds(face);
    for (const u of steps) for (const v of steps) {
      const { maxCurvature, minCurvature } = unwrap(measureCurvatureAt(face, uMin + (uMax - uMin) * u, vMin + (vMax - vMin) * v));
      const [low, high] = [Math.abs(maxCurvature), Math.abs(minCurvature)].sort((a, b) => a - b) as [number, number];
      most = Math.max(most, high);
      second = Math.max(second, low);
    }
  }
  if (second > bend) return "both ways";
  const straight = (edge: any) => {
    const from = curvePointAt(edge, 0) as Vec, way = minus(curvePointAt(edge, 1) as Vec, from), all = Math.hypot(...way);
    return all > least && steps.every((t) => Math.hypot(...cross(minus(curvePointAt(edge, t) as Vec, from), way)) / all <= least);
  };
  return most > bend || !edges.every(straight) ? "one way" : "flat";
}

/** An exact shape of brepjs with the measurements that a mesh of it must reach */
export async function exact(shape: any, chord: number) {
  const solids = getSolids(shape) as any[], faces = getFaces(shape) as any[], edges = getEdges(shape) as any[];
  if (solids.length === 0) throw new Error("the brepjs shape has no solid to compare");
  if (!isValid(shape)) throw new Error("the brepjs shape is not valid");
  const total = (parts: any[], props: (part: any) => any, what: string) => {
    let sum = 0, middle: Vec = [0, 0, 0];
    for (const part of parts) {
      const p: any = unwrap(props(part));
      sum += p[what];
      if (p.centerOfMass) middle = along(middle, p.centerOfMass, p[what]);
    }
    return { sum, middle: middle.map((x) => x / sum) };
  };
  const inside = total(solids, measureVolumeProps, "volume"), skin = total(faces, measureSurfaceProps, "area").sum;
  const b = getBounds(shape);
  const box = [b.xMin, b.yMin, b.zMin, b.xMax, b.yMax, b.zMax];
  // a file keeps 24 bits of each number
  const rounding = 1e-6 + Math.max(...box.map(Math.abs)) * 2 ** -23;
  const curved = kindOf(faces, edges, Math.hypot(b.xMax - b.xMin, b.yMax - b.yMin, b.zMax - b.zMin), rounding);
  const file = unwrap(await exportSTL(shape, { tolerance: chord / 10, angularTolerance: 0.1, binary: true })) as Blob;
  // brepjs leaves triangles with two equal corners at the poles of a sphere
  const fine = readStl(Buffer.from(await file.arrayBuffer())).filter((t) => new Set(t.map(String)).size === 3);
  const mesh = inspect(fine);
  if (mesh.open + mesh.crowded > 0) throw new Error("the brepjs mesh is not closed");
  return {
    facts: {
      volume: volume(inside.sum), area: area(skin), bounds: bounds(box), center: point(inside.middle),
      surfaces: count(mesh.surfaces), euler: count(mesh.euler),
    } satisfies Facts,
    fine,
    /** How far a right surface may be from the exact one, in mm */
    reach: rounding + CURVED[curved].chords * chord,
    rounding, curved,
    length: total(edges, measureLinearProps, "length").sum,
  };
}
export type Exact = Awaited<ReturnType<typeof exact>>;

/** Compares measurements of a mesh with the exact ones, allowing a surface that is off by `reach` everywhere */
export function compareFacts(got: Facts, want: Exact, reach = want.reach): string[] {
  const skin = want.facts.area.value as number;
  const loose = {
    Volume: reach * skin,
    Area: reach * want.length + CURVED[want.curved].area * skin,
    Bounds: reach,
    Point: reach,
  };
  return Object.entries(want.facts).flatMap(([fact, expected]) => {
    const wrong = got[fact] ? difference(got[fact], expected, loose) : "is missing";
    return wrong ? [`${fact} ${wrong}`] : [];
  });
}

/** Lists what a slicer would trip over in a mesh, and where it is another shape than the one in brepjs */
export function compareMesh(triangles: Triangle[], want: Exact): string[] {
  const mesh = inspect(triangles);
  const problems = (["open", "crowded", "turned"] as const).flatMap((what) => mesh[what] > 0 ? [`has ${mesh[what]} ${what} edges`] : []);
  if (mesh.flat > 0) problems.push(`has ${mesh.flat} flat triangles`);
  problems.push(...compareFacts({
    volume: volume(mesh.volume), area: area(mesh.area), bounds: bounds(mesh.box), center: point(mesh.center),
    surfaces: count(mesh.surfaces), euler: count(mesh.euler),
  }, want));
  // the fine mesh of brepjs is itself off by a tenth of that
  const allowed = want.reach + (want.reach - want.rounding) / 10;
  const out = farthest(spread(triangles, SAMPLES), want.fine), back = farthest(spread(want.fine, SAMPLES), triangles);
  if (!(out <= allowed)) problems.push(`has a place ${out.toFixed(6)} mm away from the brepjs shape`);
  if (!(back <= allowed)) problems.push(`leaves out a place of the brepjs shape by ${back.toFixed(6)} mm`);
  return problems;
}
