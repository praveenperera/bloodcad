import {
  box, checkInterference, cut, cylinder, draw, drawingToSketchOnPlane, getBounds, intersect, measureArea, measureDistance, measureVolume, measureVolumeProps, sketchExtrude, translate, unwrap, vertex, type Vec3,
} from "brepjs/quick";
import { builds, type Cases } from "../harness.ts";
import { area, bounds, distance, point, volume } from "../measure.ts";

const upright = (): any => {
  const tee = draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([1, 3]).lineTo([0, 3]).close();
  return sketchExtrude(drawingToSketchOnPlane(tee, "XY") as any, 2);
};

export default {
  "measurements": builds(() => {
    const part = upright(), b = getBounds(part);
    return {
      values: {
        volume: volume(unwrap(measureVolume(part))), area: area(unwrap(measureArea(part))),
        center: point([...unwrap(measureVolumeProps(part)).centerOfMass]),
        bounds: bounds([b.xMin, b.yMin, b.zMin, b.xMax, b.yMax, b.zMax]),
      },
      parts: { drilled: unwrap(cut(box(6, 5, 2, { centered: true }), cylinder(1, 9, { at: [0.5, 0, 0], centered: true }))) },
    };
  }),
  "distance-to-a-point": builds(() => {
    const part = upright(), to = (at: Vec3) => distance(unwrap(measureDistance(vertex(at), part)));
    return { values: { corner: to([6, -1, 3]), edge: to([2, 2, 4]), face: to([0.5, 2, -3]) } };
  }),
  "interference": builds(() => {
    const part = box(4, 4, 4, { centered: true }), near = translate(part, [3, 2, 1]), far = translate(part, [9, 0, 1]);
    const [one, two] = [near, far].map((other) => unwrap(checkInterference(part, other)));
    if (!one!.hasInterference || two!.hasInterference) throw new Error("brepjs sees the overlap differently");
    return { values: { shared: volume(unwrap(measureVolume(unwrap(intersect(part, near))))), gap: distance(two!.minDistance) } };
  }),
} satisfies Cases;
