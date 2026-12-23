import {
  box, compound, cut, cylinder, draw, drawEllipse, drawingToSketchOnPlane, drawRoundedRectangle, exportSTL, exportThreeMF, extrude, face, fillet, getBounds, importDXF, importGLB, importOBJ, importSTL, importSVG,
  importSVGPathD, importThreeMF, measureArea, measureVolume, mesh, rotate, scale, sketchExtrude, translate, unwrap,
} from "brepjs/quick";
import { builds, meshOf, refuses, refusesAlone, single, type Cases } from "../harness.ts";
import { area, count, text } from "../measure.ts";
import { BOSS_LIGHT, COLOR, DRAWING, FOREIGN_CHORD, foreignFiles, LABEL, onBoss, PATH, plate, PLATE_LIGHT, wall } from "../foreign.ts";
import { apply, parse3mf, parseZip, tags } from "../threemf.ts";
import { CHORD, exact, readStl, type Triangle, type Vec } from "../mesh.ts";
import { stepOf } from "../step.ts";

const extruded = (drawing: any, height: number): any => sketchExtrude(drawingToSketchOnPlane(drawing, "XY") as any, height);

/** Reads the triangles of an OBJ file by themselves, without the reader of brepjs */
function readObj(bytes: Buffer): Triangle[] {
  const lines = bytes.toString().split("\n").map((line) => line.trim().split(/\s+/));
  const points = lines.filter(([word]) => word === "v").map((line) => line.slice(1, 4).map(Number) as Vec);
  return lines.filter(([word]) => word === "f").map((line) => line.slice(1).map((corner) => points[parseInt(corner) - 1]!) as Triangle);
}
/** Reads the triangles of a text STL file by themselves */
function readStlText(bytes: Buffer): Triangle[] {
  const corners = [...bytes.toString().matchAll(/vertex\s+(\S+)\s+(\S+)\s+(\S+)/g)].map((m) => [Number(m[1]), Number(m[2]), Number(m[3])] as Vec);
  return Array.from({ length: corners.length / 3 }, (_, i) => corners.slice(i * 3, i * 3 + 3) as Triangle);
}
/** Reads the triangles of every placed object of a 3MF file by themselves */
function read3mf(bytes: Buffer): Triangle[] {
  const { objects, items, unit } = parse3mf(bytes, "the file");
  if (unit !== "millimeter") throw new Error(`the unit is ${unit}`);
  const place = ({ id, transform }: { id: string; transform: number[] }): Triangle[] => {
    const { mesh, components } = objects.get(id)!;
    const own = mesh ? mesh.triangles.map((t) => t.map((i) => mesh.points[i]!) as Triangle) : components.flatMap(place);
    return own.map((t) => t.map((p) => apply(transform, p)) as Triangle);
  };
  return items.flatMap(place);
}
/** The area in each material of a 3MF file with one mesh, whoever wrote it */
function paintedAreas(bytes: Buffer): Map<string, number> {
  const areas = new Map<string, number>(), names: string[] = [], points: Vec[] = [];
  let whole = "";
  for (const { name, attributes: a, open } of tags(parseZip(bytes, "the file").get("3D/3dmodel.model")!.toString())) {
    if (!open) continue;
    // brepjs adds the opacity to a color
    if (name === "base") names.push(`${a.name} ${a.displaycolor!.slice(0, 7).toUpperCase()}`);
    if (name === "object") whole = names[Number(a.pindex)] ?? "none";
    if (name === "vertex") points.push([Number(a.x), Number(a.y), Number(a.z)]);
    if (name === "triangle") {
      const [p, q, r] = [a.v1, a.v2, a.v3].map((v) => points[Number(v)]!) as Triangle;
      const [u, v] = [q, r].map((to) => to.map((x, i) => x - p[i]!)) as [Vec, Vec];
      const area = Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
      const key = a.p1 === undefined ? whole : names[Number(a.p1)]!;
      areas.set(key, (areas.get(key) ?? 0) + area);
    }
  }
  return areas;
}
/** Checks a file with a reader of its own and with the import of brepjs, which must make a solid of the same size */
const bothWays = (read: (bytes: Buffer) => Triangle[], load: (file: Blob) => Promise<any>, shape: any) => async (bytes: Buffer) => {
  const loaded: any = unwrap(await load(new Blob([new Uint8Array(bytes)])));
  const size = (of: any) => { const b = getBounds(of); return [unwrap(measureVolume(of) as any) as number, b.xMin, b.yMin, b.zMin, b.xMax, b.yMax, b.zMax]; };
  const got = size(loaded), want = size(shape), { facts } = await exact(shape, 0.01);
  const room = [0.01 * (facts.area.value as number), ...Array(6).fill(0.011)];
  return [
    ...await meshOf(read, shape)(bytes),
    ...got.flatMap((x, i) => Math.abs(x - want[i]!) <= room[i]! ? [] : [`imports into brepjs with ${x} in place of ${want[i]}`]),
  ];
};

