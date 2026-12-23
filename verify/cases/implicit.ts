import {
  box, cone, cut, cylinder, DEG2RAD, fuse, intersect, latticeInfillShape, offsetShape, pointsInside, repairMesh, rotate, scale, sdfBox, sdfCapsule, sdfCone, sdfCylinder, sdfFieldAxialRamp,
  sdfFieldClamp, sdfFieldConst, sdfFieldFromSdf, sdfFieldRadialRamp, sdfLattice, sdfPlane, sdfRoundedBox, sdfSphere, sdfStrutLattice, sdfSweep, sdfTorus,
  shapeToMeshInput, shellShape, sphere, torus, tpmsLattice, translate, unwrap, voxelBooleanFieldShapes, voxelBooleanShapes, windingNumbers,
} from "brepjs/quick";
import { distance, flag, type Facts } from "../measure.ts";
import { builds, refuses, refusesAlone, single, type Cases } from "../harness.ts";
import { likeEngine, likeShape, startEngine, type Room } from "../voxel.ts";

/** One file, compared with a mesh of the voxel engine and with the exact shape if brepjs has one */
const like = (make: () => any, room: Room, shape?: () => unknown, near = EXACT) => builds(() => ({
  files: { "part.stl": async (bytes) => [...await likeEngine(make, room)(bytes), ...shape ? await likeShape(shape, near)(bytes) : []] },
}));
const grid = { resolution: 40 }, fine = { resolution: 60 };
/** A shape given by its distance, with 40 cells along its longest side like in BloodCAD */
const built = (sdf: () => any, room: Room, shape?: () => unknown, near?: Room) =>
  like(() => (unwrap(sdf().rasterize(grid)) as any).contour(), room, shape, near);
const engine = async (make: () => unknown) => { await startEngine(); return make(); };

/** Flat sides and gentle curves agree to a small part of a cell, which is about half a mm */
const SMOOTH: Room = { surface: 0.08, volume: 0.015, area: 0.02 };
/** Both libraries round sharp edges, and the voxel engine takes off more than BloodCAD */
const SHARP: Room = { surface: 0.65, volume: 0.03, area: 0.065 };
/** BloodCAD rounds edges by up to 0.9 of a cell */
const EXACT: Room = { surface: 0.45, volume: 0.015, area: 0.045 };

const ball = (r: number): any => unwrap(sdfSphere(r));
const block = (): any => unwrap(sdfBox(8, 6, 4));
const slab = (): any => box(16, 12, 8, { centered: true });
const knob = (): any => sphere(3.2, { at: [7.5, 1, 0.3] });
const bump = () => ball(3.2).translate(7.5, 1, 0.3);
const level = (value: number): any => unwrap(sdfFieldConst(value));
const arc = (degrees: number, steps: number, last: number) => Array.from({ length: last }, (_, k): [number, number, number] =>
  [8 * Math.cos(k / steps * degrees * DEG2RAD), 8 * Math.sin(k / steps * degrees * DEG2RAD), 0]);
const filled = (kind: "gyroid" | "schwarzP" | "diamond"): any => unwrap(sdfLattice(kind, level(8), level(1.6)));
const room = { min: [-10, -8, -6] as [number, number, number], max: [10, 8, 6] as [number, number, number] };

const part = (): any => unwrap(cut(box(20, 16, 10, { centered: true }), cylinder(4, 14, { at: [2, 1, -7] })));
const tool = (): any => sphere(6, { at: [8, 5, 3] });
const solid = () => unwrap(shapeToMeshInput(box(14, 12, 10, { centered: true })));

