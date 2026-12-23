import {
  addChild, addMate, box, collectShapes, countNodes, createAssemblyNode, curvePointAt, cut, cylinder, DEG2RAD, draw, drawingToSketchOnPlane, edgeFinder, faceCenter, faceFinder, findNode, fuse, gearGeometry, getBounds,
  makeExternalGear, makeInternalGear, makePlanetaryGear, measureVolume, planetPlacements, RAD2DEG, removeChild, rotate, sketchExtrude, solveAssembly, translate, unwrap,
  updateNode, validatePlanetary, vertexFinder, vertexPosition, walkAssembly, type AssemblyNode, type ExternalGearParams, type InternalGearParams, type MateConstraint, type PlanetaryGearParams, type PlanetPlacementParams,
} from "brepjs/quick";
import { builds, refuses, refusesAlone, type Built, type Cases } from "../harness.ts";
import { angle, count, distance, flag, point, text } from "../measure.ts";

type Point = [number, number, number];

type Tube = [from: number, to: number];
/** brepjs leaves sharp roots and no undercut, so a tube over the roots of both leaves the teeth to compare */
const covered = (solid: any, [from, to]: Tube, at: Point = [0, 0, 0]) => {
  const { zMax } = getBounds(solid);
  const whole = cylinder(to, zMax, { at });
  return unwrap(fuse(solid, from === 0 ? whole : unwrap(cut(whole, cylinder(from, 3 * zMax, { at, centered: true }))))) as any;
};

const sized = (gear: ReturnType<typeof makeExternalGear>, tube: Tube, more: (made: any) => Built["values"] = () => ({})) => {
  const made = unwrap(gear);
  return {
    parts: { part: covered(made.solid, tube) },
    values: {
      "pitch-diameter": distance(made.pitchDiameter), "base-diameter": distance(made.baseDiameter),
      "tip-diameter": distance(made.tipDiameter), "root-diameter": distance(made.rootDiameter),
      ...more(made),
    },
  };
};
// 20 points for each flank put the curve of brepjs far closer to the involute than the facets that it judges
const external = (params: ExternalGearParams, tube: Tube, more?: (made: any) => Built["values"]) => builds(() => sized(makeExternalGear({ samples: 20, ...params }), tube, more));
const internal = (params: InternalGearParams, tube: Tube) => builds(() => sized(makeInternalGear({ samples: 20, ...params }), tube));

/** Tubes over the roots of a train, and a hole that ends the teeth of both rings at one height, as BloodCAD cuts off the tips that nothing can touch */
type Trim = { sun: Tube; planet: Tube; ring: Tube; hole: number };
const train = (params: PlanetaryGearParams, trim: Trim, more: (made: any) => Built["values"] = () => ({})) => builds(() => {
  const made = unwrap(makePlanetaryGear({ samples: 20, ...params }));
  const around = (-2 * Math.PI) / made.planets.length;
  const at: Point = [made.centerDistance * Math.cos(around), made.centerDistance * Math.sin(around), 0];
  return {
    parts: {
      sun: covered(made.sun, trim.sun), [`planet-${made.planets.length}`]: covered(made.planets.at(-1), trim.planet, at),
      ring: unwrap(cut(covered(made.ring, trim.ring), cylinder(trim.hole, 100, { centered: true }))),
    },
    values: {
      "ring-teeth": count(made.ringTeeth), "center-distance": distance(made.centerDistance), "working-angle": angle(made.workingPressureAngle * RAD2DEG),
      "warnings": text(made.diagnostics.map((d) => d.code).join(", ")),
      ...more(made),
    },
  };
});

const planets = (params: PlanetPlacementParams) => builds(() => ({
  values: Object.fromEntries(unwrap(planetPlacements(params)).flatMap((p, i) => [
    [`degrees-${i + 1}`, angle(p.rotationDeg)], [`center-${i + 1}`, point([...p.position])],
  ])),
}));

const lamp = () => {
  // the arm gets its shape and its place later, as an edit does
  let arm = createAssemblyNode("arm", { shape: box(1, 1, 1) });
  arm = addChild(arm, createAssemblyNode("head", { shape: cylinder(3, 4), translate: [1, 0, 9], rotate: { angle: -20 }, metadata: { color: "red" } }));
  arm = updateNode(arm, { shape: box(2, 3, 10, { centered: true }), translate: [4, 5, 6], rotate: { angle: 35, axis: [1, 2, 2] } });
  return addChild(addChild(createAssemblyNode("lamp"), createAssemblyNode("foot", { shape: box(12, 8, 2, { centered: true }) })), arm);
};
/** brepjs stores the place of a node but never applies it, so this does it from the leaves to the root */
const placedParts = (node: AssemblyNode): Record<string, any> => {
  const inside = [...(node.shape ? [[node.name, node.shape]] : []), ...node.children.flatMap((child) => Object.entries(placedParts(child)))] as [string, any][];
  return Object.fromEntries(inside.map(([name, shape]) => {
    const turned = node.rotate ? rotate(shape, node.rotate.angle, { axis: node.rotate.axis ?? [0, 0, 1] }) : shape;
    return [name, node.translate ? translate(turned, node.translate) : turned];
  }));
};

