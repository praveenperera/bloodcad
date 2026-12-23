import {
  box, cone, cylinder, fuse, intersect, sphere, bsplineApprox, circle, createPlane, curveIsClosed, cut, interpolateCurve, ellipseArc, bezier, draw, drawCircle, drawEllipse, drawParametricFunction, drawProjection, drawPointsInterpolation, drawPolysides, drawRectangle, drawRoundedRectangle,
  drawingChamfer, drawingFillet, helix, extrude, face, faceFinder, importSVGPathD, line, tangentArc, threePointArc, curveLength, curvePointAt, curveTangentAt, curveStartPoint, curveEndPoint,
  getBounds, measureArea, Sketcher, sketchCircle, sketchEllipse, sketchParametricFunction, sketchPolysides, sketchRectangle, sketchRoundedRectangle, measureDistance, measureVolume, polysideInnerRadius, sketchExtrude, sketchFaceOffset, sketchLoft, sketchRevolve, drawingToSketchOnPlane, unwrap, vertex, wireLoop, type Drawing,
} from "brepjs/quick";
import {
  arc2d, arc2dTangent, bezier2d, boundsCurve2d, circle2d, distanceBetweenCurves2d, ellipse2d, ellipseArc2d, evaluateCurve2d, intersectCurves2d, liftCurve2dToPlane, line2d,
  mirrorCurve2d, mirrorCurve2dAcrossAxis, offsetCurve2d, projectPointOnCurve2d, rotateCurve2d, scaleCurve2d, splitCurve2d, tangentCurve2d, translateCurve2d, trimCurve2d, typeCurve2d,
} from "brepjs/2d";
import { angle, area, bounds, count, difference, distance, flag, length, point, volume } from "../measure.ts";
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
/** Brepjs has no leaning walls for corners at arcs, so its side adds up the outlines at 41 depths by Simpson's rule */
const leaning = (side: 1 | -1) => builds(() => {
  const hole = at(4, 3, 0, 0).fuse(round(1.2, 2, 0)).cut(round(0.6, -2, 0)), lean = side * Math.tan(Math.PI / 18), steps = 40;
  let sum = 0;
  for (let i = 0; i <= steps; i++) {
    const outline = i === 0 ? hole : hole.offset(1.5 * lean * i / steps);
    sum += unwrap(measureVolume(sketchExtrude(on(outline, "XY"), 1))) * (i === 0 || i === steps ? 1 : i % 2 === 1 ? 4 : 2);
  }
  return { values: { removed: volume(sum * 1.5 / (3 * steps)) } };
}, { loose: { Volume: 0.006, why: "the facets of the curved walls are within 0.0005 mm" } });
/** A cap that sticks out on all sides of its stem, with a square hole beside the stem */
const capped = () => unwrap(cut(unwrap(fuse(box(10, 8, 2, { at: [1, 0.5, 7], centered: true }), box(4, 3, 6.5, { at: [-0.5, 0, 3.25], centered: true }))), box(1, 2, 9, { at: [4, 1, 7], centered: true })));
const unit = (v: number[]) => v.map((x) => x / Math.hypot(...v));
/** Length, ends, middle and direction of an edge or wire */
const wire = (name: string, e: any) => ({
  [`${name}-length`]: length(curveLength(e)),
  [`${name}-start`]: point(curveStartPoint(e) as any), [`${name}-end`]: point(curveEndPoint(e) as any),
  [`${name}-middle`]: point(curvePointAt(e, 0.5) as any), [`${name}-way`]: point(unit(curveTangentAt(e, 0.5) as any)),
});
const leaf = () => unwrap(bezier2d([[0, 0], [1, 3], [4, -2], [5, 1]]));
const bow = () => unwrap(arc2d([1, 0], [3, 1], [4, 4]));
/** Both ends and the middle, where the middle is at half of the parameter */
const curve = (name: string, c: any) => {
  const { first, last } = unwrap(boundsCurve2d(c)), at = (t: number) => point([...unwrap(evaluateCurve2d(c, t)), 0]);
  return { [`${name}-start`]: at(first), [`${name}-middle`]: at((first + last) / 2), [`${name}-end`]: at(last) };
};
/** A slice of 5 mm at half the height of a round part of 30 mm, 12 mm wide on a radius of 15 mm */
const slice = () => {
  const y = 40 * Math.tan(12 / 15 / 2);
  return sketchExtrude(on(draw([0, 0]).lineTo([40, -y]).lineTo([40, y]).close(), "XY", 12.5), 5);
};
/** A circle of 4 mm on a ball of 12 mm, as a cone from the center */
const ray = () => cone(0, 20 * Math.tan(4 / 12), 20);
const tube = (radius: number, bore: number) => unwrap(cut(cylinder(radius, 30), cylinder(bore, 40, { at: [0, 0, -5] })));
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
  "curve-part-gaps": builds(() => {
    const c = leaf(), far = unwrap(arc2d([0, 9], [2, 5], [4, 9])), { first, last } = unwrap(boundsCurve2d(far));
    const late = { first: 0.6, last: 1 }, early = { first, last: first + 0.3 * (last - first) };
    const gap = (a?: any, b?: any) => distance(unwrap(distanceBetweenCurves2d(c, far, a, b)));
    return { values: { late: gap(late), early: gap(undefined, early), both: gap(late, early) } };
  }, { loose: { Distance: 0.0003, why: "brepjs stops 0.0002 mm above the smallest distance when it gets bounds, which a search of all pairs of places shows" } }),
  // both smooth a ripple out of half a wave, and neither can find the wave exactly
  "wire-near-points": builds(() => {
    const points = Array.from({ length: 201 }, (_, i) => [0.2 * i, 5 * Math.sin(i * Math.PI / 200) + (i % 200 ? 0.05 * Math.SQRT2 * Math.sin(1.9 * i) : 0), 0] as [number, number, number]);
    const w = unwrap(bsplineApprox(points, { smoothing: [1, 10, 100], tolerance: 0.1 })) as any;
    return { values: { length: length(curveLength(w)), start: point(points[0]!), end: point(points[200]!), middle: length((curvePointAt(w, 0.5) as any)[1]) } };
  }, { loose: { Length: 0.03, why: "the points are off by 0.05 mm" } }),
  "wire-through-points": builds(() => {
    const points = Array.from({ length: 41 }, (_, i) => [5 * Math.cos(Math.PI * i / 20), 5 * Math.sin(Math.PI * i / 20), 0.1 * i] as [number, number, number]);
    const screw = unwrap(interpolateCurve(points)), ring = unwrap(interpolateCurve(points.slice(0, 40).map(([x, y]) => [x, y, 1]), { periodic: true }));
    return { values: {
      length: length(curveLength(screw)), start: point(curveStartPoint(screw) as any), end: point(curveEndPoint(screw) as any), middle: point(curvePointAt(screw, 0.5) as any),
      closed: flag(curveIsClosed(ring)), around: length(curveLength(ring)),
    } };
  }, { loose: { Length: 0.005, Point: 0.005, why: "both curves run through the points, but not in the same way between them" } }),
  "curve-makers": builds(() => {
    const deg = Math.PI / 180, xDir: [number, number] = [Math.cos(30 * deg), Math.sin(30 * deg)];
    return { values: {
      ...curve("line", unwrap(line2d([1, 2], [4, -3]))), ...curve("arc", bow()), ...curve("tangent", unwrap(arc2dTangent([1, 0], [1, 1], [4, 1]))),
      ...curve("circle", unwrap(circle2d([1, 2], 3))), ...curve("ellipse", unwrap(ellipse2d([1, 2], 5, 2, { xDir }))),
      ...curve("ellipse-arc", unwrap(ellipseArc2d([1, 2], 5, 2, 20 * deg, 130 * deg, { xDir }))), ...curve("bezier", leaf()),
    } };
  }),
  "curve-moves": builds(() => {
    const both = (name: string, move: (c: any) => any) => ({ ...curve(`${name}-bezier`, unwrap(move(leaf()))), ...curve(`${name}-arc`, unwrap(move(bow()))) });
    return { values: {
      ...both("shift", (c) => translateCurve2d(c, 2, -1)), ...both("turn", (c) => rotateCurve2d(c, (35 * Math.PI) / 180, [1, 2])),
      ...both("scale", (c) => scaleCurve2d(c, 1.5, [1, 2])), ...both("point", (c) => mirrorCurve2d(c, [1, 2])),
      ...both("axis", (c) => mirrorCurve2dAcrossAxis(c, [1, 0], [1, 2])), ...curve("offset", unwrap(offsetCurve2d(bow(), -0.5))),
    } };
  }),
  "curve-parts": builds(() => {
    const c = draw([0, 0]).cubicBezierCurveTo([5, 1], [1, 3], [4, -2]).done().blueprint.curves[0]!, on = c.value(0.4), back = c.clone();
    back.reverse();
    const [first, second] = c.splitAt([on]) as any[];
    return { values: {
      ...curve("part", unwrap(trimCurve2d(leaf(), 0.2, 0.7))), ...curve("back", { raw: back.wrapped }),
      ...curve("first", { raw: first.wrapped }), ...curve("second", { raw: second.wrapped }),
      place: distance(unwrap(c.parameter(on))), holds: flag(c.isOnCurve(on)), misses: flag(c.isOnCurve([2, 2])), away: distance(c.distanceFrom([2, 2])),
      line: flag(unwrap(typeCurve2d(leaf())) === "LINE"), circle: flag(/circle/i.test(unwrap(typeCurve2d(bow())))),
    } };
  }),
  "curve-on-plane": builds(() => ({ values: wire("bezier", unwrap(liftCurve2dToPlane(leaf(), { origin: [1, 2, 3], zDir: [1, 0, 0], xDir: [0, 1, 0], yDir: [0, 0, 1] } as any))) }),
    { loose: { Length: 3e-3, why: "brepjs measures the curve 0.0023 mm longer than a sum over 2,000,000 chords, which BloodCAD matches" } }),
  "boxes": builds(() => {
    const a = drawRectangle(4, 2).boundingBox, b = round(1, 3.5, 1).boundingBox, far = round(1, 9, 1).boundingBox;
    const meets = flag(!a.isOut(b)), apart = flag(!a.isOut(far));
    a.add(b);
    const [[x0, y0], [x1, y1]] = a.bounds;
    return { values: {
      both: bounds([x0, y0, 0, x1, y1, 0]), center: point([...a.center, 0]), width: length(a.width), height: length(a.height), meets, apart,
      inside: flag(a.containsPoint([3, 0.5])), outside: flag(a.containsPoint([9, 0.5])), beyond: flag(a.containsPoint(a.outsidePoint())),
    } };
  }),
  "path-ends": builds(() => {
    const pen = draw([1, 2]).lineTo([3, 3]).threePointsArcTo([2, 6], [4, 5]), open = pen.done().blueprint;
    const closed = draw([1, 2]).lineTo([3, 3]).threePointsArcTo([2, 6], [4, 5]).close().blueprint;
    return { values: {
      first: point([...open.firstPoint, 0]), last: point([...open.lastPoint, 0]), count: count(open.curves.length),
      "closed-count": count(closed.curves.length), "closed-first": point([...closed.firstPoint, 0]), "closed-last": point([...closed.lastPoint, 0]),
    } };
  }),
  "sketch-shapes": builds(() => {
    const plane = { plane: "XZ", origin: [1, 2, 3] } as const, up = (s: any) => sketchExtrude(s, 1.5);
    return { parts: {
      circle: up(sketchCircle(2, plane)), ellipse: up(sketchEllipse(3, 2, plane)), rectangle: up(sketchRectangle(4, 3, plane)),
      rounded: up(sketchRoundedRectangle(4, 3, 0.5, plane)), soft: up(sketchRoundedRectangle(6, 4, { rx: 2, ry: 1 }, plane)), polysides: up(sketchPolysides(3, 5, 0, plane)),
      function: up(sketchParametricFunction((t) => [3 * Math.cos(2 * Math.PI * t), 2 * Math.sin(2 * Math.PI * t)], plane, { pointsCount: 100, start: 0, stop: 1 })),
    } };
  }),
  "sketch-holes": builds(() => {
    const s = on(holed(), "YZ", 3).sketches[0], two = on(at(10, 4, 0, 0).cut(round(2.5, 1, 0)), "ZX", 2);
    return { values: {
      area: area(unwrap(measureArea(s.face()))), wires: count(s.sketches.length), outer: length(curveLength(s.outerSketch.wire)), inner: length(curveLength(s.innerSketches[0].wire)),
      normal: point(s.outerSketch.defaultDirection), faces: count(two.sketches.length), "two-area": area(two.sketches.reduce((sum: number, one: any) => sum + unwrap(measureArea(one.face())), 0)),
    } };
  }),
  "sketch-pen": builds(() => {
    // the Sketcher of brepjs bends an arc to the other side than its drawing pen
    const pen = () => new Sketcher("ZX", 1).lineTo([4, 1]).lineTo([3, 3]).sagittaArcTo([1, 4], -0.5), up = (s: any) => sketchExtrude(s, 1);
    return { parts: { plain: up(pen().close()), mirrored: up(pen().closeWithMirror()), cut: up(pen().closeWithCustomCorner(0.4)) } };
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
    // where a circle starts when only its axis is given
    ...Object.fromEntries(([[1, 0, 0], [0, 1, 0], [0, 0, 1], [-1, 0, 0], [0, -1, 0], [0, 0, -1], [1, 1, 1], [-3, 1, 2], [2, -3, -1]] as [number, number, number][])
      .map((axis, i) => [`circle-start-${i}`, point(curveStartPoint(circle(2, { axis })) as any)])),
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
  "maps-about-the-middle": builds(() => ({ parts: { larger: slab(() => bent().scale(1.3))(), mirrored: slab(() => bent().mirror([1, 2]))() } })),
  "copies": builds(() => {
    const d = bent().cut(round(1, 1.5, 1.5)), copy = d.clone().translate(20, 0);
    return { parts: { first: slab(() => d)(), copy: slab(() => copy)() } };
  }),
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
  "sheet-loft-holes": single(() => {
    const leaning = createPlane([1, 0, 6], [1, 0, 0], [0, 0.2, 1]);
    return on(bent().cut(round(1, 1.5, 1.5)), "XY").sketches[0].loftWith((bent().cut(round(0.6, 2, 2.5)).sketchOnPlane(leaning) as any).sketches[0], { ruled: true });
  }),
  "sheet-loft-round": single(() => sketchLoft(on(at(6, 6, 1, 2), "XZ"), [on(round(2, 2, 2.5), "XZ", 7)], { ruled: true } as any)),
  "sheet-loft-smooth": single(() => sketchLoft(on(round(5, 0, 0), "XY"), [on(round(3, 0, 0), "XY", 4), on(round(5, 0, 0), "XY", 8)], { ruled: false } as any)),
  "sheet-loft-order": single(() => {
    // brepjs takes holes in the order of both drawings
    const low = at(12, 6, 0, 0).cut(at(2, 1, -3, 0)).cut(at(1, 3, 3, 0)), high = at(10, 5, 0, 0).cut(at(1, 1, -3, 0.5)).cut(at(1, 2, 3, 0.5));
    return on(low, "XY").loftWith(on(high, "XY", 4), { ruled: true });
  }),
  "sheet-loft-tip": single(() => sketchLoft(on(at(6, 4, 0, 0), "XY", 1), [], { ruled: true, endPoint: [1, 0.5, 9] } as any)),
  "sheet-loft-uneven": refuses(/\.Mismatch$/, /./, () => on(holed(), "XY").loftWith(on(at(6, 4, 5, 1), "XY", 4), { ruled: true })),
  "sheet-twist": single(() => sketchExtrude(on(holed(), "YZ", 3), 8, { twistAngle: 90 })),
  "sheet-shrink": single(() => sketchExtrude(on(holed(), "YZ", 3), 8, { extrusionProfile: { profile: "linear", endFactor: 0.5 } })),
  "sheet-s-curve": single(() => sketchExtrude(on(holed(), "YZ", 3), 8, { extrusionProfile: { profile: "s-curve", endFactor: 0.5 } })),
  "sheet-sweep": single(() => (draw([1, 2]).lineTo([7, 2]).tangentArcTo([10, 5]).done().sketchOnPlane("XY", 3) as any)
    .sweepSketch((plane: any) => draw([0.5, -0.5]).lineTo([-1, -0.5]).lineTo([0.5, 0.8]).close().sketchOnPlane(plane))),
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
  "punch-draft-arcs": leaning(-1),
  "punch-wider-arcs": leaning(1),
  "punch-draft-closed": refuses(/\.Nothing$/, /./, () => unwrap(measureVolume(sketchExtrude(on(at(6, 1, 0, 0).offset(-2 * Math.tan(Math.PI / 9)), "XY"), 1)))),
  "punch-that-widens": single(() => {
    const by = 1.5 * Math.tan(Math.PI / 18), down = (top: Drawing, bottom: Drawing) => sketchLoft(on(top, "XY", 2), [on(bottom, "XY", 0.5)], { ruled: true } as any);
    const slot = down(at(3, 2, 1, 0.5), at(3 + 2 * by, 2 + 2 * by, 1, 0.5)), cone = down(round(0.5, 1, 3), round(0.5 + by, 1, 3));
    return unwrap(cut(unwrap(cut(box(10, 8, 4, { centered: true }), slot)), cone));
  }),
  "punch-nothing": refusesAlone(/\.Nothing$/, "nothing lies below the sheet, and brepjs returns the block without a hole",
    () => cut(box(10, 8, 4, { centered: true }), sketchExtrude(on(at(3, 2, 0, 0), "XY", -9), -1))),
  "shadow-from-above": single(() => {
    // brepjs draws every edge of the cap and the hole on its own, so its box gives the outline
    const box = drawProjection(capped(), "XY").visible.boundingBox, [[x, y], [right, top]] = box.bounds;
    return sketchExtrude(on(at(right - x, top - y, (x + right) / 2, (y + top) / 2).cut(at(1, 2, 4, 1)), "XY"), 1);
  }),
  // from the front the only line inside of the T is the lower edge of the cap, so the T is drawn from its corners
  "shadow-from-the-front": single(() => sketchExtrude(on(at(10, 2, 1, 7).fuse(at(4, 6.5, -0.5, 3.25)), "XY"), 1)),
  // brepjs draws the three inner edges too. Its corners lie 2 * sqrt(2/3) from the axis
  "shadow-of-a-cube-on-its-corner": single(() => sketchExtrude(on(drawPolysides(2 * Math.sqrt(2 / 3), 6), "XY"), 1)),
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
  // brepjs draws on a round face, but makes no solid of it, so its side has the exact shapes
  "round-slot": single(() => unwrap(cut(tube(15, 12), slice()))),
  "round-pocket": single(() => unwrap(cut(cylinder(15, 30), unwrap(intersect(tube(20, 14), slice()))))),
  "round-boss-cone": single(() => {
    const [sin, cos] = [5 / 13, 12 / 13], spot = (far: number, h: number): [number, number] => [far * sin + h * cos, 48 - far * cos + h * sin];
    // the foot lies in the cone, so that the two solids overlap
    const side = draw(spot(35, -1)).lineTo(spot(43, -1)).lineTo(spot(43, 0.6)).lineTo(spot(35, 0.6)).close(), y = 40 * Math.tan(0.15 / sin);
    const wedge = sketchExtrude(on(draw([0, 0]).lineTo([40, -y]).lineTo([40, y]).close(), "XY", 0), 24);
    return unwrap(fuse(cone(20, 10, 24), unwrap(intersect(sketchRevolve(on(side, "XZ"), [0, 0, 1]), wedge))));
  }),
  "round-boss-ball": single(() => unwrap(fuse(sphere(12), unwrap(intersect(sphere(13), ray()))))),
  "round-hole-ball": single(() => unwrap(cut(unwrap(cut(sphere(12), sphere(9))), ray()))),
  "round-fitted": single(() => unwrap(fuse(cylinder(10, 30), unwrap(intersect(tube(11, 9),
    sketchExtrude(on(draw([0, 0]).lineTo([40, -40]).lineTo([40, 40]).close(), "XY", 7.5), 15)))))),
  "round-wires": builds(() => {
    const ring = circle(10 * Math.sin(0.4), { at: [0, 0, 10 * Math.cos(0.4)] });
    return { values: { ...wire("slanted", helix(2, 5, 3)), "ring-length": length(curveLength(ring)), "ring-start": point([10 * Math.sin(0.4), 0, 10 * Math.cos(0.4)]) } };
  }),
  "round-hole-solid": refusesAlone(/\.TooDeep\(/, "the walls of the hole meet at the axis, and brepjs cuts a wedge that ends there", () => unwrap(cut(cylinder(15, 30), slice()))),
  "round-boss-too-wide": refusesAlone(/\.TooSteep\(/, "a drawing shrinks too much so far around a ball, and brepjs has no such limit",
    () => unwrap(fuse(sphere(12), unwrap(intersect(sphere(13), cone(0, 20 * Math.tan(14 / 12), 20)))))),
} satisfies Cases;
