// writes files with brepjs for the BloodCAD cases to read: node foreign.ts FOLDER
import { mkdirSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { box, compound, cut, cylinder, exportGlb, exportOBJ, exportSTL, exportThreeMF, fuse, mesh, translate, unwrap } from "brepjs/quick";

/** Facets of the files stay this close to the curves, in mm */
export const FOREIGN_CHORD = 0.005;
const fine = { tolerance: FOREIGN_CHORD, angularTolerance: 0.1 };

/** A plate with a hole and a round boss, away from the origin */
export const plate = (): any => translate(unwrap(fuse(
  unwrap(cut(box(40, 20, 5), cylinder(4, 9, { at: [12, 9, -2] }))),
  cylinder(6, 8, { at: [30, 10, 4] }),
)), [3, -7, 1]);
/** A wall as thin as one line of a nozzle */
export const wall = (): any => translate(box(0.4, 30, 12), [-10, 2, 0]);

/** One outline with every command of an SVG path that draws a curve */
export const PATH = "M2 3h20a6 4 0 0 1 6 4v8c0 5-4 8-9 7s-8 3-12 1Q1 22 2 14T2 9z";
/** A round hole for that outline */
export const HOLE = "m 10 11 a 3 3 0 1 0 6 0 a 3 3 0 1 0 -6 0 Z";
/** A second outline beside it */
export const TAB = "M 40 0 L 50 0 50 6 Q 45 12 40 6 Z";
export const DRAWING = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 30"><g><path d="${PATH}"/><path d="${HOLE}"/></g><path d="${TAB}"/></svg>`;

const entity = (kind: string, layer: string, ...pairs: [number, string | number][]) => [[0, kind], [8, layer], ...pairs];
/** A slot of loose lines and arcs, a hole in it, a bulged polyline beside it, and a circle on another layer */
export const OUTLINES = [
  [0, "SECTION"], [2, "ENTITIES"],
  ...entity("LINE", "cut", [10, 0], [20, 0], [11, 20], [21, 0]),
  ...entity("ARC", "cut", [10, 0], [20, 5], [40, 5], [50, 90], [51, 270]),
  ...entity("LINE", "cut", [10, 0], [20, 10], [11, 20], [21, 10]),
  ...entity("ARC", "cut", [10, 20], [20, 5], [40, 5], [50, 270], [51, 90]),
  ...entity("CIRCLE", "cut", [10, 6], [20, 5], [40, 2]),
  ...entity("CIRCLE", "notes", [10, 90], [20, 90], [40, 7]),
  ...entity("LWPOLYLINE", "cut", [90, 4], [70, 1], [10, 40], [20, 0], [10, 52], [20, 0], [42, 0.5], [10, 52], [20, 9], [10, 40], [20, 9]),
  [0, "ENDSEC"], [0, "EOF"],
].map(([code, value]) => `${code}\n${value}\n`).join("");

/** The name and the color that the 3MF file gives to the plate */
export const LABEL = "plate & boss";
export const COLOR = [255, 128, 0, 255];

/** The share of light of each color in the GLB file. The last number is opacity */
export const PLATE_LIGHT = [1, 0.25, 0, 1], BOSS_LIGHT = [0.02, 0.5, 0.9, 1];
/** Whether a face of the plate lies above its top at z = 6 */
export const onBoss = (made: any, group: { start: number; count: number }) =>
  Array.from(made.triangles.slice(group.start, group.start + group.count) as Uint32Array).some((v) => made.vertices[3 * v + 2] > 6 + 1e-6);

/** Every file under its name. The damaged ones must be refused */
export async function foreignFiles(): Promise<Record<string, Buffer>> {
  const stl = async (binary: boolean) =>
    Buffer.from(await (unwrap(exportSTL(compound([plate(), wall()]), { ...fine, binary })) as Blob).arrayBuffer());
  const triangles = mesh(plate(), fine);
  const obj = exportOBJ(triangles), bodies = await stl(true);
  const colors = new Map(triangles.faceGroups.map((group) => [group.faceId, COLOR.map((c) => c / 255) as [number, number, number, number]]));
  // GLB files are in meters. The boss has a color of its own, given as light and not as a screen shows it
  const inMeters = { ...triangles, vertices: triangles.vertices.map((x) => x / 1000) };
  const paints = new Map(triangles.faceGroups.map((group) => [group.faceId, { baseColor: onBoss(triangles, group) ? BOSS_LIGHT : PLATE_LIGHT }]));
  const scene = Buffer.from(exportGlb(inMeters, { materials: paints as any }));
  const archive = Buffer.from(exportThreeMF(triangles, { name: LABEL, unit: "inch", colors }));
  return {
    "two-bodies.stl": bodies,
    "two-bodies-text.stl": await stl(false),
    "cut-short.stl": bodies.subarray(0, 1000),
    "plate.obj": Buffer.from(obj),
    "bad-face.obj": Buffer.from(obj.replace(/^f .*$/m, "f 1 2 999999")),
    "plate-in-inches.3mf": archive,
    "cut-short.3mf": archive.subarray(0, archive.length / 2),
    "plate.glb": scene,
    "cut-short.glb": scene.subarray(0, scene.length / 2),
    "drawing.svg": Buffer.from(DRAWING),
    "outlines.dxf": Buffer.from(OUTLINES),
  };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const folder = process.argv[2];
  if (!folder) throw new Error("usage: node foreign.ts FOLDER");
  mkdirSync(folder, { recursive: true });
  for (const [name, bytes] of Object.entries(await foreignFiles())) writeFileSync(`${folder}/${name}`, bytes);
}