const wedge = () => sketchExtrude(drawingToSketchOnPlane(draw([1, 1]).lineTo([6, 1]).lineTo([1, 3]).close(), "XY", 1) as any, 3) as any;
/** The wedge at the place that the mates give to a node */
const settled = (tree: AssemblyNode, mates: MateConstraint[], name: string) => {
  const { position, rotation: [w, x, y, z] } = unwrap(solveAssembly(mates.reduce(addMate, tree))).transforms.get(name)!;
  const half = Math.hypot(x, y, z);
  const turned = half < 1e-15 ? wedge() : rotate(wedge(), 2 * Math.atan2(half, w) * RAD2DEG, { axis: [x / half, y / half, z / half] });
  return translate(turned, position) as any;
};
const nodes = (...names: string[]) => names.reduce((tree, name) => addChild(tree, createAssemblyNode(name)), createAssemblyNode("pair"));
const mated = (mate: MateConstraint) => settled(nodes("a", "b"), [mate], "b");
const side = (shape: any, direction: Point, at: Point) => faceFinder().inDirection(direction).atDistance(0, at).findUnique(shape);

const block = () => box(10, 8, 6);
const top = () => ({ node: "a", face: unwrap(side(block(), [0, 0, 1], [5, 4, 6])) as any });
// the lid stands on z = 1 and its front is at y = 1
const lid = () => box(5, 5, 3, { at: [3.5, 3.5, 2.5] });
const lidFace = (direction: Point, at: Point) => ({ node: "b", face: unwrap(side(lid(), direction, at)) as any });
const under = () => lidFace([0, 0, 1], [3.5, 3.5, 1]);
const wallOf = (node: string, radius: number, at: Point, axis: Point) => {
  const rod = cylinder(radius, 7, { at, axis });
  return { node, face: unwrap(faceFinder().ofSurfaceType("CYLINDRE").findUnique(rod)) as any };
};
const bush = () => wallOf("a", 3, [4, 6, 1], [1, 2, 2]);
const pin = () => wallOf("b", 2, [-1, 2, 3], [1, 0, 0]);
const straight = () => ({ node: "b", edge: unwrap(edgeFinder().inDirection([1, 0, 0]).atDistance(0, [2, 1, 1]).findUnique(box(5, 2, 3, { at: [3.5, 2, 2.5] }))) as any });
const tip = { node: "b", point: [6, 1, 4] as Point }, far = { node: "a", point: [-3, 8, 2] as Point };
const pairs: Record<string, () => [any, any]> = {
  "point-on-plane": () => [top(), tip], "plane-on-point": () => [far, under()], "point-on-point": () => [far, tip],
  "point-on-axis": () => [bush(), tip], "axis-on-point": () => [far, straight()],
};

const gear = { teeth: 24, moduleSize: 2 };