const boss = () => translate(extruded(drawRoundedRectangle(30, 18, 4).translate(12, -5).cut(drawEllipse(5, 3).translate(9, -4)), 6), [0, 0, 2]);
/** Extrudes a closed wire by 2, less the wires inside it */
const up = (outline: any, holes: any[] = []): any => unwrap(extrude(unwrap(face(outline, holes)), 2));
const wire = (outline: any) => outline.sketchOnPlane("XY").wire;
const foreign = await foreignFiles();
const file = (name: string) => new Blob([new Uint8Array(foreign[name]!)]);
/** Shares of light as the numbers from 0 to 255 that a screen takes */
const screen = (light: readonly number[]) => light.slice(0, 3).map((x) => Math.round(255 * (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055))).join(" ");
const curved = { chord: FOREIGN_CHORD };
/** Extrudes the outlines of `outlines.dxf`: a slot, the hole in it and a tab */
const fromDxf = async () => {
  const [slot, hole, tab] = unwrap(await importDXF(file("outlines.dxf"), { layer: "cut" }));
  return { parts: { "outline-1": up(slot, [hole]), "outline-2": up(tab) } };
};

/** The facts of a shape with one body, whose facets may be off by the chord */
const stepLike = (shape: any) => stepOf({ solids: 1, volume: unwrap(measureVolume(shape)) as number, slack: CHORD * (unwrap(measureArea(shape)) as number) });
/** A plate of 20 by 20 by 5 mm less some volume, and its number of faces */
const pierced = (less: number, faces?: number) => stepOf({ solids: 1, faces, volume: 2000 - less, box: [0, 0, 0, 20, 20, 5] });

