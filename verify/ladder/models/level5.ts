import { ball, block, brep, cut, flip, join, lip, model, prism, prismX, ridge, rod, slide, spin, type Shape } from "./kit.ts";

const { unwrap } = brep;
const hex = (flats: number, from: number, to: number) =>
  prism(Array.from({ length: 6 }, (_, i) => { const a = ((30 + 60 * i) * Math.PI) / 180, r = flats / Math.sqrt(3); return [r * Math.cos(a), r * Math.sin(a)] as [number, number]; }), from, to);

/** An S made of two equal arcs, drawn on from where the pen is */
function curveTo(pen: any, [x, y]: [number, number], dx: number, dy: number): any {
  const sign = Math.sign(dy), d = Math.abs(dy), r = (dx * dx + d * d) / (4 * d), half = Math.asin(dx / 2 / r) / 2;
  const via: [number, number] = [r * Math.sin(half), r * (1 - Math.cos(half))];
  return pen.threePointsArcTo([x + dx / 2, y + dy / 2], [x + via[0], y + sign * via[1]]).threePointsArcTo([x + dx, y + dy], [x + dx - via[0], y + sign * (d - via[1])]);
}
const tube = (path: any, plane: string, origin: number, radius: number): Shape =>
  path.done().sketchOnPlane(plane, origin).sweepSketch((plane: any, origin: any) => brep.sketchCircle(radius, { plane, origin }));

const flat = (s: Shape, z: number): any => brep.getFaces(s).find((f: any) => brep.faceGeomType(f) === "PLANE" && Math.abs(brep.faceCenter(f)[2] - z) < 1e-6)!;
const sewn = (faces: any[]): Shape => unwrap(brep.solid([unwrap(brep.sewShells(faces)) as any]));

/** The sides of teeth that turn by `lean` degrees up to z = 6 and back again up to z = 12, and the faces at both ends */
function arrows(outline: Shape, lean: number): { sides: any[]; low: any; high: any } {
  const half = unwrap(brep.twistExtrude(outline, lean, [0, 0, 0], [0, 0, 6])) as Shape, other = flip(half, [0, 0, 1], [0, 0, 6]);
  const sides = (s: Shape) => brep.getFaces(s).filter((f: any) => { const b = brep.getBounds(f); return b.zMax - b.zMin > 1; });
  return { sides: [...sides(half), ...sides(other)], low: flat(half, 0), high: flat(other, 12) };
}

