import { compound, box, cylinder, drawEllipse, drawingToSketchOnPlane, drawRoundedRectangle, exportSTL, rotate, sketchExtrude, translate, unwrap } from "brepjs/quick";
import { builds, meshOf, refuses, type Cases } from "../harness.ts";
import { readStl } from "../mesh.ts";

const extruded = (drawing: any, height: number): any => sketchExtrude(drawingToSketchOnPlane(drawing, "XY") as any, height);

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
} satisfies Cases;