export default {
  "stl-box": builds(() => ({ files: { "box.stl": async (bytes) => [
    ...await meshOf(readStl, box(2, 4, 6, { centered: true }))(bytes),
    ...(readStl(bytes).length === 12 ? [] : ["does not have two triangles per side"]),
  ] } })),
  "stl-ellipse": builds(() => ({ files: { "ellipse.stl": meshOf(readStl, extruded(drawEllipse(8, 5), 3), 0.001) } })),
  // facets of 2 degrees follow the flat sides of the ellipse, where it bends like a circle of 12.8 mm, to 0.002 mm
  "stl-fine-angle": builds(() => ({ files: { "ellipse.stl": meshOf(readStl, extruded(drawEllipse(8, 5), 3), 0.002) } })),
  "stl-two-parts": builds(() => {
    const part = extruded(drawRoundedRectangle(4, 3, 1), 1);
    return { files: { "both.stl": meshOf(readStl, compound([part, translate(rotate(part, 90, { axis: [0, 1, 0] }), [10, 0, 0])])) } };
  }),
  "stl-without-tolerance": refuses(/\.BadTolerance$/, /STL_FILE_READ_ERROR/, async () => unwrap(await exportSTL(cylinder(1, 1), { tolerance: 0, angularTolerance: 0.5 }))),
  "stl-text": builds(() => ({ files: { "boss.stl": bothWays(readStlText, importSTL, boss()) } })),
  "obj": builds(() => ({ files: { "boss.obj": bothWays(readObj, importOBJ, boss()) } })),
  // the finished object stands in the middle of a bed of 100 by 100 mm. brepjs cannot open the file itself,
  // because it does not read compressed archives
  "threemf": builds(() => ({ files: { "assembly.3mf": meshOf(read3mf, translate(boss(), [38, 55, -2])) } })),
  "threemf-colors": builds(async () => {
    const made = mesh(box(4, 5, 6));
    const inks = { black: { name: "Black & matte", displayColor: [0, 0, 0, 1] }, red: { name: "Red PLA", displayColor: [1, 0, 0, 1] }, blue: { name: "Blue PLA", displayColor: [0, 0, 1, 1] } } as const;
    // the top is red and the side at x = 4 is blue
    const on = (group: { start: number; count: number }, axis: number, at: number) =>
      Array.from(made.triangles.slice(group.start, group.start + group.count)).every((v) => Math.abs(made.vertices[3 * v + axis]! - at) < 1e-9);
    const materials = new Map(made.faceGroups.map((g) => [g.faceId, on(g, 2, 6) ? inks.red : on(g, 0, 4) ? inks.blue : inks.black]));
    const want = paintedAreas(Buffer.from(exportThreeMF(made, { materials: materials as any })));
    return { files: { "assembly.3mf": (bytes) => {
      const got = paintedAreas(bytes);
      if (want.size !== 3) return [`needs three materials from brepjs, which gave ${want.size}`];
      return [...new Set([...want.keys(), ...got.keys()])].flatMap((key) => Math.abs((got.get(key) ?? 0) - (want.get(key) ?? 0)) < 1e-6 ? [] : [`has ${got.get(key)} mm2 in ${key} in place of ${want.get(key)}`]);
    } } };
  }),
  "mesh": builds(() => {
    const { normals, triangles } = mesh(box(2, 4, 6, { centered: true }));
    // every corner of a triangle of a box has the normal of its side
    const facing = (axis: number, sign: number) => count(Array.from(triangles).filter((v, i) => i % 3 === 0 && normals[v * 3 + axis]! * sign > 0.999999).length);
    return { values: {
      "triangles": count(triangles.length / 3),
      "facing x": facing(0, 1), "facing against x": facing(0, -1),
      "facing y": facing(1, 1), "facing against y": facing(1, -1),
      "facing z": facing(2, 1), "facing against z": facing(2, -1),
    } };
  }),
  "read-stl": builds(() => ({ parts: { "body-1": plate(), "body-2": wall() } }), curved),
  "read-stl-text": builds(() => ({ parts: { "body-1": plate(), "body-2": wall() } }), curved),
  "read-stl-cut-short": refuses(/\.WrongLength/, /Failed to load STL/, () => importSTL(file("cut-short.stl"))),
  "read-obj": builds(() => ({ parts: { "body-1": plate() } }), curved),
  "read-obj-bad-face": refusesAlone(/\.Missing/, "a face names a point that the file does not have, and brepjs leaves the face out",
    () => importOBJ(file("bad-face.obj"))),
  "read-3mf": builds(() => ({
    parts: { "body-1": scale(plate(), 25.4) },
    // brepjs writes a list of colors, which has no names in 3MF. The last number is opacity, which is not read
    values: { name: text(LABEL), color: text(COLOR.slice(0, 3).join(" ")), material: text("none") },
  }), { chord: FOREIGN_CHORD * 25.4 }),
  "read-3mf-cut-short": refuses(/\.BadArchive$/, /3MF archive/, () => importThreeMF(file("cut-short.3mf"))),
  // brepjs cannot open the file itself, as its core has no reader for it
  "read-glb": builds(() => {
    const made = mesh(plate(), { tolerance: FOREIGN_CHORD, angularTolerance: 0.1 });
    const areas = { boss: 0, plate: 0 };
    for (const group of made.faceGroups) for (let i = group.start; i < group.start + group.count; i += 3) {
      const [a, b, c] = [0, 1, 2].map((k) => Array.from(made.vertices.slice(3 * made.triangles[i + k]!, 3 * made.triangles[i + k]! + 3)) as [number, number, number]);
      const [u, v] = [b!.map((x, k) => x - a![k]!), c!.map((x, k) => x - a![k]!)] as [number[], number[]];
      areas[onBoss(made, group) ? "boss" : "plate"] += Math.hypot(u[1]! * v[2]! - u[2]! * v[1]!, u[2]! * v[0]! - u[0]! * v[2]!, u[0]! * v[1]! - u[1]! * v[0]!) / 2;
    }
    return { parts: { "body-1": plate() }, values: { "area of the boss": area(areas.boss), "area of the plate": area(areas.plate), "color of the boss": text(screen(BOSS_LIGHT)), color: text(screen(PLATE_LIGHT)) } };
  }, curved),
  "read-glb-cut-short": refuses(/\.WrongLength/, /import GLB/, () => importGLB(file("cut-short.glb"))),
  "svg-path": single(() => up(wire(unwrap(importSVGPathD(PATH))))),
  "svg-path-empty": refuses(/\.Empty$/, /no curves/, () => importSVGPathD("")),
  "svg-path-arc-cut-short": refuses(/\.(Truncated|BadNumber|BadSyntax)/, /no curves/, () => importSVGPathD("M 0 0 A 5 5 0 0 1 10")),
  "svg": builds(() => {
    const [outline, hole, tab] = unwrap(importSVG(DRAWING)).map(wire);
    return { parts: { "outline-1": up(outline, [hole]), "outline-2": up(tab) } };
  }),
  "svg-without-paths": refuses(/\.Empty$/, /No <path>/, () => importSVG("<svg></svg>")),
  "dxf": builds(() => fromDxf()),
  "dxf-missing-layer": refusesAlone(/\.Empty$/,
    "nothing is on the layer, and brepjs returns an empty list", () => importDXF(file("outlines.dxf"), { layer: "no such layer" })),
  "step": builds(() => ({ files: { "boss.step": stepLike(boss()) } })),
  // the top, the bottom and two sides of the slab change their color in the middle, so its 6 sides are 10 faces
  "step-parts": builds(() => ({ files: { "parts.step": stepOf({ solids: 3, faces: 22, volume: 800 + 2 * 160, area: 960 + 2 * 192, box: [0, -10, 0, 34, 20, 12] }) } })),
  // the arm of 10 by 4 by 2 mm hangs down from z = 50, and the peg is 100 mm along it
  "step-assembly": builds(() => ({ files: { "machine.step": stepOf({ solids: 2, faces: 12, volume: 80 + 6, area: 136 + 22, box: [0, 0, -50, 3, 4, 50] }) } })),
  "step-hollows": builds(() => ({ files: { "hollows.step": stepOf({ solids: 2, faces: 30, volume: 27000 - 1000 - 125 - 27 + 8, area: 5400 + 600 + 150 + 54 + 24, box: [0, 0, 0, 30, 30, 30] }) } })),
  "step-touching": builds(() => ({ files: {
    "holes.step": stepOf({ solids: 1, volume: 700, area: 960 - 100 + 80 }),
    "pockets.step": stepOf({ solids: 1, volume: 800 - 25 - 37.5, area: 960 + 20 + 30 }),
    "rim.step": stepOf({ solids: 1, volume: 775, area: 960 + 10 + 10 * Math.SQRT2 }),
    "edge.step": stepOf({ solids: 2, faces: 12, volume: 16, area: 48 }),
    "tips.step": stepOf({ solids: 2, volume: 2 * 15 * Math.PI, slack: 2 * CHORD * 60 }),
  } })),
  // the cut that makes the narrowest slit joins places so close to each other, which adds two facets to the solid
  "step-slits": builds(() => ({ files: {
    "slit-3.step": pierced(0.05, 10), "slit-4.step": pierced(0.005, 10), "slit-5.step": pierced(0.0025),
    "gap-3.step": pierced(0.025, 10), "gap-4.step": pierced(0.0025, 10), "gap-5.step": pierced(0.00125, 10),
    "wall-3.step": pierced(500, 14), "wall-4.step": pierced(500, 14), "wall-5.step": pierced(500, 14),
  } })),
  "step-slanted-hole": builds(() => {
    const wedge = sketchExtrude(drawingToSketchOnPlane(draw([0, 0]).lineTo([30, 0]).lineTo([30, 10]).lineTo([0, 25]).close(), "XY") as any, 20);
    const bored = unwrap(cut(wedge as any, cylinder(4, 100, { at: [12, 5, 10], axis: [0, 1, 0], centered: true })));
    return { files: { "wedge.step": stepLike(unwrap(cut(bored as any, cylinder(2.5, 200, { at: [12, 8, 10], axis: [1, 0.3, 0.2], centered: true })))) } };
  }),
  "step-rounds": builds(() => ({ files: { "rounds.step": stepLike(unwrap(fillet(box(20, 30, 10), 3))) } })),
  "step-long-triangles": builds(() => ({ files: {
    "disc.step": stepLike(unwrap(cut(cylinder(200, 0.2), cylinder(0.05, 1, { at: [199.9, 0, -0.4] })))),
    "needle.step": stepOf({ solids: 1, faces: 5, volume: 0.09 }),
  } })),
  // 1000 mm3 but for the hollow
  "step-askew-specks": builds(() => ({ files: {
    "speck-5.step": stepOf({ solids: 1, faces: 12, volume: 1000, area: 600 }), "speck-6.step": stepOf({ solids: 1, faces: 12, volume: 1000, area: 600 }),
  } })),
} satisfies Cases;
