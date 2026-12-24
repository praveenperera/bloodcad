import {
  box, boss, booleanPipeline, chamfer, circularPattern, complexExtrude, convexHull, draft, drill, faceFinder, getSolids, getWires, gridPattern, hull, line, linearPattern, makePlane, measureArea, measureLength, minkowski, mirrorJoin, moveFaces, multiSectionSweep, offset, pocket, rectangularPattern, removeFaces, resize, roof, sectionToFace, shell, slice, split, stretch, sweep, thicken, thread, threePointArc, twistExtrude, variableFillet, wire, cone, cut, cutAll, createNamedPlane, createPlane, cylinder, DEG2RAD, draw, drawCircle, drawEllipse, drawingToSketchOnPlane, edgeFinder, ellipsoid, extrude, fillet, fuse, fuseAll,
  getBounds, getEdges, intersect, loft, polyhedron, nurbsSurface, surfaceFromGrid, filledFace, revolve, rotate, sketchExtrude, sketchRevolve, sphere, torus, translate, unwrap, type Drawing, type Edge,
} from "brepjs/quick";
import { area, count } from "../measure.ts";
import { builds, refuses, refusesAlone, single, type Cases } from "../harness.ts";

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
const at = (shape: any, place: [number, number, number]) => edgeFinder().atDistance(0, place).findAll(shape);
// whether the middle of a straight edge is at a place
const middle = (p: [number, number, number]) => (e: Edge) => { const b = getBounds(e); return [b.xMin + b.xMax, b.yMin + b.yMax, b.zMin + b.zMax].every((v, i) => Math.abs(v / 2 - p[i]!) < 0.01); };
const top = (shape: any, height: number) => faceFinder().inDirection("Z").atDistance(height, [0, 0, 0]).findAll(shape).filter((f) => getBounds(f).zMin > height - 0.01);
const side = (shape: any) => faceFinder().inDirection("X").findAll(shape).filter((f) => getBounds(f).xMin > 5.9);
const holed = () => unwrap(cut(box(6, 6, 2, { centered: true }), cylinder(1.5, 4, { centered: true })));
const holedBlock = () => unwrap(cut(box(6, 4, 2, { centered: true }), cylinder(1, 4, { at: [-1, 0, 0], centered: true })));
const pipeTee = (bar: number, stem: number) => unwrap(fuse(cylinder(bar, 60, { centered: true, axis: [1, 0, 0] }), cylinder(stem, 40)));
const roundedTee = (bar: number, stem: number, r: number) => { const s = pipeTee(bar, stem); return unwrap(fillet(s, at(s, [stem, 0, bar]), r)); };
const halfRod = (height: number) => unwrap(intersect(cylinder(10, height), box(20, 40, 40, { at: [10, 0, 0] })));
// between rounds of different sizes, or outer and inner ones, both libraries lay a smooth patch of their own
const PATCHED = { chord: 0.07 };
const step = () => unwrap(fuse(box(6, 4, 2), box(3, 4, 5)));

