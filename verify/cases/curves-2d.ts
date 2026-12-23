import { draw, drawCircle, drawEllipse, drawRectangle, drawRoundedRectangle, sketchExtrude, drawingToSketchOnPlane, type Drawing } from "brepjs/quick";
import { refuses, refusesAlone, single, type Cases } from "../harness.ts";

const slab = (make: () => Drawing) => () => sketchExtrude(drawingToSketchOnPlane(make(), "XY") as any, 2);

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
} satisfies Cases;
