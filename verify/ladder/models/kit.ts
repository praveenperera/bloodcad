// short names for the brepjs calls that the reference models share
import type { Triangles } from "../mesh.ts";
import type { Vec } from "../vec.ts";
import { isFormula, type Formula } from "./formula.ts";
import { brep, once } from "./once.ts";

export type Shape = any;
const { unwrap } = brep;

/** A reference model: one shape, or several loose ones, for each file of its target */
export type Model<Flaw extends string = string> = {
  build: (flaw?: Flaw) => Record<string, Shape | Formula | Shape[]>;
  /** The mesh of the reference and the wrong versions, if the usual one would have too many triangles */
  fine?: Fineness;
  /** A mesh as coarse as the checker has to accept, for shapes where another one shows more than the usual */
  coarse?: Fineness;
  /** Wrong versions, each with every fact that has to catch it and no other. A star at the end stands for all facts that start like this */
  flaws: Record<Flaw, { what: string; caughtBy: string[] }>;
};
export const model = <Flaw extends string>(m: Model<Flaw>): Model => m as unknown as Model;

export const block = (low: Vec, high: Vec): Shape => brep.translate(brep.box(high[0] - low[0], high[1] - low[1], high[2] - low[2]), low);
export const rod = (radius: number, height: number, at: Vec = [0, 0, 0], axis: Vec = [0, 0, 1]): Shape => brep.cylinder(radius, height, { at, axis });
export const cone = (from: number, to: number, height: number, at: Vec = [0, 0, 0], axis: Vec = [0, 0, 1]): Shape => brep.cone(from, to, height, { at, axis });
/** What a drill leaves at the end of a hole: its tip starts at `at`, 118° wide, and points along `way` */
export const tip = (radius: number, at: Vec, way: Vec): Shape => cone(radius, 0, tipHeight(radius), at, way);
/** How far the tip of a drill reaches past the full width */
export const tipHeight = (radius: number): number => radius / Math.tan((59 * Math.PI) / 180);
export const ball = (radius: number, at: Vec = [0, 0, 0]): Shape => brep.sphere(radius, { at });
export const join = (first: Shape, ...rest: Shape[]): Shape => rest.reduce((a, b) => unwrap(brep.fuse(a, b)), first);
export const cut = (from: Shape, ...tools: Shape[]): Shape => tools.reduce((a, b) => unwrap(brep.cut(a, b)), from);
export const common = (a: Shape, b: Shape): Shape => unwrap(brep.intersect(a, b));
export const slide = (s: Shape, x: number, y: number, z: number): Shape => brep.translate(s, [x, y, z]);
export const spin = (s: Shape, degrees: number, axis: Vec = [0, 0, 1], at: Vec = [0, 0, 0]): Shape => brep.rotate(s, degrees, { at, axis });
export const flip = (s: Shape, normal: Vec, at: Vec = [0, 0, 0]): Shape => brep.mirror(s, { normal, at });
export const ring = (count: number, make: (i: number) => Shape): Shape[] => Array.from({ length: count }, (_, i) => spin(make(i), (360 * i) / count));

/** Narrows the end of a round hole by half a millimeter. It starts at `at`, runs out after 0.7 mm along `way`, and hangs over by no more than 36° */
export const lip = (radius: number, at: Vec, way: Vec = [0, 0, 1]): Shape => cut(rod(radius + 0.2, 0.7, at, way), cone(radius - 0.5, radius, 0.7, at, way));