// control points of a wavy plate, i along the third degree
const controls = (weight: number) => ({
  poles: [0, 1, 2, 3, 4].map((i) => [0, 1, 2, 3].map((j): [number, number, number] => [10 * i, 10 * j, 0.8 * ((3 * i + 5 * j) % 7)])),
  weights: [0, 1, 2, 3, 4].map((i) => [0, 1, 2, 3].map((j) => (i + j) % 2 ? weight : 1)),
  degreeU: 3, degreeV: 2, knotsU: [0, 0.4, 1], multiplicitiesU: [4, 1, 4], knotsV: [0, 0.5, 1], multiplicitiesV: [3, 1, 3],
});
const ring = () => ({
  poles: [0, 1, 2, 3, 4, 5].map((i) => [0, 1, 2, 3].map((j): [number, number, number] => {
    const radius = 12 + 2 * ((i + j) % 2);
    return [radius * Math.cos(i * 60 * DEG2RAD), radius * Math.sin(i * 60 * DEG2RAD), 6 * j];
  })),
  degreeU: 3, degreeV: 3, isPeriodicU: true, knotsU: [0, 1, 2, 3, 4, 5, 6], multiplicitiesU: [1, 1, 1, 1, 1, 1, 1], knotsV: [0, 1], multiplicitiesV: [4, 4],
});
const heights = () => [0, 1, 2, 3, 4, 5].map((r) => [0, 1, 2, 3, 4, 5, 6].map((c) => (c - 3) ** 2 / 9 - (r - 2.5) ** 2 / 6));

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
  "fillet-too-large": refuses(/\.NoEdgeRoom \{/, /Fillet operation failed/, () => { const s = slab(); return fillet(s, edge(s), 3); }),
  "fillet-every-edge": single(() => { const s = box(6, 5, 4, { centered: true }); return unwrap(fillet(s, 0.5)); }),
  "fillet-rim-of-a-hole": single(() => { const s = holed(); return unwrap(fillet(s, at(s, [1.5, 0, 1]), 0.4)); }),
  "fillet-inner-edge": single(() => { const s = step(); return unwrap(fillet(s, at(s, [3, 2, 2]), 0.8)); }),
  "fillet-two-edges-beside-a-sharp-one": single(() => {
    const s = box(20, 14, 12);
    return unwrap(fillet(s, getEdges(s).filter((e) => middle([10, 0, 12])(e) || middle([0, 7, 12])(e)), 6));
  }),
  "fillet-where-cylinders-cross": single(() => {
    const s = unwrap(fuse(cylinder(13, 60, { centered: true, axis: [1, 0, 0] }), cylinder(9, 30)));
    return unwrap(fillet(s, at(s, [9, 0, 13]), 4));
  }),
  "fillet-boss-beside-the-middle": single(() => {
    const s = unwrap(fuse(cylinder(20, 40, { centered: true }), cylinder(6, 30, { at: [0, 10, 0], axis: [1, 0, 0] })));
    return unwrap(fillet(s, at(s, [12, 16, 0]), 2));
  }),
  "fillet-of-a-drilled-bar": single(() => {
    const s = unwrap(cut(cylinder(20, 40, { centered: true }), cylinder(6, 50, { centered: true, axis: [1, 0, 0] })));
    return unwrap(fillet(s, at(s, [20, 0, 6]), 2));
  }),
  "fillet-half-a-rod": single(() => unwrap(fillet(halfRod(8), 1))),
  "chamfer-half-a-rod": single(() => unwrap(chamfer(halfRod(8), 1))),
  "fillet-a-half-round-pocket": single(() => {
    const s = unwrap(cut(box(30, 40, 8, { at: [5, 0, 1] }), halfRod(20)));
    return unwrap(fillet(s, ([[0, 10, 2], [0, -10, 2], [0, 0, 0], [10, 0, 0]] as const).flatMap((p) => at(s, [...p])), 1));
  }),
  "fillet-the-rim-of-a-lens": single(() => {
    const s = unwrap(intersect(cylinder(10, 8), cylinder(10, 8, { at: [8, 0, 0] })));
    return unwrap(fillet(s, [...at(s, [-2, 0, 8]), ...at(s, [10, 0, 8])], 1));
  }),
  "fillet-with-a-radius-for-each-edge": single(() => {
    const s = box(20, 16, 12), up = middle([20, 16, 6]), x = middle([10, 16, 12]), y = middle([20, 8, 12]);
    return unwrap(fillet(s, getEdges(s).filter((e) => up(e) || x(e) || y(e)), (e) => up(e) ? 5 : 2));
  }, PATCHED),
  "fillet-the-foot-of-a-post": single(() => {
    const s = unwrap(fuse(box(30, 30, 8), translate(box(12, 12, 20), [9, 9, 0])));
    const sizes: [(e: Edge) => boolean, number][] = [[middle([9, 15, 8]), 1], [middle([21, 15, 8]), 1.5], [middle([15, 9, 8]), 2], [middle([15, 21, 8]), 1],
      ...[9, 21].flatMap((x) => [9, 21].map((y): [(e: Edge) => boolean, number] => [middle([x, y, 14]), 1.2]))];
    const size = (e: Edge) => sizes.find(([is]) => is(e))?.[1];
    return unwrap(fillet(s, getEdges(s).filter((e) => size(e) !== undefined), (e) => size(e) ?? 0));
  }, PATCHED),
  "fillet-the-foot-of-a-sharp-post": single(() => {
    const s = unwrap(fuse(box(30, 30, 8), translate(box(12, 12, 20), [9, 9, 0])));
    const sizes: [(e: Edge) => boolean, number][] = [[middle([9, 15, 8]), 1], [middle([21, 15, 8]), 3], [middle([15, 9, 8]), 2], [middle([15, 21, 8]), 3]];
    const size = (e: Edge) => sizes.find(([is]) => is(e))?.[1];
    return unwrap(fillet(s, getEdges(s).filter((e) => size(e) !== undefined), (e) => size(e) ?? 0));
  }),
  "fillet-the-foot-of-a-six-sided-post": single(() => {
    const around = Array.from({ length: 6 }, (_, k): [number, number] => [10 * Math.cos((k * Math.PI) / 3), 10 * Math.sin((k * Math.PI) / 3)]);
    const post = sketchExtrude(sketch(around.slice(1).reduce((d, p) => d.lineTo(p), draw(around[0]!)).close(), "XY", 0), 10) as any;
    const s = unwrap(fuse(box(40, 40, 5, { at: [0, 0, -2.5], centered: true }), post)) as any;
    const ways = around.map((p, k) => middle([(p[0] + around[(k + 1) % 6]![0]) / 2, (p[1] + around[(k + 1) % 6]![1]) / 2, 0]));
    const size = (e: Edge) => { const k = ways.findIndex((is) => is(e)); return k < 0 ? 0 : k % 2 ? 1 : 3; };
    return unwrap(fillet(s, getEdges(s).filter((e: Edge) => size(e) > 0), (e: Edge) => size(e)));
  }),
  "fillet-a-post-on-a-round": single(() => {
    const bare = unwrap(fuse(box(60, 60, 4, { at: [26, 0, -2], centered: true }), box(4, 60, 24, { at: [-2, 0, 8], centered: true })));
    const tray = unwrap(fillet(bare, getEdges(bare).filter(middle([0, 0, 0])), 6));
    const s = unwrap(fuse(tray, cylinder(4, 17, { at: [9, 0, -2] })));
    // only the foot of the post lies this close around it, and its top is higher
    const foot = getEdges(s).filter((e) => { const b = getBounds(e); return b.xMin > 4.9 && b.xMax < 13.1 && b.yMin > -4.1 && b.yMax < 4.1 && b.zMax < 10; });
    // with 2 mm, which almost fills the gap to the wall, brepjs itself is 0.034 mm off the ball
    return unwrap(fillet(s, foot, 1));
  }),
  "fillet-a-wide-foot-around-sharp-uprights": single(() => {
    const s = unwrap(fuse(box(40, 40, 8, { at: [0, 0, -4], centered: true }), box(12, 12, 20, { at: [0, 0, 2], centered: true })));
    const uprights = getEdges(s).filter((e) => { const b = getBounds(e); return Math.abs(b.zMax - 12) < 0.01 && b.zMin < 0.01; });
    const soft = unwrap(fillet(s, uprights, 0.5));
    const foot = getEdges(soft).filter((e) => { const b = getBounds(e); return b.zMax < 0.01 && b.zMin > -0.01 && b.xMin > -6.1 && b.xMax < 6.1 && b.yMin > -6.1 && b.yMax < 6.1; });
    return unwrap(fillet(soft, foot, 6));
  }),
  "fillet-an-oval-foot": single(() => {
    const pipe = unwrap(loft([sketch(drawEllipse(12, 8), "XY", 0).wire, sketch(drawEllipse(16.8, 11.2), "XY", 30).wire], { ruled: true }));
    const s = unwrap(fuse(box(50, 50, 5, { at: [0, 0, -2.5], centered: true }), pipe));
    const foot = getEdges(s).filter((e) => { const b = getBounds(e); return b.zMax < 0.01 && b.zMin > -0.01 && b.xMin > -20 && b.xMax < 20; });
    return unwrap(fillet(s, foot, 2));
  }),
  "fillet-under-a-dome": single(() => {
    const block = box(90, 60, 50);
    const upright = unwrap(fillet(block, getEdges(block).filter((e) => { const b = getBounds(e); return b.zMax - b.zMin > 40; }), 12));
    const s = unwrap(intersect(upright, sphere(150, { at: [45, 30, -110] })));
    return unwrap(fillet(s, getEdges(s).filter((e) => getBounds(e).zMin > 25), 6));
  }),
  "fillet-crossed-bars": single(() => {
    const bar = (z: number) => box(30, 10, 6, { at: [0, 0, z], centered: true });
    return unwrap(fillet(unwrap(fuse(bar(0), rotate(bar(6), 60, { axis: [0, 0, 1] }))), 1));
  }, PATCHED),
  "fillet-that-grows": single(() => { const s = slab(); return unwrap(variableFillet(s, edge(s)[0]!, [{ param: 0, radius: 0.4 }, { param: 1, radius: 1 }])); }),
  "chamfer-every-edge": single(() => { const s = box(6, 5, 4, { centered: true }); return unwrap(chamfer(s, 0.5)); }),
  "chamfer-rim-of-a-hole": single(() => { const s = holed(); return unwrap(chamfer(s, at(s, [1.5, 0, 1]), 0.4)); }),
  "chamfer-by-an-angle": single(() => { const s = slab(); return unwrap(chamfer(s, edge(s), { distance: 0.5, angle: 60 })); }),
  "shell-open-box": single(() => { const s = box(6, 5, 4); return unwrap(shell(s, top(s, 4), 0.4)); }),
  "shell-open-cylinder": single(() => { const s = cylinder(3, 5); return unwrap(shell(s, top(s, 5), 0.4)); }),
  // brepjs cannot hollow a tee with all three ends open, so its exact inside is cut out instead
  "shell-a-pipe-tee": single(() => unwrap(cut(pipeTee(10, 6), roundedTee(8.8, 4.8, 1.2)))),
  "shell-a-rounded-tee": single(() => unwrap(cut(roundedTee(10, 6, 2), roundedTee(8.8, 4.8, 3.2)))),
  "offset-outward": single(() => unwrap(offset(box(6, 5, 4, { centered: true }), 0.5))),
  "offset-inward": single(() => unwrap(offset(box(6, 5, 4, { centered: true }), -0.5))),
  "thicken-a-face": single(() => { const s = box(6, 5, 4); return unwrap(thicken(top(s, 4)[0]!, 0.5)); }),
  "draft-one-side": single(() => { const s = box(6, 5, 4); return unwrap(draft(s, side(s), { pullDirection: [0, 0, 1], neutralPlane: [0, 0, 0], angle: 5 })); }),
  "move-a-bore": // brepjs moves the bore too, but the mesh of its result has gaps, so a plate with a wider bore stands in
    single(() => { const s = holed(); unwrap(moveFaces(s, faceFinder().ofSurfaceType("CYLINDRE").findAll(s), -0.2)); return unwrap(cut(box(6, 6, 2, { centered: true }), cylinder(1.7, 4, { centered: true }))); }),
  "move-a-top": single(() => { const s = box(6, 5, 4); return unwrap(moveFaces(s, top(s, 4), 1.5)); }),
  "remove-a-hole": single(() => { const s = holed(); return unwrap(removeFaces(s, faceFinder().ofSurfaceType("CYLINDRE").findAll(s))); }),
  "remove-a-round": single(() => { const b = box(6, 5, 4); const s = unwrap(fillet(b, at(b, [6, 5, 2]), 1)); return unwrap(removeFaces(s, faceFinder().ofSurfaceType("CYLINDRE").findAll(s))); }),
  "remove-a-chamfer": single(() => { const b = box(6, 5, 4); const s = unwrap(chamfer(b, at(b, [6, 5, 2]), 1)); return unwrap(removeFaces(s, faceFinder().atDistance(0, [5.5, 4.5, 2]).findAll(s))); }),
  "drill-to-a-depth": single(() => unwrap(drill(box(6, 5, 4), { at: [2, 3, 0], radius: 0.8, depth: 2.5 }))),
  "drill-through": single(() => unwrap(drill(box(6, 5, 4), { at: [2, 3], radius: 0.8 }))),
  "pocket": single(() => unwrap(pocket(box(6, 5, 4, { centered: true }), { profile: square(-1, 1), depth: 1.5 }))),
  "boss": single(() => unwrap(boss(box(6, 5, 4, { centered: true }), { profile: square(-1, 1), height: 1.5 }))),
  "mirror-join": single(() => unwrap(mirrorJoin(translate(sketchExtrude(sketch(tee(), "XY", 0), 1), [-0.5, 0, 0]), { normal: [1, 0, 0] }))),
  "row-of-pins": single(() => unwrap(linearPattern(cylinder(1, 3), [1, 1, 0], 4, 1.5))),
  "grid-of-blocks": single(() => unwrap(gridPattern(box(2, 2, 1, { centered: true }), [1, 0, 0], [0, 1, 0], 3, 2, 1.5, 1))),
  "rectangular-pattern": single(() => unwrap(rectangularPattern(sketchExtrude(sketch(tee(), "XY", 0), 1), { xDir: [1, 0, 0], xCount: 2, xSpacing: 1.5, yDir: [0, 1, 0], yCount: 3, ySpacing: 1 }))),
  "ring-of-blocks": single(() => unwrap(circularPattern(box(4, 1, 1, { at: [2.5, 0, 0] }), [0, 0, 1], 5))),
  "hull-of-two": single(() => unwrap(hull([box(2, 3, 1, { centered: true }), box(1, 1, 1, { at: [4, 1, 3] })]))),
  "hull-of-points": single(() => unwrap(convexHull([[0, 0, 0], [4, 0, 0], [0, 3, 0], [1, 1, 5], [1, 1, 1], [3, 3, 2]]))),
  "minkowski-with-a-box": single(() => unwrap(minkowski(box(4, 3, 2), box(1, 1, 0.5, { centered: true })))),
  "polyhedron-with-square-faces": single(() => unwrap(polyhedron([[0, 0, 0], [4, 0, 0], [4, 4, 0], [0, 4, 0], [2, 2, 3]], [[3, 2, 1, 0], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]))),
  "roof": // brepjs builds the same roof, but the mesh of its result has gaps, so its corners stand in
    single(() => {
      unwrap(roof(sketch(draw([0, 0]).lineTo([6, 0]).lineTo([6, 4]).lineTo([0, 4]).close(), "XY", 0).wire, { angle: 30 }));
      const top = 2 * Math.tan(30 * DEG2RAD);
      return unwrap(polyhedron([[0, 0, 0], [6, 0, 0], [6, 4, 0], [0, 4, 0], [2, 2, top], [4, 2, top]], [[3, 2, 1, 0], [0, 1, 5, 4], [1, 2, 5], [2, 3, 4, 5], [3, 0, 4]]));
    }),
  "cut-in-half": builds(() => { const parts = getSolids(unwrap(split(box(6, 5, 4, { centered: true }), [sketch(square(-9, 9), "XY", 0.5).face()]))); const [back, front] = [...parts].sort((a: any, b: any) => getBounds(a).zMin - getBounds(b).zMin); return { parts: { front, back } }; }),
  "section-of-a-plate": builds(() => { const f: any = unwrap(sectionToFace(holed(), makePlane("XY", 0.3) as any)); return { values: { area: { kind: "Area", value: unwrap(measureArea(f)) }, loops: { kind: "Count", value: getWires(f).length } } }; }, { loose: { Area: 0.03, why: "the hole has facets" } }),
  "stretch": single(() => unwrap(stretch(holedBlock(), makePlane("YZ", 1.5) as any, 2))),
  "stretch-by-a-face": builds(() => {
    const part = unwrap(fillet(box(20, 18, 4), (e: any) => e.inDirection("Z"), 3)), end = (f: any) => f.inDirection("X").atDistance(0, [20, 9, 2]);
    return { parts: { shorter: unwrap(stretch(part, end, -1.5)), longer: unwrap(stretch(part, end, 5)) } };
  }),
  "stretch-a-round-face": refuses(/\.NotFlat$/, /not planar/, () => {
    const part = unwrap(fillet(box(20, 18, 4), (e: any) => e.inDirection("Z"), 3));
    return stretch(part, (f: any) => f.ofSurfaceType("CYLINDRE").atDistance(0, [20 - 3 + 3 * Math.SQRT1_2, 3 - 3 * Math.SQRT1_2, 2]), 1);
  }),
  "resize": single(() => unwrap(resize(box(2, 3, 4, { centered: true }), [5, undefined, undefined], { auto: true }))),
  "boolean-steps": single(() => unwrap(booleanPipeline(box(3, 2, 1, { centered: true }), [{ op: "fuse", tool: box(3, 1, 1, { at: [2, 0, 0] }) }, { op: "cut", tool: cylinder(0.4, 3) }, { op: "intersect", tool: box(5, 5, 0.8, { centered: true }) }] as any))),
  "extrude-with-a-twist": single(() => unwrap(twistExtrude(sketch(square(-1, 1), "XY", 0).wire, 90, [0, 0, 0], [0, 0, 4]))),
  "extrude-to-half-size": single(() => unwrap(complexExtrude(sketch(square(-1, 1), "XY", 0).wire, [0, 0, 0], [0, 0, 4], { profile: "linear", endFactor: 0.5 }))),
  "extrude-aslant": single(() => unwrap(extrude(sketch(tee(), "XY", 0).face(), [1, 0.5, 2]))),
  "sweep-around-a-bend": single(() => unwrap(sweep(sketch(square(-0.5, 0.5), "XY", 0).wire, unwrap(wire([line([0, 0, 0], [0, 0, 5]), threePointArc([0, 0, 5], [3 - 3 * Math.SQRT1_2, 0, 5 + 3 * Math.SQRT1_2], [3, 0, 8]), line([3, 0, 8], [7, 0, 8])]))))),
  "loft-to-a-point": single(() => unwrap(loft([sketch(square(-1, 1), "XY", 0).wire], { ruled: true, endPoint: [0.5, 0, 3] }))),
  "loft-that-turns": single(() => lofted(square(-2, 2), square(-2, 2).rotate(30))),
  "fillet-of-a-foreign-edge": refuses(/\.BadSize$/, /radius/i, () => { const s = slab(); return fillet(s, edge(s), -0.5); }),
  "chamfer-too-wide": refuses(/\.NoEdgeRoom \{/, /./, () => { const s = slab(); return chamfer(s, edge(s), 3); }),
  "shell-too-thick": refuses(/\.TooLarge$/, /./, () => { const s = box(6, 5, 4); return shell(s, top(s, 4), 3); }),
  // brepjs refuses 0, where BloodCAD leaves the solid as it is
  "offset-by-nothing": single(() => box(6, 5, 4, { centered: true })),
  "offset-until-nothing-is-left": refuses(/\.TooLarge$/, /./, () => offset(box(6, 5, 4), -2.5)),
  "draft-by-a-right-angle": refuses(/\.BadAngle$/, /angle/, () => { const s = box(6, 5, 4); return draft(s, side(s), { pullDirection: [0, 0, 1], neutralPlane: [0, 0, 0], angle: 90 }); }),
  "hull-of-flat-points": refuses(/\.Flat$/, /./, () => convexHull([[0, 0, 0], [4, 0, 0], [0, 3, 0], [1, 1, 0]])),
  "row-of-none": refuses(/\.BadSize$/, /count/i, () => linearPattern(cylinder(1, 3), [1, 0, 0], 0, 1.5)),
  "drill-without-a-radius": refuses(/\.BadSize$/, /radius/i, () => drill(cylinder(1, 3), { at: [0, 0], radius: 0 })),
  "thread-ridge": single(() => unwrap(thread({ radius: 4, pitch: 1.5, height: 4.5, depth: 0.8, toothHalfWidth: 0.6, crest: 0.1, sectionsPerTurn: 90 }))),
  "sweep-between-two-sections": single(() => unwrap(multiSectionSweep([{ wire: sketch(square(-1, 1), "XY", 0).wire, location: 0 }, { wire: sketch(square(-0.5, 0.5), "XY", 0).wire, location: 1 }], unwrap(wire([line([0, 0, 0], [0, 0, 5])])), { ruled: true }))),
  "offset-a-cylinder": single(() => unwrap(offset(cylinder(2, 3), 0.5))),
  "revolve-around-an-axis-in-space": single(() => unwrap(revolve(sketch(square(1, 2), "XY", 0).face(), { axis: [0, 1, 0], angle: 200 * DEG2RAD }))),
  "boss-on-the-underside": builds(() => {
    const s = box(6, 5, 4), profile = draw([-1, -1]).lineTo([1, -1]).lineTo([0.2, 1.4]).close(), face = unwrap(faceFinder().atDistance(0, [3, 2, 0]).findUnique(s));
    return { parts: { raised: unwrap(boss(s, { profile, height: 0.8, face })), sunk: unwrap(pocket(s, { profile, depth: 0.8, face })) } };
  }),
  "slices": builds(() => {
    const part = unwrap(cut(box(9, 5, 4), cylinder(1.4, 12, { at: [4, 2, -3] })));
    const planes = [unwrap(createNamedPlane("XY", 1.5)), unwrap(createNamedPlane("YZ", 1.5)), createPlane([4, 2, 2], null, [1, 0, 2])];
    const all = unwrap(slice(part, planes)), size = (i: number) => area(unwrap(measureArea(unwrap(sectionToFace(part, planes[i]!)))));
    // the edges come from the slices themselves, and no two of the three are equally long
    const edge = (i: number) => ({ kind: "Length" as const, value: unwrap(measureLength(all[i]!)) });
    return { values: { count: count(all.length), "area-0": size(0), "area-1": size(1), "area-2": size(2), "edge-0": edge(0), "edge-1": edge(1), "edge-2": edge(2) } };
  }, { loose: { Area: 0.02, Length: 0.01, why: "the hole has facets within 0.01 mm" } }),
  "draft-four-sides": single(() => { const s = box(6, 5, 4); return unwrap(draft(s, faceFinder().findAll(s).filter((f) => getBounds(f).zMax - getBounds(f).zMin > 3), { pullDirection: [0, 0, 1], neutralPlane: [0, 0, 1], angle: -3 })); }),
  "minkowski-with-a-ball": single(() => unwrap(minkowski(box(4, 3, 2), sphere(0.5)))),
  "chamfer-with-two-distances": single(() => { const s = slab(); return unwrap(chamfer(s, edge(s), [0.4, 0.8])); }),
  "two-solids-from-one-cut": builds(() => ({ values: { pieces: { kind: "Count", value: getSolids(unwrap(split(box(6, 2, 2, { centered: true }), [box(1, 3, 3, { centered: true })]))).length } } })),
  "plate-of-a-nurbs-surface": single(() => unwrap(thicken(unwrap(nurbsSurface(controls(1.5))), 1.5))),
  "wall-of-a-nurbs-ring": single(() => unwrap(thicken(unwrap(nurbsSurface(ring())), 1))),
  "plate-through-a-grid-of-heights": single(() => unwrap(thicken(unwrap(surfaceFromGrid(heights(), { width: 30, depth: 25 })) as any, 1.5))),
  "plate-across-a-loop-of-lines": single(() => {
    const corners: [number, number, number][] = [[-20, -20, 0], [20, -20, 10], [20, 20, 0], [-20, 20, 10]];
    const loop = unwrap(wire(corners.map((p, i) => line(p, corners[(i + 1) % 4]!))));
    return unwrap(thicken(unwrap(filledFace(loop as any)), 2));
  }, { chord: 0.02 }),
  "nurbs-surface-with-a-bad-weight": refuses(/\.BadWeight$/, /weights must be positive/i, () => nurbsSurface(controls(0))),
  "nurbs-surface-with-a-bad-degree": refuses(/\.BadDegree$/, /degree must be/, () => nurbsSurface({ ...controls(1), degreeV: 0 })),
} satisfies Cases;
