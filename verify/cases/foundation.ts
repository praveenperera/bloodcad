import {
  applyMatrix, box, compound, createNamedPlane, createPlane, cylinder, DEG2RAD, draw, drawingToSketchOnPlane, faceFinder, getFaces, isClosedWire, isManifoldShell, isPlanarFace,
  isPlanarWire, isSameShape, isValidSolid, line, measureDistance, mirror, pivotPlane, resolveDirection, rotate, scale, sewShells, sketchExtrude, wire, wireLoop,
  translate, translatePlane, unwrap, vecAdd, vecCross, vecDistance, vecDot, vecLength, vecNormalize, vecRotate, vecScale, vecSub, type Plane, type Shape3D, type Vec3,
} from "brepjs/quick";
import { builds, refuses, refusesAlone, single, type Cases } from "../harness.ts";
import { distance, flag, length, point, type Facts } from "../measure.ts";

const spot = (v: Vec3) => point([...v]);
const upright = () => {
  const tee = draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([1, 3]).lineTo([0, 3]).close();
  return sketchExtrude(drawingToSketchOnPlane(tee, "XY") as any, 2) as Shape3D;
};
const axes = (name: string, plane: Plane): Facts => ({
  [`${name}-origin`]: spot(plane.origin),
  [`${name}-x`]: spot(vecAdd(plane.origin, plane.xDir)),
  [`${name}-y`]: spot(vecAdd(plane.origin, plane.yDir)),
});
const NAMES = ["XY", "YZ", "ZX", "XZ", "YX", "ZY", "front", "back", "left", "right", "top", "bottom"] as const;

export default {
  "centered-box": single(() => box(10, 20, 30, { centered: true })),
  "placed-box": single(() => {
    const turned = [[90, [1, 0, 0]], [30, [0, 1, 0]], [45, [0, 0, 1]]] as const;
    const part = turned.reduce((shape, [degrees, axis]) => rotate(shape, degrees, { axis: [...axis] }), box(2, 4, 6, { centered: true }));
    return translate(part, [1, -2, 3]);
  }),
  "turned-around-an-axis": single(() => rotate(box(1, 2, 3), 50, { at: [1, 0, 2], axis: [1, 2, 0] })),
  "mirrored": single(() => mirror(upright(), { at: [3, 0, 1], normal: [1, 1, 0] })),
  "scaled": single(() => scale(upright(), 2, { center: [1, 1, 1] })),
  "turned-inside-out": single(() => scale(upright(), -2)),
  "sheared": single(() => unwrap(applyMatrix(upright(), [[1, 0.5, 0, 1], [0, 2, 0, 2], [0, 0, 1, 3], [0, 0, 0, 1]]))),
  "gap-between-boxes": builds(() => {
    const a = box(2, 2, 2, { centered: true }), b = translate(a, [5, 6, 0]);
    return { values: { gap: distance(unwrap(measureDistance(a, b))) }, parts: { both: compound([a, b]) } };
  }),
  "vector-arithmetic": builds(() => {
    const a: Vec3 = [1, -2, 3], b: Vec3 = [0.5, 4, -1];
    return { values: {
      sum: spot(vecAdd(a, b)), difference: spot(vecSub(a, b)), scaled: spot(vecScale(a, 2.5)),
      cross: spot(vecCross(a, b)), direction: spot(vecNormalize(a)), turned: spot(vecRotate(a, [1, 1, 2], 40 * DEG2RAD)),
      dot: distance(vecDot(a, b)), length: length(vecLength(a)), gap: distance(vecDistance(a, b)),
    } };
  }),
  "named-planes": builds(() => ({ values: Object.assign({}, ...NAMES.map((name) => axes(name, unwrap(createNamedPlane(name, 2))))) })),
  "free-planes": builds(() => ({ values: {
    ...axes("given", createPlane([1, 2, 3], [1, 2, -1], [1, 0, 1])), ...axes("facing", createPlane([1, 2, 3], null, [1, 2, 3])),
  } })),
  "moved-planes": builds(() => {
    const start = unwrap(createNamedPlane("ZX", [1, 2, 3]));
    return { values: { ...axes("elsewhere", start), ...axes("shifted", translatePlane(start, [-4, 0.5, 6])), ...axes("turned", pivotPlane(start, 35, [1, 2, 2])) } };
  }),
  "axis-names": builds(() => ({ values: { x: spot(resolveDirection("X")), y: spot(resolveDirection("Y")), z: spot(resolveDirection("Z")) } })),
  "checked-shapes": builds(() => {
    const flat: Vec3[] = [[0, 0, 0], [4, 0, 2], [4, 3, 2]], bent: Vec3[] = [[0, 0, 0], [4, 0, 0], [4, 3, 1], [0, 3, 0]];
    const around = (p: Vec3[]) => unwrap(wireLoop(p.map((a, i) => line(a, p[(i + 1) % p.length]!))));
    const part = cylinder(2, 5), faces = getFaces(part), end = faceFinder().inDirection("Z").atDistance(5, [0, 0, 0]).findUnique(part);
    const side = faceFinder().ofSurfaceType("CYLINDRE").findUnique(part);
    const open = unwrap(wire([line(flat[0]!, flat[1]!), line(flat[1]!, flat[2]!)]));
    return { values: {
      "closed-wire": flag(isClosedWire(around(flat))), "open-wire": flag(isClosedWire(open)),
      "flat-wire": flag(isPlanarWire(around(flat))), "bent-wire": flag(isPlanarWire(around(bent))),
      "flat-face": flag(isPlanarFace(unwrap(end))), "round-face": flag(isPlanarFace(unwrap(side))),
      "whole-surface": flag(isManifoldShell(unwrap(sewShells(faces)))), "open-surface": flag(isManifoldShell(unwrap(sewShells(faces.filter((f) => !isSameShape(f, unwrap(end))))))),
      "solid": flag(isValidSolid(part)),
    } };
  }),
  "tilted-extrusion": single(() => {
    const ell = draw([0, 0]).lineTo([3, 0]).lineTo([3, 1]).lineTo([1, 1]).lineTo([1, 5]).lineTo([0, 5]).close();
    return sketchExtrude(drawingToSketchOnPlane(ell, createPlane([1, 2, 3], null, [1, 2, 2])) as any, 2);
  }),
  "box-without-width": refuses(/\.Degenerate$/, /^makeBox: /, () => box(0, 1, 1)),
  "flat-matrix": refuses(/\.Singular$/, /singular matrix/, () => applyMatrix(box(1, 2, 3), [[1, 0, 0, 1], [0, 0, 0, 2], [0, 0, 1, 3], [0, 0, 0, 1]])),
  "scaled-to-nothing": refusesAlone(/\.Singular$/, "brepjs returns a solid without a size", () => scale(upright(), 0)),
  "direction-of-nothing": refusesAlone(/\.Degenerate$/, "nothing has no direction, and brepjs returns a vector without length", () => vecNormalize([0, 0, 0])),
  "plane-with-parallel-axes": refusesAlone(/\.ParallelAxes$/, "brepjs returns a plane whose y direction has no length", () => createPlane([0, 0, 0], [0, 0, 1], [0, 0, 1])),
} satisfies Cases;
