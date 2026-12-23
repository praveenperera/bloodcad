import {
  box, chamfer, cone, cut, cutAll, cylinder, DEG2RAD, draw, drawCircle, drawEllipse, drawingToSketchOnPlane, edgeFinder, ellipsoid, extrude, fillet, fuse, fuseAll,
  getBounds, intersect, loft, polyhedron, revolve, rotate, sketchExtrude, sketchRevolve, sphere, torus, translate, unwrap, type Drawing,
} from "brepjs/quick";
import { refuses, refusesAlone, single, type Cases } from "../harness.ts";

const tee = () => draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([1, 3]).lineTo([0, 3]).close();
const sketch = (drawing: Drawing, plane: "XY" | "YZ" | "XZ", at: number): any => drawingToSketchOnPlane(drawing, plane, at);
const crossed = () => {
  const a = box(4, 4, 4, { centered: true });
  return [a, translate(rotate(a, 45, { axis: [0, 0, 1] }), [2, 0, 1])] as const;
};
const square = (low: number, high: number) => draw([low, low]).lineTo([high, low]).lineTo([high, high]).lineTo([low, high]).close();
const lofted = (low: Drawing, high: Drawing) => unwrap(loft([sketch(low, "XY", 0).wire, sketch(high, "XY", 3).wire], { ruled: true }));
const wedge = () => sketch(draw([2, 0]).lineTo([5, 0]).lineTo([4, 3]).close(), "XZ", 0);
const slab = () => box(6, 4, 2, { centered: true });
const edge = (shape: any) => edgeFinder().inDirection("Y").atDistance(0, [3, 0, 1]).findAll(shape);

export default {
  "extrude-down": single(() => sketchExtrude(sketch(tee(), "XY", 1), -2)),
  "extrude-sideways": single(() => sketchExtrude(sketch(tee(), "YZ", 3), 2)),
  "box-from-its-corner": single(() => box(1, 2, 3)),
  "box-around-a-point": single(() => box(1, 2, 3, { at: [5, 6, 7] })),
  "cylinder": single(() => cylinder(2, 5)),
  "leaning-cylinder": single(() => cylinder(2, 5, { at: [1, 2, 3], axis: [1, 2, 2], centered: true })),
  "cone": single(() => cone(3, 0, 4)),
  "leaning-cone": single(() => cone(2, 1, 4, { at: [1, 2, 3], axis: [0, 1, 1], centered: true })),
  "sphere": single(() => sphere(3, { at: [1, 2, 3] })),
  "torus": single(() => torus(5, 1, { at: [1, 2, 3], axis: [1, 0, 0] })),
  "ellipsoid": single(() => ellipsoid(1, 2, 3, { at: [1, 2, 3] })),
  "revolve": single(() => sketchRevolve(wedge(), [0, 0, 1])),
  "revolve-partly": single(() => unwrap(revolve(wedge().face(), { axis: [0, 0, 1], angle: 150 * DEG2RAD }))),
  "fuse": single(() => unwrap(fuse(...crossed()))),
  "cut": single(() => unwrap(cut(...crossed()))),
  "intersect": single(() => unwrap(intersect(...crossed()))),
  "cut-through-hole": single(() => unwrap(cut(box(6, 6, 2, { centered: true }), sketchExtrude(sketch(drawEllipse(2, 1), "XY", -5), 10) as any))),
  "cut-out-a-cavity": single(() => unwrap(cut(box(6, 5, 4, { centered: true }), sphere(1, { at: [1, 0.5, 0] })))),
  "fuse-several": single(() => unwrap(fuseAll([0, 1, 2, 3].map((i) => box(3, 1, 1, { at: [2 * i, i / 2, 0], centered: true }))))),
  "cut-several": single(() => unwrap(cutAll(box(8, 3, 2, { centered: true }), [-2, 0, 2].map((x) => cylinder(0.5, 9, { at: [x, 0, 0], centered: true }))))),
  "straight-loft": single(() => lofted(square(0, 4), square(1, 3))),
  "round-loft": single(() => lofted(drawCircle(4), drawCircle(2))),
  "chamfer-one-edge": single(() => { const s = slab(); return unwrap(chamfer(s, edge(s), 0.5)); }),
  "fillet-one-edge": single(() => { const s = slab(); return unwrap(fillet(s, edge(s), 0.5)); }),
  "polyhedron": single(() => unwrap(polyhedron([[1, 0, 0], [5, 1, 0], [2, 4, 0], [2, 1, 3]], [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]))),
  "extrude-by-nothing": refuses(/\.Folded$/, /zero length/, () => extrude(sketch(tee(), "XY", 0).face(), 0)),
  "loft-one-section": refusesAlone(/\.Mismatch$/, "brepjs reports success with a shape that has no geometry",
    () => loft([sketch(tee(), "XY", 0).wire], { ruled: true })),
  "sphere-without-radius": refusesAlone(/\.Degenerate$/, "brepjs returns a solid without a volume", () => sphere(0)),
  "cylinder-with-a-negative-height": refuses(/\.Degenerate$/, /Standard_ConstructionError/, () => getBounds(cylinder(1, -2))),
  "cone-without-radius": refuses(/\.Degenerate$/, /identic radii/, () => cone(0, 0, 1)),
  "thick-torus": refusesAlone(/\.CrossesAxis$/, "the surface crosses itself", () => torus(1, 2)),
  "ellipsoid-without-depth": refusesAlone(/\.Degenerate$/, "brepjs returns a solid without a volume", () => ellipsoid(1, 2, 0)),
  "nothing-in-common": refusesAlone(/\.Nothing$/, "brepjs returns a shape that holds no solid",
    () => intersect(box(1, 1, 1, { centered: true }), box(1, 1, 1, { at: [5, 0, 0], centered: true }))),
  "cut-everything": refusesAlone(/\.Nothing$/, "brepjs returns a shape that holds no solid",
    () => cut(box(1, 1, 1, { centered: true }), box(2, 2, 2, { centered: true }))),
  "fillet-too-large": refuses(/\.EdgeTooLarge$/, /Fillet operation failed/, () => { const s = slab(); return fillet(s, edge(s), 3); }),
} satisfies Cases;