export const level5 = {
  "planetary-gearbox": model<"fused" | "straight">({
    build: (flaw) => {
      const lean = flaw === "straight" ? 0.001 : 10, thin = flaw === "fused" ? -0.01 : 0.125;
      const sizes = { moduleSize: 1.25, thickness: 1, clearance: 0.25, flankThinning: thin, samples: 8 };
      // brepjs only makes gears with straight teeth, so the outline comes from the underside of one
      const outer = (teeth: number, angle: number) => {
        const { sides, low, high } = arrows(brep.outerWire(flat((unwrap(brep.makeExternalGear({ teeth, ...sizes })) as any).solid, 0)), angle);
        return sewn([...sides, low, high]);
      };
      const sun = cut(outer(18, lean), hex(8, -1, 13));
      const planet = cut(outer(15, (-lean * 18) / 15), rod(2.5, 14, [0, 0, -1]));
      const planets = [0, 120, 240].map((a) => spin(slide(spin(planet, (a * 18) / 15), 20.625, 0, 0), a));
      const inner = arrows(brep.innerWires(flat((unwrap(brep.makeInternalGear({ teeth: 48, ...sizes })) as any).solid, 0))[0], (-lean * 18) / 48);
      const round = rod(37, 12), end = (z: number, opening: any) => unwrap(brep.face(brep.outerWire(flat(round, z)) as any, [brep.outerWire(opening) as any]));
      const rim = sewn([...inner.sides, ...brep.getFaces(round).filter((f: any) => brep.faceGeomType(f) !== "PLANE"), end(0, inner.low), end(12, inner.high)]);
      return { part: [rim, sun, ...planets] };
    },
    flaws: { straight: { what: "the teeth are straight, so the planets fall out", caughtBy: ["sunk: gears turn in a ring that is held up", "teeth: sun", "teeth: planet1", "teeth: planet2", "teeth: planet3", "teeth: ring", "blocked: planet1 cannot fall out", "blocked: planet2 cannot fall out", "blocked: planet3 cannot fall out", "blocked: sun cannot fall out"] }, fused: { what: "the teeth have no room and are fused", caughtBy: ["sunk: gears turn in a ring that is held up", "clean", "volume: ring", "volume: sun", "volume: planet1", "volume: planet2", "volume: planet3", "section: all gears", "teeth: sun", "teeth: planet1", "teeth: planet2", "teeth: planet3", "teeth: ring", "gap: sun to planet1", "gap: planet1 to ring", "gap: sun to planet2", "gap: planet2 to ring", "gap: sun to planet3", "gap: planet3 to ring", "free: gears turn"] } },
  }),
  "twisted-impeller": model<"straight blades" | "blade missing" | "other way" | "narrow bore">({
    build: (flaw) => {
      const angle = flaw === "straight blades" ? 0 : flaw === "other way" ? -35 : 35;
      const outline = brep.draw([7, -1]).lineTo([33, -1]).lineTo([33, 1]).lineTo([7, 1]).close().sketchOnPlane("XY", 3) as any;
      const blade = outline.extrude(18, angle ? { twistAngle: angle, origin: [0, 0, 3] } : {});
      const count = flaw === "blade missing" ? 6 : 7;
      const part = cut(join(rod(35, 3), rod(9, 23), ...Array.from({ length: count }, (_, i) => spin(blade, (360 * i) / 7))), rod(2.5, 25, [0, 0, -1]));
      return { part: flaw === "narrow bore" ? join(part, lip(2.5, [0, 0, 0])) : part };
    },
    flaws: { "narrow bore": { what: "the bore is too narrow at the underside", caughtBy: ["holes: bore"] }, "straight blades": { what: "the blades do not twist", caughtBy: ["points: blades turn as they rise*", "points: length of the blades", "points: height of the blades"] }, "blade missing": { what: "one blade is missing", caughtBy: ["volume: part", "section: blades at *", "points: blades turn as they rise*", "points: length of the blades", "points: height of the blades"] }, "other way": { what: "the blades twist the other way", caughtBy: ["points: blades turn as they rise*", "points: length of the blades", "points: height of the blades"] } },
  }),
  "printed-chain": model<"fused" | "open link">({
    build: (flaw) => {
      const hole = flaw === "fused" ? 22 : 24;
      const link = (i: number) => {
        const loop = cut((brep.drawRoundedRectangle(32, 20, 9.9999).sketchOnPlane("XY", -2) as any).extrude(4), (brep.drawRoundedRectangle(hole, 12, 5.9999).sketchOnPlane("XY", -3) as any).extrude(6));
        const open = flaw === "open link" && i === 2 ? cut(loop, block([-3, 5, -3], [3, 11, 3])) : loop;
        return cut(slide(spin(open, i % 2 ? -45 : 45, [1, 0, 0]), 22.5 * (i - 3), 0, 7.5), block([-100, -20, -10], [100, 20, 0]));
      };
      return { part: Array.from({ length: 7 }, (_, i) => link(i)) };
    },
    flaws: { fused: { what: "the ends of the links are too thick, so they touch", caughtBy: ["clean", "volume: link1", "volume: link2", "volume: link3", "volume: link4", "volume: link5", "volume: link6", "volume: link7", "points: shape of the links", "gap: link1 to link2", "gap: link2 to link3", "gap: link3 to link4", "gap: link4 to link5", "gap: link5 to link6", "gap: link6 to link7", "free: links bend"] }, "open link": { what: "one link has a gap", caughtBy: ["starts: part", "tunnels: link3", "volume: link3", "points: shape of the links"] } },
  }),
  "ball-mount": model<"wide opening" | "ball fused" | "uneven holes" | "narrow hole" | "short thread">({
    build: (flaw) => {
      const screw = { pitch: 3, height: 9, depth: 1.2, root: 2, crest: 0.6 };
      const foot = cut(join(rod(25, 6), rod(13.8, 30), ridge({ ...screw, radius: 13.8, ...(flaw === "short thread" ? { from: 20.5, height: 6 } : { from: 19 }) })), ball(flaw === "ball fused" ? 10 : 10.2, [0, 0, 30]), ...(flaw === "uneven holes" ? [30, 90, 150] : [0, 120, 240]).map((a) => spin(rod(2.25, 8, [20, 0, -1]), a)));
      const opening = flaw === "wide opening" ? 10.6 : Math.sqrt(10.3 ** 2 - 36);
      const collar = cut(rod(20, 21, [0, 0, 17]), rod(15.3, 15, [0, 0, 16]), ball(10.3, [0, 0, 30]), rod(opening, 10, [0, 0, 30]));
      return { base: flaw === "narrow hole" ? join(foot, lip(2.25, [20, 0, 0])) : foot, ball: join(ball(10, [0, 0, 30]), rod(4, 30, [0, 0, 30])), ring: join(collar, ridge({ ...screw, radius: 15.3, inward: true, from: 20.5 })) };
    },
    flaws: { "short thread": { what: "the thread of the post has two turns", caughtBy: ["thread: base *"] }, "narrow hole": { what: "a screw hole is too narrow at the underside", caughtBy: ["holes: screw holes"] }, "uneven holes": { what: "the screw holes are all on one side", caughtBy: ["holes: screw holes"] }, "wide opening": { what: "the ring is open wider than the ball", caughtBy: ["volume: ring", "holes: opening of the ring", "points: ring follows the ball", "gap: ball in ring", "blocked: ring holds the ball", "blocked: ring clamps the ball"] }, "ball fused": { what: "the cup is as small as the ball", caughtBy: ["points: round cup", "gap: ball in cup", "sunk: ball tilts under the ring", "free: ball tilts"] } },
  }),
  "crossing-manifold": model<"leak" | "low arch" | "blocked branch" | "narrow channels">({
    build: (flaw) => {
      const top = flaw === "leak" ? 9 : flaw === "low arch" ? 12.2 : 12.5;
      const branch = tube(curveTo(brep.draw([0, 0]), [0, 0], 40, 16), "XY", 10, 5);
      const arch = tube(curveTo(curveTo(brep.draw([-30, 10]), [-30, 10], 30, top), [0, 10 + top], 30, -top), "YZ", -12, 5);
      const other = flip(branch, [0, 1, 0]);
      const first = join(rod(5, 40, [-40, 0, 10], [1, 0, 0]), branch, flaw === "blocked branch" ? cut(other, block([25, -40, 0], [28, 0, 30])) : other);
      const part = cut(cut(block([-40, -30, 0], [40, 30, 30]), first), arch);
      return { part: flaw === "narrow channels" ? join(part, lip(5, [-40, 0, 10], [1, 0, 0]), lip(5, [29.044, 13.852, 10], [0.9285, 0.3714, 0])) : part };
    },
    coarse: { off: 0.1, turn: 0.5 },
    flaws: { "narrow channels": { what: "the inlet and one branch are too narrow at one place", caughtBy: ["holes: inlet", "holes: second arc of the branch toward +y"] }, "low arch": { what: "the arch is 0.3 mm too low, so 2.2 mm stay between the flows", caughtBy: ["line: both flows where they cross", "holes: top of the arch", "holes: arcs of the arch *", "wall: part"] }, leak: { what: "the arch is too low, so the flows meet", caughtBy: ["tunnels: part", "line: both flows where they cross", "points: arched channel", "holes: top of the arch", "holes: turning point of the arch at *", "holes: arcs of the arch *", "wall: part"] }, "blocked branch": { what: "one branch is blocked", caughtBy: ["tunnels: part", "holes: second arc of the branch toward -y"] } },
  }),
  "crank-slider": model<"tall post" | "short rod" | "loose slider" | "wide rails">({
    build: (flaw) => {
      const lip = flaw === "loose slider" ? 10.3 : 8.3;
      const rail = prismX([[10.3, 4], [14.3, 4], [14.3, 10.6], [lip, 10.6], [lip, 10], [10.3, 8]].filter((p, i, all) => i === 0 || p.join() !== all[i - 1].join()) as [number, number][], 24, 90);
      const base = join(block([-30, -25, 0], [110, 25, 5]), rod(4, flaw === "tall post" ? 11.4 : 10.6), rail, slide(flip(rail, [0, 1, 0]), 0, flaw === "wide rails" ? -4 : 0, 0));
      const crank = join(cut(rod(20, 6, [0, 0, 5.4]), rod(4.2, 8, [0, 0, 5])), rod(3, 7, [15, 0, 10.2]));
      const end = flaw === "short rod" ? 61 : 65;
      const rodShape = cut(join(block([15, -6, 11.8], [65, 6, 16.8]), rod(6, 5, [15, 0, 11.8]), rod(6, 5, [65, 0, 11.8])), rod(3.2, 7, [15, 0, 11]), rod(3.2, 7, [end, 0, 11]));
      const body = prismX([[-10, 5.4], [10, 5.4], [10, 7.7], [8, 9.7], [8, 11.4], [-8, 11.4], [-8, 9.7], [-10, 7.7]], 53, 77);
      return { base, crank, rod: rodShape, slider: join(body, rod(3, 7, [65, 0, 10.2])) };
    },
    flaws: { "tall post": { what: "the post meets the rod once everything has dropped", caughtBy: ["bounds: base", "line: height of the post", "sunk: one turn after everything has dropped"] }, "wide rails": { what: "one rail is 4 mm too far out, so the slider lifts off", caughtBy: ["line: between the rails at *", "line: lips of the rails at *", "line: slanted lips", "line: length of the rail at y = -13", "line: height of the rail at y = -13", "blocked: rails hold the slider"] }, "short rod": { what: "the holes of the rod are 4 mm too close", caughtBy: ["holes: holes of the rod", "gap: rod on the slider", "free: one turn of the crank", "sunk: one turn after everything has dropped"] }, "loose slider": { what: "the rails do not reach over the slider", caughtBy: ["volume: base", "section: rails", "line: lips of the rails at *", "line: slanted lips", "blocked: rails hold the slider"] } },
  }),
};
