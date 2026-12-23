import {
  adjacentFaces, box, checkAllInterferences, checkInterference, classifyPointOnFace, clone, colorFaces, colorShape, compound, cone, cornerFinder, createDistanceQuery, curveAxis, curveEndPoint, curveIsClosed, curveLength, curvePointAt, curveStartPoint, curveTangentAt, cut, cylinder, describe, draw, drawingToSketchOnPlane, edgeFinder, edgesOfFace, extrude, faceAxis, faceCenter, faceFinder, facesOfEdge, facesOfVertex, findFacesByTag, flipOrientation, fuse, getBounds, getEdges, getFaceColor, getFaces, getOrientation, getShapeColor, getShells, getSolids, getSurfaceType, getTagMetadata, getVertices, innerWires, intersect, isSameShape, isValid, measureArea, measureCurvatureAt, measureDistance, measureDistanceProps, measureLength, measureLinearProps, measureSurfaceProps, measureVolume, measureVolumeProps, normalAt, outerWire, polygon, principalBoundingBox, projectPointOnFace, removeHolesFromFace, rotate, setTagMetadata, sharedEdges, simplify, sketchExtrude, solidFromShell, sphere, tagFaces, torus, translate, unwrap, uvCoordinates, vertex, vertexFinder, vertexPosition, verticesOfEdge, verticesOfFace, wireFinder, wiresOfFace, type Vec3,
} from "brepjs/quick";
import { assignRoles, createDerivedFaceRef, createEdgeRef, createRef, cutWithEvolution, filletWithEvolution, resolveDerivedFaceRef, resolveEdgeRef, resolveRef, updateRoles } from "brepjs";
import { builds, refuses, refusesAlone, type Cases } from "../harness.ts";
import { area, bounds, count, distance, flag, length, point, text, volume } from "../measure.ts";

const upright = (): any => {
  const tee = draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([1, 3]).lineTo([0, 3]).close();
  return sketchExtrude(drawingToSketchOnPlane(tee, "XY") as any, 2);
};
const drilled = (): any => unwrap(cut(box(6, 5, 2, { centered: true }), cylinder(1, 9, { at: [0.5, 0, 0], centered: true })));
/** A plate with a round hole beside its center */
const plate = (): any => unwrap(cut(box(30, 20, 10, { centered: true }), cylinder(3, 20, { at: [5, 0, 0], centered: true })));
const areaOf = (faces: any[]) => area(faces.reduce((sum, face) => sum + unwrap(measureArea(face)), 0));
const spot = (p: Vec3) => point([...p]);
const one = <T>(all: T[]): T => { if (all.length !== 1) throw new Error(`expected one, found ${all.length}`); return all[0]!; };
const topOf = (part: any): any => one(faceFinder().inDirection("Z").when((f) => faceCenter(f)[2] > 0).findAll(part));
/** A plate with a hole, and where its faces went. References from one size find the faces of another */
const bored = (x: number, thick: number): any => {
  const raw = box(x, 20, thick), roles = new Map([["plate", assignRoles(raw, "box")]]);
  const { shape, evolution } = unwrap(cutWithEvolution(raw, cylinder(3, 40, { at: [10, 10, 0], centered: true })));
  return { raw, shape, roles: updateRoles(roles, "plate", evolution) };
};
const found = (r: any): any => { if (r.reason) throw new Error(r.reason); return r.face ?? r.edge; };
const topRef = () => { const { raw } = bored(30, 10); return createRef("plate", "box:top", one(faceFinder().inDirection("Z").when((f) => faceCenter(f)[2] > 5).findAll(raw))); };
/** The plate without the part inside a box, with the top of the plate looked up afterwards */
const topAfter = (x: number, at: Vec3): any => {
  const { shape, roles } = bored(30, 10);
  const next = unwrap(cutWithEvolution(shape, box(x, 40, 20, { at })));
  return found(resolveRef(topRef(), updateRoles(roles, "plate", next.evolution), next.shape));
};
/** Facets with corners on a circle are a little shorter than the circle */
const facets = { loose: { Length: 0.03, Area: 0.2, Point: 1e-3, Distance: 1e-3, why: "BloodCAD measures the facets of round shapes" } };