export default {
  "sphere": single(() => sphere(5, { at: [1, 2, 3] })),
  "torus": single(() => torus(8, 3)),
  "grown-sphere": single(() => sphere(5)),
  "box": built(block, SHARP, slab),
  "rounded-box": built(() => unwrap(sdfRoundedBox(8, 6, 4, 2)), SMOOTH),
  "cylinder": built(() => unwrap(sdfCylinder(5, 16)), SHARP, () => cylinder(5, 16, { centered: true })),
  "cone": built(() => unwrap(sdfCone(6, 14)), SHARP, () => cone(6, 0, 14, { at: [0, 0, -7] })),
  "capsule": built(() => unwrap(sdfCapsule([-6, -2, 0], [5, 3, 4], 3)), SMOOTH),
  "half-space": built(() => block().intersection(unwrap(sdfPlane([0, 0.6, 0.8], 0.8))), SHARP),
  "open-sweep": built(() => unwrap(sdfSweep(arc(180, 24, 25), ball(2))), SHARP),
  "closed-sweep": built(() => unwrap(sdfSweep(arc(360, 48, 48), ball(2), { closed: true })), SMOOTH),
  "union": built(() => block().union(bump()), SHARP, () => unwrap(fuse(slab(), knob()))),
  "intersection": built(() => block().intersection(bump()), SHARP, () => unwrap(intersect(slab(), knob()))),
  "difference": built(() => block().difference(bump()), SHARP, () => unwrap(cut(slab(), knob()))),
  "smooth-union": built(() => block().smoothUnion(bump(), 2), SHARP),
  "smooth-intersection": built(() => block().smoothIntersection(bump(), 2), SHARP),
  "smooth-difference": built(() => block().smoothDifference(bump(), 2), SHARP),
  "smooth-union-by-a-ramp": built(() => block().smoothUnionField(bump(), unwrap(sdfFieldAxialRamp(2, -4, 4, 0.5, 4))), SHARP),
  "offset": built(() => block().offset(1.5), SMOOTH),
  "offset-by-a-radial-ramp": built(() => block().offsetField(unwrap(sdfFieldRadialRamp([0, 0, 0], 2, 2, 8, 0, 1.5))), SHARP),
  "onion": built(() => ball(6).onion(0.8), SMOOTH),
  "onion-by-a-clamped-distance": built(() =>
    ball(6).shellField(unwrap(sdfFieldClamp(unwrap(sdfFieldFromSdf(ball(2).translate(6, 0, 0), 0.2, 0.5)), 0.6, 1.6))), SMOOTH),
  "moved-turned-and-scaled": built(() => block().scale(1.5).rotate(1, 2, 2, 35 * DEG2RAD).translate(3, -4, 5), SHARP,
    () => translate(rotate(scale(slab(), 1.5), 35, { axis: [1, 2, 2] }), [3, -4, 5]), { surface: 0.6, volume: 0.015, area: 0.045 }),
  "gyroid": built(() => filled("gyroid").intersection(ball(9)), SHARP),
  "schwarz-p": like(() => unwrap(tpmsLattice(room, { type: "schwarzP", period: 8, thickness: 1.6, ...fine })), SHARP),
  "diamond": like(() => unwrap(tpmsLattice(room, { type: "diamond", period: 8, thickness: 1.6, ...fine })), SHARP),
  "graded-gyroid": like(() => (unwrap(unwrap(sdfLattice("gyroid", level(10), unwrap(sdfFieldAxialRamp(2, -6, 6, 1.4, 2.4))))
    .intersection(unwrap(sdfBox(10, 8, 6))).rasterizeIn(room, fine)) as any).contour(), SHARP),
  "struts": built(() => (unwrap(sdfStrutLattice(5, level(1))) as any).intersection(ball(9)), SHARP),
  "lattice-in-a-solid": like(() => unwrap(latticeInfillShape(part(), { type: "gyroid", period: 8, thickness: 1.6, ...grid })), SHARP),
  "voxel-union": like(() => unwrap(voxelBooleanShapes(part(), tool(), "union", grid)), SHARP, () => unwrap(fuse(part(), tool()))),
  "voxel-intersection": like(() => unwrap(voxelBooleanShapes(part(), tool(), "intersection", grid)), SHARP, () => unwrap(intersect(part(), tool()))),
  "voxel-difference": like(() => unwrap(voxelBooleanShapes(part(), tool(), "difference", grid)), SHARP, () => unwrap(cut(part(), tool()))),
  "offset-solid-outward": like(() => unwrap(offsetShape(part(), 1.5, grid)), SHARP),
  "offset-solid-inward": like(() => unwrap(offsetShape(part(), -1, grid)), SHARP),
  "shelled-solid": like(() => unwrap(shellShape(part(), 1.2, grid)), SHARP),
  "chained-field": like(() => (unwrap(voxelBooleanFieldShapes(part(), tool(), "union", { ...grid, padding: 6 })) as any)
    .offset(1).reinit().shell(1.2).contour(), { ...SHARP, surface: 0.8 }),
  "repaired-hole": like(() => {
    const { vertices, triangles } = solid();
    return unwrap(repairMesh({ vertices, triangles: triangles.slice(3) }, grid));
  }, SHARP),
  "winding-numbers": builds(() => engine(() => {
    const places = new Float32Array([0, 0, 0, 6, 5, 4, 8, 0, 0, 0, 0, 12, -6.5, 5.5, -4.5]);
    const turns = unwrap(windingNumbers(solid(), places)) as Float32Array, inside = unwrap(pointsInside(solid(), places)) as any;
    const values: Facts = {};
    for (let k = 0; k < 5; k++) { values[`turns-${k}`] = distance(turns[k]!); values[`inside-${k}`] = flag(Boolean(inside[k])); }
    return { values };
  }) as any, { loose: { Distance: 1e-5, why: "brepjs counts with 32-bit numbers" } }),
  "sphere-without-radius": refusesAlone(/\.BadSize$/, "brepjs returns a shape without a volume", () => engine(() => sdfSphere(0))),
  "grid-too-large": refuses(/\.TooManySamples$/, /./, () => engine(() => ball(5).rasterize({ resolution: 900 }))),
  "offset-that-leaves-nothing": refuses(/\.Nothing$/, /./, () => engine(() => offsetShape(part(), -6, grid))),
  "half-space-without-bounds": refusesAlone(/\.Unbounded$/, "brepjs cuts the endless shape off at a place of its own", () => engine(() => (unwrap(sdfPlane([0, 0.6, 0.8], 0.8)) as any).rasterize(grid))),
  "clamp-turned-around": refuses(/\.BadRange$/, /./, () => engine(() => sdfFieldClamp(level(1), 2, 1))),
} satisfies Cases;