export default {
  "external-gear": external({ ...gear, thickness: 5 }, [0, 22.8]),
  "external-gear-with-every-option": external({ teeth: 17, moduleSize: 1.5, pressureAngleDeg: 25, shift: 0.3, clearance: 0.2, flankThinning: 0.08, thickness: 8, bore: 6 }, [4, 12]),
  "undercut-gear": external({ teeth: 9, moduleSize: 3, thickness: 4 }, [0, 12.9], (made) => ({ "missing-shift": distance(made.diagnostics[0].context.deficit) })),
  "large-gear": external({ teeth: 30, moduleSize: 12, thickness: 25, bore: 300 }, [155, 172]),
  "ring-gear": internal({ teeth: 40, moduleSize: 2, thickness: 5 }, [42, 43]),
  "ring-gear-with-every-option": internal({ teeth: 50, moduleSize: 1.25, pressureAngleDeg: 22.5, shift: 0.4, clearance: 0.3, flankThinning: 0.06, thickness: 7, ringWallThickness: 3 }, [33.1, 33.8]),
  "planetary-gear": train({ thickness: 10 }, { sun: [0, 21.2], planet: [0, 17], ring: [61.5, 63], hole: 57 }),
  "planetary-gear-with-every-option": train({
    moduleSize: 1.5, sunTeeth: 14, planetTeeth: 18, numPlanets: 4, pressureAngleDeg: 22, sunShift: 0.25, planetShift: 0.1, thickness: 6, clearance: 0.2, backlash: 0.16,
    ringShift: 0.4, ringWallThickness: 5, sunBore: 5, planetBore: 7, appliedTorque: 3,
  }, { sun: [4, 9.8], planet: [5, 12.65], ring: [39.55, 41], hole: 36.65 }, (made) => ({
    "sun-contact": distance(made.contactRatio.sunPlanet),
    "sun-stress": distance(made.lewisStress.sun), "planet-stress": distance(made.lewisStress.planet), "ring-stress": distance(made.lewisStress.ring),
    "sun-concentration": distance(made.stressConcentrationFactor.sun), "planet-concentration": distance(made.stressConcentrationFactor.planet),
    "ring-concentration": distance(made.stressConcentrationFactor.ring),
  })),
  "gear-geometry": builds(() => ({
    values: Object.fromEntries([false, true].flatMap((internal) => {
      const name = internal ? "internal" : "external";
      const g = gearGeometry(21, 2.5, 17.5 * DEG2RAD, -0.1, 0.15, 0.04, internal);
      return [
        [`${name}-pitch`, distance(g.rPitch)], [`${name}-base`, distance(g.rb)], [`${name}-tip`, distance(g.rTip)], [`${name}-root`, distance(g.rRoot)],
        [`${name}-half-tooth`, distance(g.halfToothAngle)], [`${name}-flank-end`, distance(g.alphaTip)], [`${name}-tooth-pitch`, distance(g.toothPitch)],
      ];
    })),
  })),
  "planet-placements": planets({}),
  "planet-placements-with-shift": planets({ moduleSize: 0.8, sunTeeth: 21, planetTeeth: 19, numPlanets: 5, pressureAngleDeg: 25, sunShift: 0.2, planetShift: -0.05 }),
  "gear-with-three-teeth": refuses(/\.TooFewTeeth$/, /≥ 4 teeth/, () => makeExternalGear({ ...gear, teeth: 3, thickness: 5 })),
  "gear-without-module": refuses(/\.BadModule$/, /module must be > 0/, () => makeExternalGear({ teeth: 24, moduleSize: 0, thickness: 5 })),
  "gear-without-thickness": refuses(/\.BadThickness$/, /thickness must be > 0/, () => makeExternalGear({ ...gear, thickness: 0 })),
  "gear-with-a-wide-bore": refuses(/\.BoreTooLarge$/, /would erase the gear teeth/, () => makeExternalGear({ ...gear, thickness: 5, bore: 43 })),
  "gear-with-pointed-teeth": refuses(/\.PointedTooth$/, /flanks cross/, () => makeExternalGear({ ...gear, teeth: 8, shift: 1.2, thickness: 5 })),
  "ring-gear-without-a-wall": refuses(/\.BadWall$/, /ringWallThickness must be > 0/, () => makeInternalGear({ ...gear, thickness: 5, ringWallThickness: 0 })),
  "ring-gear-with-a-wall-inside-its-teeth": refusesAlone(/\.WallTooThin$/, "the ring falls apart into single teeth",
    () => makeInternalGear({ ...gear, thickness: 5, ringWallThickness: 1 })),
  "uneven-planets": refuses(/\.UnevenPlanets$/, /divisible|integer/, () => validatePlanetary(16, 12, 3, 0)),
  "planets-that-touch": refuses(/\.PlanetsCollide$/, /collide|interfere|overlap/, () => validatePlanetary(12, 24, 6, 0)),
  "a-single-planet": refuses(/\.TooFewPlanets$/, /N ≥ 2 required/, () => validatePlanetary(15, 12, 1, 0)),
  "planetary-gear-with-pointed-teeth": refuses(/\.PointedTooth$/, /flanks cross/, () => makePlanetaryGear({ sunTeeth: 9, planetTeeth: 18, sunShift: 1.2, thickness: 5 })),
  "assembly-tree": builds(() => {
    const tree = lamp(), order: string[] = [];
    walkAssembly(tree, (node, depth) => { order.push(`${depth} ${node.name}`); });
    const less = removeChild(tree, "arm");
    return {
      values: {
        "order": text(order.join(", ")), "nodes": count(countNodes(tree)), "shapes": count(collectShapes(tree).length),
        "nodes-of-the-arm": count(countNodes(findNode(tree, "arm")!)), "finds-a-shade": flag(findNode(tree, "shade") !== undefined),
        "color-of-the-head": text(String(findNode(tree, "head")!.metadata!.color)), "nodes-without-the-arm": count(countNodes(less)),
        "head-after-the-arm-is-gone": flag(findNode(less, "head") !== undefined), "nodes-of-the-first-tree": count(countNodes(tree)),
      },
    };
  }),
  "assembly-parts": builds(() => ({ parts: placedParts(lamp()) })),
  "mated-faces": builds(() => ({
    parts: {
      "on-top": mated({ type: "coincident", entityA: top(), entityB: under() }),
      "above": mated({ type: "distance", entityA: top(), entityB: under(), distance: 1.5 }),
      "sunk": mated({ type: "distance", entityA: top(), entityB: under(), distance: -0.5 }),
    },
    values: { "side": distance(10) },
  })),
  "mated-pin": builds(() => ({
    parts: {
      "concentric": mated({ type: "concentric", axisA: bush(), axisB: pin() }),
      "coincident": mated({ type: "coincident", entityA: bush(), entityB: pin() }),
    },
  })),
  "mated-edges": builds(() => ({ parts: { "spaced": mated({ type: "distance", entityA: bush(), entityB: straight(), distance: 3 }) } })),
  "mated-picks": builds(() => {
    const base = unwrap(cut(box(30, 20, 10, { centered: true }), cylinder(3, 20, { at: [5, 0, 0], centered: true }))), rod = cylinder(3, 12, { axis: [1, 0, 0] });
    const tee = draw([0, 0]).lineTo([4, 0]).lineTo([4, 1]).lineTo([1, 1]).lineTo([1, 3]).lineTo([0, 3]).close();
    const foot: any = sketchExtrude(drawingToSketchOnPlane(tee, "XY") as any, 2), find = faceFinder(), rims = edgeFinder().ofCurveType("CIRCLE");
    const a = (shape: Record<string, any>) => ({ node: "a", ...shape }), b = (shape: Record<string, any>) => ({ node: "b", ...shape });
    const up = a({ face: unwrap(find.inDirection("Z").atDistance(5).when((f) => faceCenter(f)[2] > 0).findUnique(base)) });
    const hole = a({ face: unwrap(find.ofSurfaceType("CYLINDRE").findUnique(base)) });
    const corner = b({ point: vertexPosition(unwrap(vertexFinder().nearestTo([9, 0, 9]).findUnique(foot))) });
    const put = (entityA: any, entityB: any) => mated({ type: "coincident", entityA, entityB });
    return {
      parts: {
        "foot-on-base": put(up, b({ face: unwrap(find.inDirection("Z").atDistance(0).findUnique(foot)) })),
        "pin-in-hole": put(hole, b({ face: unwrap(find.ofSurfaceType("CYLINDRE").findUnique(rod)) })),
        "pin-at-rim": put(a({ edge: unwrap(rims.when((e) => curvePointAt(e)[2] > 0).findUnique(base)) }), b({ edge: unwrap(rims.when((e) => curvePointAt(e)[0] > 6).findUnique(rod)) })),
        "corner-on-edge": put(a({ edge: unwrap(edgeFinder().ofLength(30).when((e) => curvePointAt(e)[1] > 0 && curvePointAt(e)[2] > 0).findUnique(base)) }), corner),
        "corner-on-base": put(up, corner),
      },
    };
  }),
  "mated-points": builds(() => ({
    parts: Object.fromEntries(Object.entries(pairs).flatMap(([name, pair]) => {
      const [entityA, entityB] = pair();
      return [
        [name, mated({ type: "coincident", entityA, entityB })],
        [`${name}-apart`, mated({ type: "distance", entityA, entityB, distance: 2.5 })],
      ];
    })),
  })),
  "mated-angle": builds(() => ({ parts: { "tilted": mated({ type: "angle", entityA: top(), entityB: lidFace([0, 1, 0], [3.5, 1, 2.5]), angle: 30 }) } })),
  "mated-chain": builds(() => {
    const mates: MateConstraint[] = [
      { type: "coincident", entityA: { node: "b", point: [6, 1, 4] }, entityB: { node: "c", point: [1, 1, 1] } },
      { type: "concentric", axisA: bush(), axisB: pin() },
    ];
    const tree = nodes("a", "b", "c");
    return { parts: { "b": settled(tree, mates, "b"), "c": settled(tree, mates, "c") } };
  }),
  "assembly-without-mates": refuses(/\.NoMates$/, /no mates defined/, () => solveAssembly(createAssemblyNode("alone"))),
  "mated-plane-and-axis": refuses(/\.PlaneWithAxis$/, /plane-axis/, () => solveAssembly(addMate(nodes("a", "b"), { type: "coincident", entityA: top(), entityB: pin() }))),
  "mates-that-hold-nothing": refuses(/\.Unanchored/, /unanchored/, () => {
    const at = (node: string, x: number) => ({ node, point: [x, 0, 0] as Point });
    return solveAssembly([["a", "b"], ["b", "a"]].reduce((tree, [stays, moves]) =>
      addMate(tree, { type: "coincident", entityA: at(stays!, 0), entityB: at(moves!, 1) }), nodes("a", "b")));
  }),
} satisfies Cases;
