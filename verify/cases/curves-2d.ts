import {
  box, circle, cut, ellipseArc, bezier, draw, drawCircle, drawEllipse, drawParametricFunction, drawPointsInterpolation, drawPolysides, drawRectangle, drawRoundedRectangle,
  drawingChamfer, drawingFillet, helix, extrude, face, faceFinder, importSVGPathD, line, tangentArc, threePointArc, curveLength, curvePointAt, curveTangentAt, curveStartPoint, curveEndPoint,
  getBounds, measureDistance, measureVolume, polysideInnerRadius, sketchExtrude, sketchFaceOffset, sketchLoft, sketchRevolve, drawingToSketchOnPlane, unwrap, vertex, wireLoop, type Drawing,
} from "brepjs/quick";
import {
  arc2d, bezier2d, boundsCurve2d, distanceBetweenCurves2d, evaluateCurve2d, intersectCurves2d, projectPointOnCurve2d, splitCurve2d, tangentCurve2d,
} from "brepjs/2d";
import { angle, area, bounds, count, difference, distance, flag, length, point } from "../measure.ts";
import { builds, refuses, refusesAlone, single, type Cases } from "../harness.ts";

const slab = (make: () => Drawing) => () => sketchExtrude(drawingToSketchOnPlane(make(), "XY") as any, 2);
/** A slab of 2 mm with the area of its outline, which the Blood case gives exactly */
const flat = (make: () => Drawing) => () => {
  const part = slab(make)();
  return { parts: { part }, values: { area: area(unwrap(measureVolume(part)) / 2) } };
};
const at = (w: number, h: number, x: number, y: number) => drawRectangle(w, h).translate(x, y);
const round = (r: number, x: number, y: number) => drawCircle(r).translate(x, y);
/** A closed path with every kind of curve */
const everyKind = () => draw([0, 0]).lineTo([5, 0]).threePointsArcTo([6, 3], [6.5, 1]).ellipseTo([2, 5], 3, 2, 30, false, true)
  .cubicBezierCurveTo([0, 2], [1, 6], [-2, 4]).close();
/** An L whose corners have different angles */
const bent = () => draw([0, 0]).lineTo([9, 0]).lineTo([8, 3]).lineTo([3, 4]).lineTo([2, 8]).lineTo([-1, 7]).close();
const two = () => at(6, 3, 6, 3.5), one = () => bent().fuse(round(2, 8, 2));
const holed = () => at(6, 4, 5, 1).cut(round(1, 5.5, 1));
const on = (d: Drawing, plane: any, origin: any = 0) => d.sketchOnPlane(plane, origin) as any;
const unit = (v: number[]) => v.map((x) => x / Math.hypot(...v));
/** Length, ends, middle and direction of an edge or wire */
const wire = (name: string, e: any) => ({
  [`${name}-length`]: length(curveLength(e)),
  [`${name}-start`]: point(curveStartPoint(e) as any), [`${name}-end`]: point(curveEndPoint(e) as any),
  [`${name}-middle`]: point(curvePointAt(e, 0.5) as any), [`${name}-way`]: point(unit(curveTangentAt(e, 0.5) as any)),
});
const leaf = () => unwrap(bezier2d([[0, 0], [1, 3], [4, -2], [5, 1]]));
/** The punchHole of brepjs fails on this kernel with "Solids are not Processed", so its side cuts prisms */
const punched = (depth: number) => () =>
  unwrap(cut(box(10, 8, 4, { centered: true }), sketchExtrude(on(at(3, 2, 1, 0.5).fuse(round(1, 2.5, 0.5)), "XY", 2), -depth)));