export default {
  "measurements": builds(() => {
    const part = upright(), b = getBounds(part);
    return {
      values: {
        volume: volume(unwrap(measureVolume(part))), area: area(unwrap(measureArea(part))),
        center: point([...unwrap(measureVolumeProps(part)).centerOfMass]),
        bounds: bounds([b.xMin, b.yMin, b.zMin, b.xMax, b.yMax, b.zMax]),
      },
      parts: { drilled: drilled() },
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
  "face-finders": builds(() => {
    const part = plate(), find = faceFinder(), all = (f: any) => count(f.findAll(part).length), plane = find.ofSurfaceType("PLANE");
    const up = topOf(part), wedge: any = unwrap(extrude(unwrap(polygon([[0, 0, 0], [4, 0, 0], [0, 4, 0]])), 3));
    return {
      values: {
        "all": all(find), "along-z": all(plane.inDirection("Z")), "along-z-area": areaOf(plane.parallelTo("Z").findAll(part)),
        "round": all(find.ofSurfaceType("CYLINDRE")), "flat": all(plane),
        "of-area": all(find.ofArea(300)), "of-loose-area": all(find.ofArea(290, 11)),
        "fifteen-away": all(find.atDistance(15)), "ten-from-a-point": all(find.atDistance(10, [5, 0, 15])),
        "not-along-x": all(plane.not((f) => f.inDirection("X"))),
        "either": all(find.either([(f) => f.ofSurfaceType("CYLINDRE"), (f) => f.ofArea(200)])),
        "both": all(plane.inDirection("X").and(find.ofArea(200))), "one-or-other": all(find.ofArea(300).or(find.ofArea(200))),
        "listed": all(find.inList([up])), "above": all(find.when((f) => faceCenter(f)[2] > 4.9)),
        "fits": flag(plane.inDirection("Z").shouldKeep(up)), "up": spot(faceCenter(unwrap(find.inList([up]).findUnique(part)))),
        "sloped": count(find.inDirection("X", 45).findAll(wedge).length),
      },
    };
  }, facets),
  "edge-finders": builds(() => {
    const part = plate(), line = edgeFinder().ofCurveType("LINE"), all = (f: any) => count(f.findAll(part).length);
    // the seam of the hole is a line of 10 mm that exact surfaces have and a mesh does not
    const outer = line.not((f) => f.when((e) => Math.abs(curvePointAt(e)[1]) < 9 && Math.abs(curvePointAt(e)[0]) < 14));
    const corner = unwrap(outer.inDirection("Z").when((e) => curvePointAt(e)[0] > 0 && curvePointAt(e)[1] > 0).findUnique(part));
    return {
      values: {
        "straight": all(outer), "round": all(edgeFinder().ofCurveType("CIRCLE")), "along-x": all(outer.parallelTo("X")),
        "across-z": all(outer.inDirection("Z", 90)), "of-length": all(edgeFinder().ofLength(20)),
        "at-distance": all(outer.atDistance(Math.sqrt(325))), "neither": all(outer.not((f) => f.ofLength(10))),
        "listed": all(outer.inList([corner])), "corner": spot(curvePointAt(corner)),
      },
    };
  }),
  "vertex-and-loop-finders": builds(() => {
    const part = upright(), find = vertexFinder(), wires = wireFinder(), all = (f: any) => count(f.findAll(part).length);
    const long = wires.ofEdgeCount(6).findAll(part)[0]!;
    return {
      values: {
        "all": count(getVertices(part).length), "at": all(find.atPosition([4, 1, 2])), "within": all(find.withinBox([0, 0, 0], [1, 1, 2])),
        "at-distance": all(find.atDistance(3)), "nearest": spot(vertexPosition(unwrap(find.nearestTo([5, 3, 5]).findUnique(part)))),
        "walks": all(wires.isClosed()), "short-walks": all(wires.ofEdgeCount(4)), "long-walks": all(wires.ofEdgeCount(6)),
        "upper": all(vertexFinder().when((v) => vertexPosition(v)[2] > 1)), "listed-walks": all(wires.inList([long])),
        "walks-by-test": all(wires.when((w) => curveLength(w) > 11)), "walk-fits": flag(wires.ofEdgeCount(6).shouldKeep(long)),
      },
    };
  }),
  "neighbors": builds(() => {
    const part = upright(), up = unwrap(faceFinder().inDirection("Z").atDistance(2).findUnique(part));
    const side = unwrap(faceFinder().inDirection("Y").atDistance(3).findUnique(part)), shared = one(sharedEdges(up, side));
    const corner = unwrap(vertexFinder().nearestTo([1, 1, 2]).findUnique(part)), ends = verticesOfEdge(shared);
    return {
      values: {
        "edges": count(getEdges(part).length), "faces": count(getFaces(part).length),
        "edges-of-face": count(edgesOfFace(up).length), "beside": count(adjacentFaces(part, up).length),
        "beside-the-side": count(adjacentFaces(part, side).length), "corners-of-face": count(verticesOfFace(side).length),
        "faces-at-corner": count(facesOfVertex(part, corner).length), "faces-of-edge": areaOf(facesOfEdge(part, shared)),
        "shared-length": length(curveLength(shared)), "shared-ends": count(ends.length), "shared-middle": spot(curvePointAt(shared)),
      },
    };
  }),
  "edge-curves": builds(() => {
    const part = plate(), rim = edgeFinder().ofCurveType("CIRCLE").findAll(part)[0]!;
    const line = unwrap(edgeFinder().parallelTo("X").when((e) => curvePointAt(e)[1] > 0 && curvePointAt(e)[2] > 0).findUnique(part));
    const [a, b] = [curveStartPoint(line), curveEndPoint(line)].sort((p, q) => p[0] - q[0]) as [Vec3, Vec3];
    return {
      values: {
        "rim-closed": flag(curveIsClosed(rim)), "line-closed": flag(curveIsClosed(line)),
        "rim-length": length(curveLength(rim)), "line-length": length(unwrap(measureLength(line))),
        "rim-axis-along-z": distance(Math.abs(curveAxis(rim)!.direction[2])), "low-end": spot(a), "high-end": spot(b),
        "middle": spot(curvePointAt(line)), "quarter-from-middle": distance(Math.abs(curvePointAt(line, 0.25)[0] - curvePointAt(line, 0.5)[0])),
        "tangent-along-x": distance(Math.abs(curveTangentAt(line)[0])),
        "turned-around": flag(getOrientation(flipOrientation(line)) !== getOrientation(line)),
      },
    };
  }, facets),
  "face-queries": builds(() => {
    const part = plate(), up = topOf(part), wall = unwrap(faceFinder().ofSurfaceType("CYLINDRE").findUnique(part)), axis = faceAxis(wall)!;
    if (unwrap(getSurfaceType(up)) !== "PLANE") throw new Error("the top is not flat");
    const placed = (p: Vec3) => text(classifyPointOnFace(up, p));
    return {
      values: {
        "normal": spot(normalAt(up, [-10, 3, 9])), "wall-normal": spot(normalAt(wall, [2, 0, 1])), "center": spot(faceCenter(up)),
        "area": areaOf([up]), "projected": spot(unwrap(projectPointOnFace(up, [-10, 3, 9])).point),
        "on-material": placed([-10, 3, 5]), "in-the-hole": placed([5, 0, 5]), "at-the-edge": placed([15, 3, 5]),
        "wall-axis": distance(Math.abs(axis.direction[2])), "wall-axis-from-center": distance(axis.origin[0]), "wall-radius": distance(3),
        "outer-length": length(curveLength(outerWire(up))), "all-walks": count(wiresOfFace(up).length), "inner-walks": count(innerWires(up).length),
      },
    };
  }, facets),
  "faces-of-a-file": builds(() => {
    const at: Vec3 = [-8, 0, 5];
    let part = unwrap(fuse(plate(), sphere(4, { at })));
    part = unwrap(cut(part, cone(2, 6, 4, { at: [5, 0, 1] })));
    part = unwrap(cut(part, torus(6, 0.5, { at })));
    const kind = (name: string) => getFaces(part).filter((f) => unwrap(getSurfaceType(f)) === name);
    const ring = faceAxis(one(kind("TORUS")))!, lean = faceAxis(one(kind("CONE")))!, dome = one(kind("SPHERE")), wall = one(kind("CYLINDRE"));
    const bend = (face: any, p: Vec3) => Math.abs(1 / unwrap(measureCurvatureAt(face, ...uvCoordinates(face, p))).mean);
    return {
      values: {
        "flat": count(kind("PLANE").length), "all": count(getFaces(part).length),
        "dome": distance(bend(dome, [-8, 2.4, 8.2])), "wall": distance(bend(wall, [2, 0, 0]) / 2),
        "ring-axis": point([ring.origin[0], ring.origin[1], 0]), "cone-axis": point([lean.origin[0], lean.origin[1], Math.abs(lean.direction[2])]),
      },
    };
  }),
  "profile-of-a-face": builds(() => {
    const up = topOf(plate());
    return { parts: { "with-hole": unwrap(extrude(up, 2)), "filled": unwrap(extrude(removeHolesFromFace(up) as any, 2)) } };
  }),
  "curvature": builds(() => {
    const part = plate(), wall = unwrap(faceFinder().ofSurfaceType("CYLINDRE").findUnique(part)), ball = getFaces(sphere(5))[0]!, up = topOf(part);
    const at = (face: any, p: Vec3) => unwrap(measureCurvatureAt(face, ...uvCoordinates(face, p)));
    const bore = at(wall, [2, 0, 0]), round = at(ball, [1, 2, 4]), flat = at(up, [0, 0, 5]);
    return {
      values: {
        "wall-mean": distance(Math.abs(bore.mean)), "wall-gaussian": distance(bore.gaussian),
        "ball-mean": distance(Math.abs(round.mean)), "ball-gaussian": distance(round.gaussian), "flat-mean": distance(flat.mean),
      },
    };
  }),
  "mass-properties": builds(() => {
    const part = upright(), p = unwrap(measureVolumeProps(part)), skin = unwrap(measureSurfaceProps(part)), wires = unwrap(measureLinearProps(part));
    const both = unwrap(measureVolumeProps(compound([part, translate(part, [0, 0, 7])]) as any));
    return {
      values: {
        "volume": volume(p.volume), "center": spot(p.centerOfMass), "area": area(skin.area), "skin-center": spot(skin.centerOfMass),
        "edge-length": length(wires.length), "edge-center": spot(wires.centerOfMass), "pair-volume": volume(both.volume), "pair-center": spot(both.centerOfMass),
      },
    };
  }),
  "main-box": builds(() => {
    const bar = translate(rotate(rotate(box(3, 40, 9, { centered: true }), 30, { axis: [0, 0, 1] }), 20, { axis: [1, 0, 0] }), [1, 2, 3]);
    const b = unwrap(principalBoundingBox(bar));
    // brepjs orders the sides by inertia, BloodCAD by length
    const long = b.size.indexOf(Math.max(...b.size)), axis = b.axes[long]!, up = Math.sign(axis[1]);
    return { values: { size: point([...b.size].sort((a, c) => c - a)), center: spot(b.center), "long-axis": point(axis.map((x) => x * up)) } };
  }),
  "nearest-points": builds(() => {
    const part = upright(), tip = translate(rotate(rotate(box(2, 2, 2, { centered: true }), 45, { axis: [1, 0, 0] }), 30, { axis: [0, 1, 0] }), [9, 0.5, 1]);
    const props = unwrap(measureDistanceProps(part, tip)), query = unwrap(createDistanceQuery(part));
    const far = unwrap(query.distanceTo(translate(tip, [5, 0, 0]))), again = unwrap(query.distanceTo(tip));
    // its first point is a corner of the part that is farther away than its own distance, so only the second one counts
    const q = props.point2;
    return {
      values: {
        gap: distance(props.distance), across: distance(unwrap(measureDistance(vertex(q), part))), "on-the-tip": spot(q),
        farther: distance(far), "same-again": distance(again),
      },
    };
  }),
  "clashes": builds(() => {
    const part = box(4, 4, 4, { centered: true }), parts = [part, translate(part, [3, 2, 1]), translate(part, [0, 0, 4]), translate(part, [0, -4.1, 0])];
    const listed = (room?: number) => text(checkAllInterferences(parts, room).map(({ i, j }) => `${i}-${j}`).join(" "));
    return { values: { touching: listed(), "within-a-tenth": listed(0.11) } };
  }),
  "bodies-and-surfaces": builds(() => {
    const hollow = unwrap(cut(box(6, 6, 6, { centered: true }), box(4, 4, 4, { centered: true })));
    const both = compound([hollow, translate(box(1, 2, 3, { centered: true }), [9, 0, 0])]), sum = describe(both), bodies = getSolids(both);
    return {
      values: {
        "bodies": count(bodies.length), "surfaces": count(getShells(both).length), "faces": count(sum.faceCount), "edges": count(sum.edgeCount),
        "corners": count(sum.vertexCount), "crosses-itself": flag(!sum.valid || !isValid(both)), "walks": count(sum.wireCount),
        "bounds": bounds([sum.bounds.xMin, sum.bounds.yMin, sum.bounds.zMin, sum.bounds.xMax, sum.bounds.yMax, sum.bounds.zMax]),
      },
      parts: { hollow: bodies[0], small: bodies[1] },
    };
  }),
  "broken-mesh-repaired": builds(() => ({ parts: { repaired: drilled() } })),
  "simplified": builds(() => {
    // brepjs keeps both halves of each face until it is told to join them
    const half = box(3, 5, 2, { at: [-1.5, 0, 0], centered: true }), other = box(3, 5, 2, { at: [1.5, 0, 0], centered: true });
    const block = unwrap(simplify(unwrap(fuse(half, other))));
    const plain = unwrap(cut(block, cylinder(1, 9, { at: [0.5, 0, 0], centered: true })));
    return { values: { faces: count(getFaces(plain).length) }, parts: { plain } };
  }),
  "copies": builds(() => {
    const part = drilled();
    return {
      values: { itself: flag(isSameShape(part, part)), moved: flag(isSameShape(part, translate(part, [1, 0, 0]))), other: flag(isSameShape(part, plate())) },
      parts: { copy: unwrap(clone(part)) },
    };
  }),
  "sketch-corners": builds(() => {
    const sketch: any = draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([0, 3]).close(), shape = sketch.blueprint;
    const find = cornerFinder(), all = (f: any) => count(f.find(shape).length);
    return {
      values: {
        "right": all(find.ofAngle(90)), "at": all(find.atPoint([4, 1])), "at-distance": all(find.atDistance(3)),
        "near-another": all(find.atDistance(1, [0, 1])), "within": all(find.inBox([-1, -1], [1, 1])),
        "listed": all(find.inList([[0, 0], [9, 9]])), "not-right": all(find.not((f) => f.ofAngle(90))),
        "either": all(find.either([(f) => f.atPoint([0, 0]), (f) => f.atDistance(3)])),
        "right-of-two": all(find.when((c) => c.point[0] > 2 && find.shouldKeep(c))),
      },
    };
  }),
  "colors-and-tags": builds(() => {
    const part = box(4, 4, 4, { centered: true }), up = topOf(part), side = unwrap(faceFinder().when((f) => faceCenter(f)[0] > 1).findUnique(part));
    const painted: any = setTagMetadata(tagFaces(colorFaces(colorShape(part, "#0000ff"), [up], "#ff0000"), [up], "lid"), "lid", { layer: "top" });
    const hex = (c: any) => c ? `#${c.slice(0, 3).map((x: number) => Math.round(x * 255).toString(16).padStart(2, "0")).join("")}`.toUpperCase() : "none";
    const bored = unwrap(cut(painted, cylinder(1, 9, { centered: true })));
    return {
      values: {
        "up": text(hex(getFaceColor(painted, up))), "side": text(hex(getFaceColor(painted, side) ?? getShapeColor(painted))),
        "whole": text(hex(getShapeColor(painted))), "tagged": count(findFacesByTag(painted, "lid").length),
        "note": text(String(getTagMetadata(painted, "lid")?.layer)), "up-after-a-cut": text(hex(getFaceColor(bored, topOf(bored)))),
      },
    };
  }),
  "named-faces": builds(() => {
    const old = bored(30, 10), top = topRef(), side = one(faceFinder().inDirection("X").when((f) => faceCenter(f)[0] > 20).findAll(old.shape));
    const line = one(sharedEdges(found(resolveRef(top, old.roles, old.shape)), side)), rim = createEdgeRef("plate", line, old.shape, old.roles)!;
    const round = createDerivedFaceRef("plate", "fillet", line, old.shape, old.roles)!;
    return {
      values: Object.fromEntries([[30, 10], [50, 6]].flatMap(([x, thick]) => {
        const now = bored(x!, thick!), edge = found(resolveEdgeRef(rim, now.roles, now.shape));
        const soft = unwrap(filletWithEvolution(now.shape, [edge], 2)), after = updateRoles(now.roles, "plate", soft.evolution);
        return [
          [`top-${x}`, areaOf([found(resolveRef(top, now.roles, now.shape))])], [`rim-${x}`, length(unwrap(measureLength(edge)))],
          [`round-${x}`, areaOf([found(resolveDerivedFaceRef(round, after, soft.shape))])], [`top-after-${x}`, areaOf([found(resolveRef(top, after, soft.shape))])],
        ];
      })),
    };
  }, facets),
  "named-face-in-two-pieces": refusesAlone(/Several/, "brepjs takes the piece that looks most like the old face", () => topAfter(4, [20, -5, 5])),
  "named-face-gone": refusesAlone(/Gone/, "brepjs takes the new top, as it looks like the old one", () => topAfter(60, [-5, -5, 5])),
  "two-faces-match": refuses(/more than one|Several/i, /unique/, () => faceFinder().inDirection("X").ofSurfaceType("PLANE").findUnique(plate())),
  "no-edge-matches": refuses(/NotFound/i, /unique/, () => edgeFinder().ofLength(77).findUnique(plate())),
  "color-without-digits": refusesAlone(/BadColor/, "brepjs reads it as a color with parts that are not numbers", () => colorShape(box(1, 1, 1), "#nothex")),
  "open-surface-as-a-solid": refuses(/./, /./, () => {
    const five = getFaces(box(4, 4, 4, { centered: true })).filter((f) => faceCenter(f)[2] < 1);
    return solidFromShell(five[0] as any);
  }),
  "nothing-to-weigh": refusesAlone(/Empty/, "brepjs gives a weight of zero at the origin, which reads as a real part", () => measureVolumeProps(compound([]) as any)),
} satisfies Cases;