/** An outline with straight sides, raised from z = `from` to `to` */
export const prism = once("prism", (points: [number, number][], from: number, to: number): Shape => {
  const pen = brep.draw(points[0]);
  for (const p of points.slice(1)) pen.lineTo(p);
  return (pen.close().sketchOnPlane("XY", from) as any).extrude(to - from);
});
/** The same outline in x and z, reaching from y = `from` to `to` */
export const prismY = (points: [number, number][], from: number, to: number): Shape => spin(prism(points, -to, -from), 90, [1, 0, 0]);
/** The same outline in y and z, reaching from x = `from` to `to` */
export const prismX = (points: [number, number][], from: number, to: number): Shape => spin(spin(prism(points, from, to), 90, [1, 0, 0]), 90);
/** A plate with rounded corners around x = y = 0 */
export const plate = once("plate", (x: number, y: number, radius: number, from: number, to: number): Shape => (brep.drawRoundedRectangle(x, y, radius).sketchOnPlane("XY", from) as any).extrude(to - from));
/** An outline of radius and height, turned around z */
export const lathe = once("lathe", (points: [number, number][]): Shape => {
  const pen = brep.draw(points[0]);
  for (const p of points.slice(1)) pen.lineTo(p);
  return (pen.close().sketchOnPlane("XZ") as any).revolve([0, 0, 1], { origin: [0, 0, 0] });
});
/** A screw thread on the outside of `radius`, or pointing inward from it. `root` and `crest` are the widths of the ridge at its foot and top */
export const ridge = (o: { radius: number; pitch: number; height: number; depth: number; root: number; crest: number; inward?: boolean; from: number }): Shape =>
  slide(unwrap(brep.thread({
    // brepjs measures the foot 0.3 mm inside the wall, where the slanted sides are further apart
    radius: o.radius, pitch: o.pitch, height: o.height, depth: o.depth, toothHalfWidth: o.root / 2 + (((o.root - o.crest) / 2) * 0.3) / o.depth, crest: o.crest / 2, inward: o.inward ?? false,
    // brepjs joins the sections with straight pieces, so there have to be enough to stay within 0.045 mm of the curve
    sectionsPerTurn: Math.ceil(Math.PI / Math.acos(1 - 0.045 / o.radius)),
  })), 0, 0, o.from);
/** Rounds the edges that `pick` says yes to */
export function round(s: Shape, radius: number, pick?: (middle: Vec, edge: Shape) => boolean): Shape {
  const edges = brep.getEdges(s).filter((e: any) => !pick || pick(brep.curvePointAt(e, 0.5) as Vec, e));
  if (edges.length === 0) throw new Error("no edge to round");
  return unwrap(brep.fillet(s, edges as any, radius));
}

/** The limits given to the mesher. It keeps flat pieces within half of `off` millimeters of the true surface, and lets them turn by `turn` radians */
export type Fineness = { off: number; turn: number };
export const FINE: Fineness = { off: 0.02, turn: 0.15 };
/** The coarsest mesh that a delivered part may have, 0.05 mm off */
export const COARSE: Fineness = { off: 0.1, turn: 1.5 };

/** The kernel keeps the finest mesh it ever made of a face, and other shapes may share that face, so each mesh gets a copy */
const meshOf = once("mesh", (s: Shape, off: number, turn: number) => brep.mesh(unwrap(brep.clone(s)), { tolerance: off, angularTolerance: turn, cache: false }));

/** The triangles of one file, which may hold several loose shapes */
export function trianglesOf(shapes: Shape | Formula | Shape[], { off, turn }: Fineness = FINE): Triangles {
  // the kernel stays within half of `off`, and so does a formula
  if (isFormula(shapes)) return shapes.mesh(off / 2);
  const meshes = (Array.isArray(shapes) ? shapes : [shapes]).map((s) => meshOf(s, off, turn));
  const out = new Float64Array(meshes.reduce((sum, m) => sum + m.triangles.length * 3, 0));
  let at = 0;
  for (const m of meshes) for (const corner of m.triangles) for (let k = 0; k < 3; k++) {
    // each face has its own copy of a corner, and only near zero is their tiny difference more than the file rounds off
    const x = m.vertices[corner * 3 + k];
    out[at++] = Math.abs(x) < 1e-9 ? 0 : Math.fround(x);
  }
  return out;
}

export { brep };