export default {
  "polygon": single(slab(() => draw([0, 0]).lineTo([4, 0]).lineTo([5, 3]).lineTo([1, 2]).close())),
  "closed-at-the-start": single(slab(() => draw([0, 0]).lineTo([4, 0]).lineTo([4, 3]).lineTo([0, 3]).lineTo([0, 0]).close())),
  "rectangle": single(slab(() => drawRectangle(3, 5))),
  "rounded-rectangle": single(slab(() => drawRoundedRectangle(10, 6, 1))),
  "ellipse": single(slab(() => drawEllipse(3, 2))),
  "tall-ellipse": single(slab(() => drawEllipse(1, 4))),
  "circle": single(slab(() => drawCircle(3))),
  "moved-outline": single(slab(() => draw([0, 0]).lineTo([3, 0]).lineTo([0, 2]).close().scale(1.5, [0, 0]).rotate(25, [0, 0]).translate(-4, 7))),
  "stretched-ellipse": single(slab(() => drawEllipse(3, 1).rotate(30).translate(5, 2).stretch(2, [0, 1], [0, 0]))),
  "tangent-arc": single(slab(() => draw([0, 0]).lineTo([4, 0]).tangentArcTo([5, 3]).lineTo([0, 3]).close())),
  "three-point-arc": single(slab(() => draw([-1, 0]).threePointsArcTo([1, 0], [0, 0.5]).lineTo([0, -3]).close())),
  "mirrored-outline": single(slab(() => draw([0, 0]).lineTo([4, 1]).lineTo([3, 3]).lineTo([1, 4]).closeWithMirror())),
  "outline-with-holes": single(slab(() => drawRectangle(10, 6).cut(drawRoundedRectangle(4, 1, 0.4).translate(-2, 1)).cut(drawCircle(1).translate(3, -0.5)))),
  "inset-outline": single(slab(() => drawRoundedRectangle(10, 6, 2).offset(-0.5))),
  "corner-too-large": refusesAlone(/\.Degenerate$/, "the corners do not fit, and brepjs draws another outline without a warning",
    slab(() => drawRoundedRectangle(6, 4, 3))),
  "ellipse-without-width": refuses(/\.Degenerate$/, /rx and ry cannot be 0/, slab(() => drawEllipse(0, 1))),
  "arc-through-a-line": refusesAlone(/\.StraightArc$/, "no circle passes through three points on a line, and brepjs draws the line",
    slab(() => draw([0, 0]).threePointsArcTo([2, 0], [1, 0]).lineTo([1, 1]).close())),
  "tangent-arc-first": refuses(/\.Degenerate$/, /need a previous curve/, slab(() => draw([0, 0]).tangentArcTo([1, 1]).close())),
  "tangent-arc-straight-on": refusesAlone(/\.StraightArc$/, "no circle touches a line and ends on it, and brepjs draws the line",
    slab(() => draw([0, 0]).lineTo([2, 0]).tangentArcTo([4, 0]).lineTo([4, 3]).close())),
  "infinite-corner": refuses(/\.OutOfReach$/, /FACE_BUILD_FAILED/, slab(() => draw([0, 0]).lineTo([Infinity, 0]).lineTo([1, 1]).close())),
  "crossed-outline": refusesAlone(/\.SelfCrossing$/, "a crossed outline has no inside, and brepjs returns a solid that is not valid",
    slab(() => draw([0, 0]).lineTo([2, 2]).lineTo([2, 0]).lineTo([0, 3]).close())),
  "pen-relative": builds(flat(() => draw([1, 1]).hLine(3).vLine(2).polarLine(2, 150).tangentLine(1).line(-0.5, 0.25).hLineTo(-1).vLineTo(2).polarLineTo([1.5, 200]).close())),
  "pen-arcs": builds(flat(() => draw([0, 0]).hSagittaArc(6, -1).vSagittaArc(4, 0.5).hBulgeArc(-6, 0.3).vBulgeArc(-1, -0.2).sagittaArc(0.5, -1, -0.2).bulgeArc(-0.5, -1, 0.4).close())),
  "pen-ellipses": builds(flat(() => draw([0, 0]).line(6, 0).ellipse(0, 4, 3, 2.5, 20, false, true).halfEllipse(-3, 1, 1, true).tangentArc(-2, -1).ellipseTo([0, 0], 1, 0.4, 60, true, true).close())),
  "pen-beziers": builds(flat(() => draw([0, 0]).quadraticBezierCurveTo([6, 0], [3, -2]).cubicBezierCurveTo([6, 5], [8, 1], [5, 3]).bezierCurveTo([0, 5], [[5, 7], [3, 4], [1, 8]]).close())),
  "pen-smooth": builds(flat(() => draw([0, 0]).lineTo([5, 0]).smoothSplineTo([6, 4], { endTangent: [-1, 1], startFactor: 1.5 })
    .smoothSpline(-4, 1, { endTangent: "symmetric", endFactor: 0.5 }).smoothSplineTo([-1, 1], { startTangent: [-1, -0.2], endTangent: [0, -1] }).close())),
  "pen-corners": builds(flat(() => draw([0, 0]).lineTo([8, 0]).customCorner(1).lineTo([6, 5]).customCorner(0.7, "chamfer").threePointsArcTo([1, 5], [4, 6]).closeWithCustomCorner(0.8))),
  "pen-dogbone": builds(flat(() => draw([0, 0]).lineTo([8, 0]).lineTo([8, 5]).lineTo([0, 5]).closeWithCustomCorner(0.8, "dogbone"))),
  "pen-place": builds(() => {
    const pen = draw([1, 2]).lineTo([3, 3]).threePointsArc(1, 3, 1, 1);
    return { values: { place: point([...pen.penPosition, 0]), angle: angle(pen.penAngle) } };
  }),
  "polysides": builds(() => {
    const made = flat(() => drawPolysides(4, 5))();
    return { ...made, values: { ...made.values, inner: distance(polysideInnerRadius(4, 5)) } };
  }),
  // a positive sagitta bends the sides inward in brepjs, but its polysideInnerRadius expects a negative one there
  "polysides-dented": builds(() => {
    const made = flat(() => drawPolysides(4, 5, 0.4))(), sides = on(drawPolysides(4, 5, 0.4), "XY").wire;
    return { ...made, values: { ...made.values, inner: distance(unwrap(measureDistance(vertex([0, 0, 0]), sides))) } };
  }),
  "polysides-of-two": refusesAlone(/\.Degenerate$/, "two sides have no inside, and brepjs returns a solid without volume", slab(() => drawPolysides(4, 2))),
  "soft-rectangle": builds(flat(() => drawRoundedRectangle(10, 6, { rx: 3, ry: 1 }))),
  "stadium": builds(flat(() => drawRoundedRectangle(10, 6, 3))),
  "points": single(slab(() => drawPointsInterpolation([[0, 0], [1, 0.8], [2, 1.9], [3, 2.4], [4, 2.2], [5, 1.4], [6, 0.2]], {}, { closeShape: true }))),
  "function": single(slab(() => drawParametricFunction((t) => [2 * t, Math.sin(t) + 0.3 * t], { start: 0, stop: 3, pointsCount: 100, closeShape: true }))),
  "closed-function": single(slab(() => drawParametricFunction((t) => {
    const a = 2 * Math.PI * t, r = 5 + Math.cos(5 * a);
    return [r * Math.cos(a), r * Math.sin(a)];
  }, { pointsCount: 200, closeShape: true }))),
  "curves": builds(() => {
    const c = leaf(), [, second] = unwrap(splitCurve2d(c, [0.3])) as any[], b = unwrap(boundsCurve2d(second));
    const b3 = getBounds(unwrap(bezier([[0, 0, 0], [1, 3, 0], [4, -2, 0], [5, 1, 0]]))), { tangent } = unwrap(tangentCurve2d(c, 0.3));
    return { values: {
      point: point([...unwrap(evaluateCurve2d(c, 0.3)), 0]), tangent: point([...unit(tangent), 0]),
      distance: distance(unwrap(projectPointOnCurve2d(c, [2, 2]))!.distance),
      "second-half": point([...unwrap(evaluateCurve2d(second, (b.first + b.last) / 2)), 0]),
      box: bounds([b3.xMin, b3.yMin, 0, b3.xMax, b3.yMax, 0]),
    } };
  }),
  "curves-meet": builds(() => {
    const c = leaf(), arc = unwrap(arc2d([0, 1], [2, -1], [4, 1])), far = unwrap(arc2d([0, 9], [2, 5], [4, 9]));
    const xs = unwrap(intersectCurves2d(c, arc)).points.map(([x]) => x).sort((a, b) => a - b);
    return { values: { count: count(xs.length), ...Object.fromEntries(xs.map((x, i) => [`x${i}`, distance(x)])), gap: distance(unwrap(distanceBetweenCurves2d(c, far))) } };
  }),
  "helix": builds(() => ({ values: { ...wire("right", helix(2, 5, 3)), ...wire("left", helix(2, 5, 3, { at: [1, 2, 3], lefthand: true })) } })),
  "flat-helix": refuses(/\.(Degenerate|TooSmall)$/, /./, () => curveLength(helix(0, 5, 3))),
  "wires": builds(() => ({ values: {
    ...wire("line", line([1, 0, 2], [4, 5, 6])),
    ...wire("arc", threePointArc([1, 0, 0], [0, 2, 1], [-1, 0, 3])),
    ...wire("tangent", tangentArc([1, 0, 0], [0, 0, 1], [3, 1, 2])),
    ...wire("bezier", unwrap(bezier([[0, 0, 0], [1, 2, 0], [3, 2, 4], [5, 0, 1]]))),
    ...wire("ellipse", unwrap(ellipseArc(4, 2, 30, 120, { at: [1, 0, 0], axis: [0, 1, 0], xDir: [1, 0, 0] }))),
    "circle-length": length(curveLength(circle(2, { at: [1, 1, 1], axis: [0, 1, 0] }))),
  } }), { loose: { Length: 3e-4, why: "brepjs measures the Bezier 0.0002 mm short of a sum over 200,000 chords" } }),
  "join": builds(flat(() => one().fuse(two()))),
  "cut": builds(flat(() => one().cut(two()))),
  "common": builds(flat(() => one().intersect(two()))),
  "cut-in-two": builds(flat(() => at(10, 4, 0, 0).cut(round(2.5, 1, 0)))),
  "cut-everything": refuses(/\.Nothing$/, /./, slab(() => at(2, 2, 0, 0).cut(round(3, 0, 0)))),
  "join-splines": builds(flat(() => draw([0, 0]).cubicBezierCurveTo([9, 0], [3, -3], [7, 4]).cubicBezierCurveTo([0, 0], [9, 5], [1, 6]).close()
    .fuse(drawEllipse(3, 1.5).rotate(30).translate(7, 3)))),
  "fillet": builds(flat(() => drawingFillet(bent(), 0.6))),
  "chamfer": builds(flat(() => drawingChamfer(bent(), 0.6))),
  "fillet-some": builds(flat(() => at(10, 6, 0, 0).cut(at(4, 2, 0, 0)).fillet(0.7, (c) => c.when((corner) => corner.point[0] > 0)))),
  "fillet-too-large": refusesAlone(/\.CornerTooLarge$/, "the arcs do not fit on the sides, and brepjs leaves the corners sharp without a warning",
    slab(() => at(4, 4, 0, 0).fillet(3))),
  "offset-round": builds(flat(() => bent().offset(0.8))),
  "offset-bevel": builds(flat(() => bent().offset(0.8, { lineJoinType: "bevel" }))),
  "offset-miter": builds(flat(() => bent().offset(0.8, { lineJoinType: "miter" }))),
  "offset-inward": builds(flat(() => bent().offset(-0.8))),
  "offset-ring": builds(flat(() => at(10, 6, 0, 0).cut(round(1.5, 1, 0)).offset(0.5))),
  // brepjs cannot offset an ellipse that a slab can use, so its side follows the formula of the parallel curve
  "offset-ellipse": single(slab(() => drawParametricFunction((t) => {
    const c = Math.cos(2 * Math.PI * t), s = Math.sin(2 * Math.PI * t), n = Math.hypot(3 * c, 5 * s);
    return [5 * c + (3 * c) / n, 3 * s + (5 * s) / n];
  }, { pointsCount: 200, closeShape: true }))),
  "offset-away": refuses(/\.Nothing$/, /./, slab(() => at(10, 6, 0, 0).offset(-4))),
  "maps": builds(flat(() => bent().scale(1.5).rotate(25, [1, 2]).mirror([1, 2], [1, 0], "plane").stretch(1.4, [1, 1], [2, 0]))),
  "nested-loops": builds(flat(() => drawCircle(8).cut(drawCircle(6)).fuse(drawCircle(4).cut(drawCircle(2))))),
  "measures": builds(() => {
    const d = one(), b = d.boundingBox, [[x0, y0], [x1, y1]] = b.bounds;
    return { values: {
      box: bounds([x0, y0, 0, x1, y1, 0]), width: length(b.width), height: length(b.height),
      inside: flag(d.blueprint.isInside([9.5, 2.5])), outside: flag(d.blueprint.isInside([5, 5])),
    } };
  }),
  "sheet-extrude": single(() => sketchExtrude(on(holed(), "YZ", 3), 2.5)),
  "sheet-slanted": single(() => sketchExtrude(on(holed(), "XZ", 1), 3, { extrusionDirection: [0.3, -1, 0.2] })),
  "sheet-in-plane": refuses(/\.Degenerate$/, /./, () => sketchExtrude(on(holed(), "XY"), 1, { extrusionDirection: [1, 0, 0] })),
  "sheet-two-bodies": single(() => sketchExtrude(on(at(10, 4, 0, 0).cut(round(2.5, 1, 0)), "ZX", 2), -1.5)),
  "sheet-revolve": single(() => sketchRevolve(on(holed(), "XY"), [0, 1, 0], { origin: [1, 0, 0] })),
  "sheet-revolve-across": refuses(/\.CrossesAxis$/, /REVOLVE_FAILED/,
    () => sketchRevolve(on(at(6, 4, 5.5, 1), "XY"), [0, 1, 0], { origin: [5, 0, 0] })),
  "sheet-loft": single(() => sketchLoft(on(at(8, 6, 0, 0), "XY"), [on(at(4, 2, 1, 0.5), "XY", 5)], { ruled: true } as any)),
  "base-box": single(() => sketchExtrude(on(at(6, 4, 0, 0), "XY"), 5)),
  "punch": single(punched(4)),
  "punch-blind": single(punched(1.5)),
  "svg-path": builds(() => {
    const made = flat(everyKind)();
    return { ...made, files: { "outline.txt": (bytes: Buffer) => {
      // the class behind Drawing has no public name for its constructor
      const read = new (everyKind().constructor as any)(unwrap(importSVGPathD(bytes.toString())));
      const wrong = difference(area(unwrap(measureVolume(slab(() => read)())) / 2), made.values.area, { Area: 2e-5 });
      return wrong ? [`the area of the outline ${wrong}`] : [];
    } } };
  }),
  "points-along": single(slab(everyKind)),
  "as-arcs": single(slab(() => drawEllipse(5, 3))),
  "loops-meet": builds(() => {
    const plate = drawRectangle(4, 3).blueprint, meets = (r: number) => flag(plate.intersects(drawCircle(r).blueprint));
    return { values: { inside: meets(1.4), touching: meets(1.5), across: meets(1.6), around: meets(3) } };
  }),
  "directions": builds(() => {
    const left = (pen: Drawing) => flag(pen.blueprint.orientation === "counterClockwise");
    return { values: { left: left(draw([0, 0]).line(3, 0).line(3, 2).line(1, 4).close()), right: left(draw([0, 0]).threePointsArcTo([3, 0], [1, 1]).close()) } };
  }),
  // the walls lean inward by 10 degrees, which a ruled loft to the smaller outline builds in brepjs
  "punch-draft": single(() => {
    const by = 1.5 * Math.tan(Math.PI / 18), hole = at(3, 2, 1, 0.5).fuse(round(1, 2.5, 0.5));
    return unwrap(cut(box(10, 8, 4, { centered: true }), sketchLoft(on(hole, "XY", 2), [on(hole.offset(-by), "XY", 0.5)], { ruled: true } as any)));
  }),
  "punch-nothing": refusesAlone(/\.Nothing$/, "nothing lies below the sheet, and brepjs returns the block without a hole",
    () => cut(box(10, 8, 4, { centered: true }), sketchExtrude(on(at(3, 2, 0, 0), "XY", -9), -1))),
  "face-outline": single(() => {
    const top = unwrap(faceFinder().atDistance(0, [1, 1, 3]).findUnique(sketchExtrude(on(bent(), "XY"), 3))) as any;
    return sketchExtrude(sketchFaceOffset(top, -0.7), 1);
  }),
  // brepjs starts at a corner of the face and BloodCAD in its middle
  "face-drawing": single(() => {
    const top = unwrap(faceFinder().atDistance(0, [0, 0, 1]).findUnique(box(8, 6, 2, { centered: true }))) as any;
    return sketchExtrude(at(2, 1, 1, 0.5).translate(4, 3).sketchOnFace(top, "original") as any, 1, { extrusionDirection: [0, 0, 1] });
  }),
  // the "bounds" mode of brepjs does not stretch the drawing on this kernel, so its side draws the finished size
  "face-fitted": single(() => sketchExtrude(on(at(4, 3, 0, 0), "XY", 1), 1)),
  "wire-face": single(() => {
    const p: [number, number, number][] = [[6, 0, 0], [0, 6, 0], [0, 0, 6], [3, -1, 4]], n = 1 / Math.sqrt(3);
    const outline = unwrap(wireLoop(p.map((a, i) => line(a, p[(i + 1) % 4]!)))) as any;
    const hole = unwrap(wireLoop([circle(1, { at: [2, 2, 2], axis: [n, n, n] })])) as any;
    return unwrap(extrude(unwrap(face(outline, [hole])), [2 * n, 2 * n, 2 * n]));
  }),
  "bent-face": refuses(/\.NotFlat$/, /./, () => {
    const p: [number, number, number][] = [[0, 0, 0], [4, 0, 0], [4, 4, 1], [0, 4, 0]];
    return face(unwrap(wireLoop(p.map((a, i) => line(a, p[(i + 1) % 4]!)))) as any);
  }),
} satisfies Cases;
