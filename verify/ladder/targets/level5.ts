import type { Motion, Pose, Target } from "../facts.ts";
import { disk, gearArea, hexagon, ringOpening, sum, toothAngle } from "../hand.ts";
import { FLAT, at, bed, blocked, bodies, bounds, free, gap, holes, line, overhang, points, posts, ridge, section, starts, sunk, teeth, thin, tunnels, volume, wall } from "../say.ts";
import { shift, then, turn, type Vec } from "../vec.ts";

const X: Vec = [1, 0, 0], Z: Vec = [0, 0, 1];
const around = (r: number, degrees: number, z: number): Vec => [r * Math.cos((degrees * Math.PI) / 180), r * Math.sin((degrees * Math.PI) / 180), z];

const PLANETS = [0, 120, 240].map((angle, i) => ({ name: `planet${i + 1}`, at: around(20.625, angle, 6) }));
/** The sun turns once, the planets roll between it and the ring that stands still */
const gearbox = (sun: number): Pose => {
  const carrier = (sun * 18) / 66;
  return { sun: turn(Z, sun), ...Object.fromEntries(PLANETS.map(({ name, at }) => [name, then(turn(Z, (-(sun - carrier) * 18) / 15, at), turn(Z, carrier))])) };
};

const LINKS = [0, 1, 2, 3, 4, 5, 6].map((i) => ({ name: `link${i + 1}`, x: 22.5 * (i - 3) }));

/** Heights to look at the arrow-shaped teeth, and how far they have turned there since the first */
const HEIGHTS = [0.5, 3, 5.5, 11.5];
const ARROW = (degrees: number) => HEIGHTS.map((z) => (degrees * (6 - Math.abs(z - 6) - 0.5)) / 6);

/** The chain bends sideways by the same angle at every link, starting from the first one */
const curled = (degrees: number): Pose =>
  Object.fromEntries(LINKS.map(({ name }, i) => [name, then(...LINKS.slice(1, i + 1).reverse().map(({ x }) => turn(Z, degrees, [x - 11.25, 0, 0])))]));

/** The crank turns by an angle, and rod and slider follow */
const crankTurned = (degrees: number): Pose => {
  const a = (degrees * Math.PI) / 180, lean = Math.asin((15 * Math.sin(a)) / 50);
  return {
    crank: turn(Z, degrees),
    rod: then(turn(Z, (-lean * 180) / Math.PI, [15, 0, 0]), shift(15 * Math.cos(a) - 15, 15 * Math.sin(a), 0)),
    slider: shift(15 * Math.cos(a) + 50 * Math.cos(lean) - 65, 0, 0),
  };
};
/** The same movement to all four sides */
const SIDEWAYS = (move: (x: number, y: number) => Motion, far: string): Record<string, Motion> =>
  Object.fromEntries(([["along x", 1, 0], ["against x", -1, 0], ["along y", 0, 1], ["against y", 0, -1]] as const).map(([name, x, y]) => [`${far} ${name}`, move(x, y)]));
const unscrew = (turns: number): Pose => ({ ring: then(turn(Z, 360 * turns), shift(0, 0, 3 * turns)) });
const BALL: Vec = [0, 0, 30];
const RIDGE = "The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest.";
/** Points around the ball, below its middle and in the belt that the ring holds */
const CUP = (r: number) => ball(r, [10, 40, 70]);
const LID = (r: number) => ball(r, [-15, -30]);
const ball = (r: number, belows: number[]) => belows.flatMap((below) => [0, 60, 120, 180, 240, 300].map((a) => around(r * Math.cos((below * Math.PI) / 180), a, 30 - r * Math.sin((below * Math.PI) / 180))));
/** A screw ridge of three turns: 2 mm wide at one radius and 0.6 mm at the other */
/** The ridge that the ball mount's post and ring share */
const TWIST = { pitch: 3, turns: 3, foot: 2, crest: 0.6 };
const SCREW = (root: number, crest: number) => 3 * 2 * Math.PI * ((root + crest) / 2) * 1.3 * 1.2;

const ROOTS = "This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open.";
const TURNING = "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part.";

/** The same point of both ends of the rod */
const ROD = (r: number, degrees: number): Vec[] => { const [x, y] = around(r, degrees, 0); return [[15 + x, y, 14], [65 - x, y, 14]]; };

const SEVENTH = 360 / 7;
/** A blade in a level cut: 2 mm wide, from the 9 mm hub to 33 mm */
const BLADE = 2 * 33 - sum(-1, 1, 200, (y) => Math.sqrt(81 - y * y));
/** Blade number, height and the angle that the blade has reached there */
const BLADES = [0, 1, 2, 3, 4, 5, 6].flatMap((i) => [4, 12, 20].map((z) => [i, z, (35 * (z - 3)) / 18] as const));

/** A point `off` mm beside the middle line of a blade */
const beside = (r: number, off: number, degrees: number, z: number): Vec => around(Math.hypot(r, off), degrees + (Math.atan2(off, r) * 180) / Math.PI, z);

/** A point of link i, along the chain, across the link and through its thickness */
const onLink = (i: number, x: number, w: number, d: number): Vec => {
  const s = i % 2 ? -Math.SQRT1_2 : Math.SQRT1_2;
  return [22.5 * (i - 3) + x, w * Math.SQRT1_2 - d * s, 7.5 + w * s + d * Math.SQRT1_2];
};
const EACH = [0, 1, 2, 3, 4, 5, 6];

/** How far a link reaches to the side: 10 mm along its lean and 2 mm across it */
const LINK_HALF = 12 * Math.SQRT1_2;
/** A link: straight sides, round ends, less the corner below the bed */
const LINK = 4 * (12 * 8 + disk(10) - disk(6)) - sum(-10, -6, 2000, (w) => {
  const below = Math.min(4, Math.max(0, 2 - (7.5 * Math.SQRT2 + w)));
  return below * (12 + 2 * Math.sqrt(100 - w * w));
});

/** Middle of an S made of two equal arcs, from (0, 0) to (dx, dy), both ends along x */
function sCurve(dx: number, dy: number): { radius: number; at: (x: number) => number; far: (x: number, y: number) => number } {
  const radius = (dx * dx + dy * dy) / (4 * dy);
  return {
    radius,
    at: (x) => (x <= dx / 2 ? radius - Math.sqrt(radius ** 2 - x * x) : dy - radius + Math.sqrt(radius ** 2 - (dx - x) ** 2)),
    // each arc is as near as its circle on its own side of the turning point
    far: (x, y) => ((x - dx / 2) * dx + (y - dy / 2) * dy <= 0 ? Math.abs(Math.hypot(x, y - radius) - radius) : Math.abs(Math.hypot(x - dx, y - dy + radius) - radius)),
  };
}
/** The direction halfway through such an S */
const slope = (dx: number, dy: number, way: number): Vec => { const half = Math.asin(dx / 2 / sCurve(dx, dy).radius); return [Math.cos(half), way * Math.sin(half), 0]; };
/** The middle of the first arc of such an S, and the direction there. The second arc has the same, seen from the other end */
function arcMiddle(dx: number, dy: number): { at: [along: number, across: number]; way: [along: number, across: number] } {
  const { radius } = sCurve(dx, dy), half = Math.asin(dx / 2 / radius) / 2;
  return { at: [radius * Math.sin(half), radius * (1 - Math.cos(half))], way: [Math.cos(half), Math.sin(half)] };
}
const side = sCurve(40, 16), rise = sCurve(30, 12.5);
const BRANCH = [10, 20, 30, 39].map((x) => [x, side.at(x)] as const);
const ARCH = [0, 5, 10, 15, 20, 25, 29].map((y) => [y, 10 + rise.at(30 - y)] as const);
/** The room in all channels. Where the two branches overlap, it counts once */
function CHANNELS(): number {
  const turnOf = (dx: number, dy: number) => 4 * Math.asin(dx / 2 / sCurve(dx, dy).radius) / 2;
  const long = (dx: number, dy: number) => sCurve(dx, dy).radius * turnOf(dx, dy);
  // the branches are mirror images, so what they share is twice the part of one that lies beyond the middle
  let shared = 0;
  const step = 0.1;
  for (let x = step / 2; x < 40; x += step) for (let y = step / 2; y < 5; y += step) {
    const far = side.far(x, -y);
    if (far < 5) shared += 4 * Math.sqrt(25 - far * far) * step * step;
  }
  return disk(5) * (40 + 2 * long(40, 16) + 2 * long(30, 12.5)) - shared;
}

export const level5: Target[] = [
  {
    id: "planetary-gearbox", level: 5, title: "Planetary gearbox printed in one go",
    ask: "A planetary gear set to play with and to use as a reducer: a sun gear, three planets and a ring with inner teeth, printed together in one piece of work. The teeth are arrow-shaped, so nothing falls out.",
    sizes: ["Involute teeth, module 1.25, pressure angle 20°. Sun with 18 teeth, planets with 15, ring with 48", "12 mm thick. From each face to the middle, the teeth of the sun turn evenly by 10°, and those of the planets and ring by as much as they need to match", "Tooth tips 1.25 mm above the pitch circle, roots 1.5625 mm below it, the other way around in the ring. Each tooth 0.25 mm thinner than half the pitch", "Ring 74 mm across outside. Planets evenly spaced on a circle with a 20.625 mm radius, with a hole 5 mm across", "Sun with a six-sided hole through it, 8 mm between flat sides"],
    placement: "Axis along z through x = y = 0, underside at z = 0. One planet lies on the +x axis.",
    does: "Turning the sun drives the planets around at 18/66 of its speed. All five parts come off the bed loose and stay together.",
    files: ["part"],
    pieces: { ring: { file: "part", at: [34.5, 0, 6] }, sun: { file: "part", at: [7, 0, 6] }, ...Object.fromEntries(PLANETS.map(({ name, at }) => [name, { file: "part", at: [at[0] * 1.24, at[1] * 1.24, 6] as Vec }])) },
    facts: [
      bodies(5), tunnels(1, "ring"), tunnels(1, "sun"), ...PLANETS.map(({ name }) => tunnels(1, name)),
      bounds([-37, -37, 0], [37, 37, 12], "part", 0.1),
      volume((disk(37) - ringOpening(48, 1.25, 0.25)) * 12, "ring", 0.02, ROOTS), volume((gearArea(18, 1.25, 0.25) - hexagon(8)) * 12, "sun", 0.02, ROOTS), ...PLANETS.map(({ name }) => volume((gearArea(15, 1.25, 0.25) - disk(2.5)) * 12, name, 0.025, ROOTS)),
      section("all gears", "z", 3, disk(37) - ringOpening(48, 1.25, 0.25) + gearArea(18, 1.25, 0.25) - hexagon(8) + 3 * (gearArea(15, 1.25, 0.25) - disk(2.5)), 5, 5, "part", 0.02, ROOTS),
      teeth("sun", 18, 9.94, [10.85, 11.25, 12.35], (r) => toothAngle(18, 1.25, 0.25, r), HEIGHTS, ARROW(10)), ...PLANETS.map(({ name, at }) => teeth(name, 15, 8.06, [8.975, 9.375, 10.475], (r) => toothAngle(15, 1.25, 0.25, r), HEIGHTS, ARROW(12), at)),
      teeth("ring", 48, 31.31, [28.9, 30, 31], (r) => 7.5 - toothAngle(48, 1.25, -0.25, r), HEIGHTS, ARROW(3.75)),
      posts("ring outside", 74, "z", [[0, 0, 1], [0, 0, 11]]), holes("holes of the planets", 5, "z", PLANETS.flatMap(({ at }) => [0.2, 2, 10, 11.8].map((z) => [at[0], at[1], z] as Vec))),
      { ...holes("hole of the sun", 8, "z", at([0.2, 1, 11, 11.8], [[0, 0]])), material: 4.8, why: "The hole may point in any direction. A circle just inside its flat sides has to be open. A circle outside its corners, which lie 4.62 mm from the axis, has to be solid." },
      ...PLANETS.flatMap(({ name }) => [["sun", name], [name, "ring"]] as [string, string][]).map((pair) => gap(pair.join(" to "), pair, [0.15, 0.32], "The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked.")),
      free("gears turn", PLANETS.flatMap(({ name }) => [["sun", name], [name, "ring"]] as [string, string][]), 0.1, 20, (t) => gearbox(40 * t), "The sun turns by two teeth. The mesh repeats after that. The room of 0.23 mm may shrink to 0.1 mm where flat pieces meet."),
      sunk("gears turn in a ring that is held up", [...PLANETS.map(({ name }) => [name, ["ring"]] as [string, string[]]), ["sun", PLANETS.map(({ name }) => name)]], 2, (t) => gearbox(20 * t),
        "The planets drop by 0.6 mm until their slanted teeth lie in those of the ring, and the sun drops by 0.7 mm more. 0.05 mm covers flat pieces. Nothing proves yet that the gears also turn when the ring stands on its edge, where they drop sideways."),
      ...PLANETS.map(({ name }) => blocked(`${name} cannot fall out`, [name, "ring"], 4, { "2 mm up": (t) => ({ [name]: shift(0, 0, 2 * t) }), "2 mm down": (t) => ({ [name]: shift(0, 0, -2 * t) }) }, "The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that.")),
      blocked("sun cannot fall out", ["sun", "planet1"], 4, { "2 mm up": (t) => ({ sun: shift(0, 0, 2 * t) }), "2 mm down": (t) => ({ sun: shift(0, 0, -2 * t) }) }, "The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that."),
      blocked("ring drives back", ["planet1", "ring"], 4, { "4° alone": (t) => ({ ring: turn(Z, 4 * t) }) }, "One tooth of the ring takes 7.5° and the play is 1°."),
      overhang(5, "The teeth lean 18° from upright at most. 5 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
  {
    id: "twisted-impeller", level: 5, title: "Impeller with twisted blades",
    ask: "A fan wheel for a small blower: a round plate with a hub, and seven thin blades that stand on the plate and twist on their way up.",
    sizes: ["Plate 70 mm across, 3 mm thick", "Hub 18 mm across, its top 23 mm above the bed, with a hole 5 mm across all the way through", "Seven blades, 2 mm thick measured level, from the hub to 33 mm from the axis, their top 21 mm above the bed", "At every height, a blade is straight and points away from the axis. From the plate to its top it turns evenly by 35°, counterclockwise seen from above"],
    placement: "Axis along z through x = y = 0, underside at z = 0. The foot of one blade, at z = 3, points along +x.",
    does: "Runs without wobble, because the blades are all alike and evenly spaced.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-35, -35, 0], [35, 35, 23], "part", 0.1),
      volume(disk(35) * 3 + disk(9) * 20 + 7 * BLADE * 18 - disk(2.5) * 23),
      ...[4, 12, 20].map((z) => section(`blades at ${z} mm`, "z", z, disk(9) - disk(2.5) + 7 * BLADE, 1, 1, "part", 0.02, "2% covers curves cut into flat pieces and blades that end straight or round.")),
      ...[14, 21, 28].map((r) => points(`blades turn as they rise, ${r} mm out`, BLADES.flatMap(([i, z, a]) => [-0.7, 0, 0.7].map((off) => beside(r, off, a + i * SEVENTH, z))), BLADES.flatMap(([i, z, a]) => [-1.3, 1.3].map((off) => beside(r, off, a + i * SEVENTH, z))),
        "The sides of a blade lie 1 mm from its middle line. The points lie 0.3 mm on either side of them, more than flat pieces cost. This holds at three heights.")),
      points("length of the blades", BLADES.map(([i, z, a]) => around(32.7, a + i * SEVENTH, z)), BLADES.map(([i, z, a]) => around(33.3, a + i * SEVENTH, z)), "The points lie 0.3 mm on either side of the end of each blade."),
      points("height of the blades", [0, 1, 2, 3, 4, 5, 6].flatMap((i) => [12, 30].map((r) => around(r, 35 + i * SEVENTH, 20.8))), [0, 1, 2, 3, 4, 5, 6].flatMap((i) => [12, 30].map((r) => around(r, 35 + i * SEVENTH, 21.2))), "The points lie 0.2 mm below and above the top."),
      posts("hub", 18, "z", [[0, 0, 22]]), holes("bore", 5, "z", at([0.2, 1, 22, 22.8], [[0, 0]])), posts("plate", 70, "z", [[0, 0, 1.5]]), line("plate thickness", [34, 0, -5], [34, 0, 30], [3], 0.05, "part", FLAT, 5),
      thin(1.25, 0.03, "The blades are 2 mm thick measured level, and 1.34 mm straight through at the outer end, where they lean 48°. 3% covers their edges."),
      overhang(30, "At its outer end a blade leans 48° from upright, and less further in. 30 mm² covers coarse flat pieces that lean more than the true surface."),
      starts(),
      bed(3700, "The plate lies flat, 3,829 mm²."),
    ],
  },
  {
    id: "printed-chain", level: 5, title: "Chain printed in one go",
    ask: "A piece of chain with seven links that hang in each other, straight off the printer.",
    sizes: ["Links 32 mm long and 20 mm wide outside, 24 x 12 mm inside. Both ends are half circles, and the bar is square, 4 x 4 mm", "Links 22.5 mm apart from middle to middle, turned around the length of the chain by 45° to one side and 45° to the other in turn", "The lowest corner of each link cut flat, 7.5 mm below the middle of the chain, so that it stands on the bed"],
    placement: "Chain along x, its middle line at y = 0 and z = 7.5, the fourth link in the middle at x = 0. The first link leans so that its upper side points toward +y.",
    does: "Bends at every link and carries a load. No link can come off. The upper bar of each link hangs free between its round ends while it prints, as a short bridge.",
    files: ["part"], pieces: Object.fromEntries(LINKS.map(({ name, x }) => [name, { file: "part", at: [x + 14, 0, 7.5] as Vec }])),
    facts: [
      bodies(7), ...LINKS.map(({ name }) => tunnels(1, name, "A link is a ring.")),
      bounds([-83.5, -LINK_HALF, 0], [83.5, LINK_HALF, 7.5 + LINK_HALF], "part", 0.1),
      ...LINKS.map(({ name }) => volume(LINK, name, 0.015, "1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed.")),
      points("shape of the links", EACH.flatMap((i) => [...[-15.7, -12.3, 12.3, 15.7].map((x) => onLink(i, x, 0, 0)), ...[-9.7, -6.3, 6.3, 9.7].map((w) => onLink(i, 0, w, 0)), ...[-1.7, 1.7].flatMap((d) => [onLink(i, 14, 0, d), onLink(i, -14, 0, d), onLink(i, 0, 8, d), onLink(i, 0, -8, d)])]),
        EACH.flatMap((i) => [...[-16.3, -11.7, 11.7, 16.3].map((x) => onLink(i, x, 0, 0)), ...[-10.3, -5.7, 5.7, 10.3].map((w) => onLink(i, 0, w, 0)), ...[-2.3, 2.3].flatMap((d) => [onLink(i, 14, 0, d), onLink(i, -14, 0, d), onLink(i, 0, 8, d), onLink(i, 0, -8, d)])]),
        "The points lie 0.3 mm on either side of each face, halfway along the sides and in the middle of the ends. This also shows to which side each link leans."),
      ...LINKS.slice(1).map(({ name }, i) => gap(`${LINKS[i].name} to ${name}`, [LINKS[i].name, name], [0.6, 0.95], "The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air.")),
      ...LINKS.slice(1).map(({ name }, i) => blocked(`${LINKS[i].name} holds ${name}`, [LINKS[i].name, name], 8, {
        "8 mm along the chain": (t) => ({ [name]: shift(8 * t, 0, 0) }), "24 mm sideways": (t) => ({ [name]: shift(0, 24 * t, 0) }), "24 mm up": (t) => ({ [name]: shift(0, 0, 24 * t) }),
      }, "A linked ring meets its neighbor in every direction before it has moved by its own width.")),
      free("links bend", LINKS.slice(1).map(({ name }, i) => [LINKS[i].name, name]), 0.05, 8, (t) => curled(10 * Math.sin(2 * Math.PI * t)), "The chain curls by 10° at every link, to one side and then to the other. 0.05 mm leaves room for flat pieces."),
      overhang(20, "All sides of the links lean 45°. 20 mm² covers coarse flat pieces in the round ends."),
      starts("part", [{ what: "edge", count: 7, height: [10.1, 10.4], length: 16 }],
        "The upper bar of each link leans 45° on both sides, so it begins as a sharp edge 12 mm long. The round ends hold it on both sides, and it prints as a bridge. Where they begin, the edge goes on for another 1.5 mm that lean by less than 10°."),
      bed(150, "Each link stands on a strip 2 mm wide and at least 12 mm long, 165 mm² together."),
    ],
  },
  {
    id: "ball-mount", level: 5, title: "Ball mount with a clamping ring",
    ask: "A mount for a small camera or lamp: a ball on a stem that tilts in any direction in a cup, and a ring that screws onto the cup and clamps the ball where I want it.",
    sizes: ["Foot 50 mm across and 6 mm thick, with three screw holes 4.5 mm across, evenly spaced on a circle 40 mm across", "Cup on a post 27.6 mm across that ends at z = 30. The hollow in it is half a ball with a 10.2 mm radius", "Ball 20 mm across with its middle at z = 30, on a stem 8 mm across that ends at z = 60", "Right-hand thread on the post between z = 17 and 30: 3 mm rise per turn, 3 turns, 1.2 mm tall. The ridge has straight sides and is 2 mm wide at its foot and 0.6 mm at its crest. Each end may run out over the last sixth of a turn", "Ring 40 mm across, from z = 17 to 38. Inside, it is 30.6 mm across up to z = 31, with a matching ridge that points inward. It has the same shape and also 3 turns", "Above that, the inside of the ring follows the ball at a distance of 0.3 mm up to z = 36, and goes straight up from there"],
    placement: "Axis along z through x = y = 0, foot on z = 0, stem upright, one screw hole on the +x axis. The thread may start at any angle.",
    does: "With the ring loose the ball tilts by 20° to any side. Less than half a turn clamps it. The ring holds the ball, and the thread holds the ring.",
    files: ["base", "ball", "ring"], up: { ring: [0, 0, -1] },
    align: [{ piece: "ring", against: "base", turn: (t) => turn(Z, 360 * t), tries: 72, why: "The request leaves the start of the thread open, so the checker first turns the ring to where it has the most room." }],
    facts: [
      bodies(1, "base"), bodies(1, "ball"), bodies(1, "ring"), tunnels(3, "base"), tunnels(0, "ball"), tunnels(1, "ring"),
      bounds([-25, -25, 0], [25, 25, 30], "base", 0.1), bounds([-10, -10, 20], [10, 10, 60], "ball", 0.1), bounds([-20, -20, 17], [20, 20, 38], "ring", 0.1),
      volume(disk(25) * 6 + disk(13.8) * 24 - (disk(10.2) * 10.2 * 2) / 3 - 3 * disk(2.25) * 6 + SCREW(13.8, 15), "base", 0.02, "2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly."),
      volume((disk(10) * 40) / 3 + sum(Math.sqrt(84), 30, 10, () => disk(4)), "ball", 0.025, "2.5% covers curves cut into flat pieces, which matter more on parts this small."),
      volume(disk(20) * 21 - disk(15.3) * 14 - sum(1, 6, 1000, (z) => Math.PI * (10.3 ** 2 - z * z)) - Math.PI * (10.3 ** 2 - 36) * 2 + SCREW(15.3, 14.1), "ring", 0.02, "2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly."),
      holes("screw holes", 4.5, "z", [0, 120, 240].flatMap((a) => [0.2, 1, 5, 5.8].map((z) => around(20, a, z))), "base"), posts("foot", 50, "z", [[0, 0, 3]], "base"), line("foot thickness", [23.5, 0, -5], [23.5, 0, 40], [6], 0.05, "base", FLAT, 5),
      posts("bare post", 27.6, "z", [[0, 0, 7], [0, 0, 15]], "base"), { ...posts("post", 27.6, "z", [[0, 0, 19.5], [0, 0, 23], [0, 0, 27]], "base"), air: 15.15, why: RIDGE },
      ...ridge("base", { ...TWIST, radius: 13.8, tall: 1.2 }, 17, 30), ...ridge("ring", { ...TWIST, radius: 15.3, tall: -1.2 }, 17, 31),
      points("round cup", CUP(10.4), CUP(10), "The points lie 0.2 mm on either side of the hollow, more than flat pieces cost.", "base"),
      points("round ball", [...CUP(9.8), ...LID(9.8)], [...CUP(10.2), ...LID(10.2)], "The points lie 0.2 mm on either side of the ball, more than flat pieces cost.", "ball"), posts("stem", 8, "z", [[0, 0, 42], [0, 0, 59]], "ball"),
      posts("ring outside", 40, "z", [[0, 0, 18], [0, 0, 37]], "ring"), { ...holes("ring inside", 30.6, "z", [[0, 0, 17.5], [0, 0, 24], [0, 0, 30.5]], "ring"), air: 13.95, why: RIDGE }, holes("opening of the ring", 2 * Math.sqrt(10.3 ** 2 - 36), "z", [[0, 0, 37], [0, 0, 37.8]], "ring"),
      points("ring follows the ball", [...LID(10.5), [14.5, 0, 31.2]], LID(10.1), "The points lie 0.2 mm on either side of the surface.", "ring"),
      gap("ball in cup", ["base", "ball"], [0.12, 0.26], "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part."), gap("ball in ring", ["ring", "ball"], [0.2, 0.36], "The drawn gap is 0.3 mm. Flat pieces may cost 0.05 mm on each part."),
      gap("thread", ["base", "ring"], [0.18, 0.36], "The drawn sizes leave 0.3 mm. Less than 0.18 mm binds on most printers."),
      free("ball tilts", [["base", "ball"], ["ring", "ball"]], 0.09, 24, (t) => ({ ball: then(turn(X, 20 * Math.sin(Math.PI * t), BALL), turn(Z, 360 * t, BALL)) }), "A round ball keeps its 0.2 mm of room at any tilt, less 0.05 mm for flat pieces on each part and 0.01 mm for rounding. The stem moves once around the opening while it tilts to 20° and back."),
      free("ring unscrews", [["base", "ring"], ["ball", "ring"]], 0.15, 30, (t) => unscrew(5 * t), "The drawn 0.3 mm less 0.05 mm for flat pieces on each part and 0.05 mm for a thread that is not quite even, over five turns. After that the ring is off."),
      blocked("ring holds the ball", ["ring", "ball"], 4, { "2 mm up": (t) => ({ ball: shift(0, 0, 2 * t) }), ...SIDEWAYS((x, y) => (t) => ({ ball: shift(2 * x * t, 2 * y * t, 0) }), "2 mm") }, "The ring closes to 16.7 mm above the 20 mm ball, with 0.3 mm of room."),
      blocked("thread holds the ring", ["base", "ring"], 6, { "2 mm up": (t) => ({ ring: shift(0, 0, 2 * t) }) }, "The ridges have 0.75 mm of play along the axis."),
      sunk("ball tilts under the ring", [["ball", ["base"]], ["ring", ["base", "ball"]]], 4, (t) => ({ ball: turn(X, 20 * t, BALL) })),
      blocked("ring clamps the ball", ["ring", "ball"], 8, { "half a turn to the right": (t) => ({ ring: then(unscrew(-t / 2).ring, shift(0, 0, 0.5 * t)), ball: shift(0, 0, -0.2 * t) }) },
        "Half a turn lowers the ring by 1.5 mm. The thread lets it slip back up by 0.5 mm at most, and the ball drops by 0.2 mm into its cup. That leaves 1 mm, and 0.7 mm is enough to press on the ball."),
      overhang(420, "Upside down, the hollow of the ring opens upward. Only the lower side of its ridge hangs over, 1.4 mm wide over 280 mm of thread.", "ring"),
      starts("ring"),
    ],
  },
  {
    id: "crossing-manifold", level: 5, title: "Manifold with crossing channels",
    ask: "A block that carries two separate flows of water past each other. One comes in at the left and splits into two outlets at the right. The other runs from front to back and arches over the first.",
    sizes: ["Block 80 x 60 x 30 mm", "All channels round, 10 mm across", "First flow: enters in the middle of the left face at z = 10, runs straight to the middle of the block and splits there. From there to the right face, each branch swings to the side in an S made of two equal arcs, without a straight piece. It leaves the face square to it, at z = 10 and 16 mm from the middle", "Second flow: enters the front face at x = -12, z = 10, rises in an S made of two equal arcs and is highest above the first flow, at y = 0 and z = 22.5. From there it comes down the same way to the back face, without a level piece on top"],
    placement: "Long side along x, middle at x = y = 0, underside at z = 0. Left is -x, front is -y.",
    does: "The flows never mix: at least 2.5 mm of material stays between them. No channel has a corner.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(3, "part", "The branched channel has three openings and counts two ways, the other one has two openings and counts one. If they met inside, there would be four."),
      bounds([-40, -30, 0], [40, 30, 30]), volume(80 * 60 * 30 - CHANNELS()),
      section("left face", "x", -39.5, 1800 - disk(5), 1, 1), section("right face", "x", 39.5, 1800 - 2 * disk(5), 1, 2), section("front face", "y", -29.5, 2400 - disk(5), 1, 1), section("back face", "y", 29.5, 2400 - disk(5), 1, 1),
      line("both flows where they cross", [-12, 0, -5], [-12, 0, 35], [5, 10, 2.5, 10, 2.5], 0.1), line("branches near the outlets", [38, -35, 10], [38, 35, 10], [30 - side.at(38) - 5.012, 10.024, 2 * side.at(38) - 10.024, 10.024, 30 - side.at(38) - 5.012], 0.1),
      points("S-shaped branches", [[20, 0, 10], [20, 14.5, 10], [20, -14.5, 10]], [[-39, 0, 10], [-20, 0, 10], [0, 0, 10], ...BRANCH.flatMap(([x, y]) => [[x, y, 10], [x, -y, 10]] as Vec[])], "The points lie on the middle lines of the channels, or at least 1 mm beside the channels."),
      points("arched channel", [[-12, -15, 24], [-12, 15, 24], [-12, 15, 9]], ARCH.flatMap(([y, z]) => [[-12, y, z], [-12, -y, z]] as Vec[]), "The points lie on the middle line of the channel, or at least 1 mm beside the channel."),
      holes("inlet", 10, "x", [[-39.8, 0, 10], [-39, 0, 10], [-20, 0, 10]]), holes("outlets", 10, "x", [[39.9, 16, 10], [39.9, -16, 10]]), holes("arch at the faces", 10, "y", [[-12, -29.9, 10], [-12, 29.9, 10]]), holes("top of the arch", 10, "y", [[-12, 0, 22.5]]),
      ...[1, -1].map((way) => holes(`turning point of the branch toward ${way > 0 ? "+" : "-"}y`, 10, slope(40, 16, way), [[20, 8 * way, 10]])),
      // the first arcs of the two branches overlap, so only the second ones are round all around
      ...[1, -1].map((way) => { const { at: [x, y], way: [along, across] } = arcMiddle(40, 16); return holes(`second arc of the branch toward ${way > 0 ? "+" : "-"}y`, 10, [along, way * across, 0], [[40 - x, way * (16 - y), 10]]); }),
      ...[1, -1].map((way) => { const { at: [y, z], way: [along, up] } = arcMiddle(30, 12.5); return holes(`arcs of the arch toward ${way > 0 ? "-" : "+"}y`, 10, [0, along, way * up], [[-12, way * (y - 30), 10 + z], [-12, -way * y, 22.5 - z]]); }),
      ...[1, -1].map((way) => { const [along, rise] = slope(30, 12.5, way); return holes(`turning point of the arch at y = ${-15 * way}`, 10, [0, along, rise], [[-12, -15 * way, 16.25]]); }),
      wall(2.4, "The flows are 2.5 mm apart where they cross, and flat pieces may cost 0.05 mm on each side. The space ends before the branches part, since the wedge between them belongs to one flow.", [[-40, -30, 0], [0, 30, 30]]),
      thin(2.2, 0.004, "The thinnest places are 2.5 mm above and below the arch. 0.4% covers the sharp wedge where the branches part."),
      overhang(1700, "The ceilings of the lying round channels hang more than 50° from upright over 7 mm of their 31 mm around. That is 190 mm of channel and prints as a small arch."),
      starts("part", [{ what: "edge", count: 1, height: [14.2, 14.7], length: 6.5 }, { what: "patch", count: 4, height: [14.7, 15.1], length: 60 }, { what: "patch", count: 1, height: [27.2, 27.6], length: 12 }],
        "The ceilings of round channels 10 mm across close with a bridge up to 3 mm wide, and coarse flat pieces make it wider. Where the branches part, the wall between them starts as an edge over the wider channel, held by the ceiling at both ends."),
    ],
  },
  {
    id: "crank-slider", level: 5, title: "Crank that moves a slider",
    ask: "A small working model that turns a rotation into a back-and-forth movement: a base with rails, a crank wheel, a connecting rod and a slider that the rails hold down.",
    sizes: ["Base plate 140 x 50 x 5 mm, with a post 8 mm across that ends at z = 10.6", "Crank wheel 40 mm across from z = 5.4 to 11.4, bore 8.4 mm, with a pin 6 mm across, 15 mm from the axis, that ends at z = 17.2", "Rod from z = 11.8 to 16.8, 12 mm wide with round ends, two holes 6.4 mm across and 50 mm apart", "Slider 24 mm long from z = 5.4 to 11.4. It is 20 mm wide up to z = 7.7, narrows at 45° to 16 mm at z = 9.7, and carries a pin 6 mm across in its middle that ends at z = 17.2", "Two rails 66 mm long that end at z = 10.6, one on each side of the middle. Their outsides are 28.6 mm apart. Inside, they are 20.6 mm apart up to z = 8, close in at 45° to 16.6 mm at z = 10, and go straight up from there"],
    placement: "All parts where they belong in the finished model, with the crank pin and the slider as far toward +x as they go. Crank axis along z through x = y = 0. Base plate from x = -30 to 110 with y = 0 in its middle and its underside at z = 0. Rails from x = 24 to 90.",
    does: "One turn of the crank moves the slider 30 mm back and forth. Nothing jams, not even when crank, rod and slider have dropped onto each other and the gaps between them have closed. The slider cannot lift off.",
    files: ["base", "crank", "rod", "slider"],
    facts: [
      ...["base", "crank", "rod", "slider"].map((f) => bodies(1, f)), tunnels(0, "base"), tunnels(1, "crank"), tunnels(2, "rod"), tunnels(0, "slider"),
      bounds([-30, -25, 0], [110, 25, 10.6], "base"), bounds([-20, -20, 5.4], [20, 20, 17.2], "crank", 0.1), bounds([9, -6, 11.8], [71, 6, 16.8], "rod", 0.1), bounds([53, -10, 5.4], [77, 10, 17.2], "slider"),
      volume(140 * 50 * 5 + disk(4) * 5.6 + 2 * 66 * 25.6, "base"), volume((disk(20) - disk(4.2)) * 6 + disk(3) * 5.8, "crank"), volume((50 * 12 + disk(6) - 2 * disk(3.2)) * 5, "rod"), volume(109.2 * 24 + disk(3) * 5.8, "slider"),
      section("rails", "x", 60, 50 * 5 + 2 * 25.6, 1, 0, "base"), section("slider", "x", 55, 109.2, 1, 0, "slider"),
      ...[30, 57, 85].flatMap((x) => [line(`between the rails at x = ${x}`, [x, -30, 6.5], [x, 30, 6.5], [4, 20.6, 4], 0.05, "base"), line(`lips of the rails at x = ${x}`, [x, -30, 10.3], [x, 30, 10.3], [6, 16.6, 6], 0.05, "base")]), line("slanted lips", [57, -30, 9], [57, 30, 9], [5, 18.6, 5], 0.05, "base"),
      ...[-13, 13].flatMap((y) => [line(`length of the rail at y = ${y}`, [-40, y, 8], [120, y, 8], [66], 0.05, "base", FLAT, 64), line(`height of the rail at y = ${y}`, [57, y, -5], [57, y, 20], [10.6], 0.05, "base", FLAT, 5)]),
      line("base plate", [0, 20, -5], [0, 20, 20], [5], 0.05, "base", FLAT, 5), posts("post", 8, "z", [[0, 0, 5.5], [0, 0, 10.5]], "base"), line("height of the post", [0, 0, -5], [0, 0, 20], [10.6], 0.05, "base", FLAT, 5),
      posts("crank wheel", 40, "z", [[0, 0, 8]], "crank"), holes("bore of the crank", 8.4, "z", [[0, 0, 6], [0, 0, 11]], "crank"), posts("crank pin", 6, "z", [[15, 0, 11.6], [15, 0, 17]], "crank"), line("thickness of the wheel", [-10, 0, 0], [-10, 0, 20], [6], 0.05, "crank", FLAT, 5.4),
      holes("holes of the rod", 6.4, "z", [[15, 0, 12], [15, 0, 16.5], [65, 0, 12], [65, 0, 16.5]], "rod"), line("width of the rod", [40, -10, 14], [40, 10, 14], [12], 0.05, "rod"), points("round ends of the rod", [135, 180, 225].flatMap((a) => ROD(5.8, a)), [135, 180, 225].flatMap((a) => ROD(6.2, a)), "The points lie 0.2 mm on either side of the ends, more than flat pieces cost.", "rod"),
      ...[55, 75].flatMap((x) => [line(`foot of the slider at x = ${x}`, [x, -15, 6.5], [x, 15, 6.5], [20], 0.05, "slider"), line(`slanted sides of the slider at x = ${x}`, [x, -15, 8.7], [x, 15, 8.7], [18], 0.05, "slider"), line(`top of the slider at x = ${x}`, [x, -15, 10.5], [x, 15, 10.5], [16], 0.05, "slider")]),
      line("height of the slider", [57, 0, 0], [57, 0, 20], [6], 0.05, "slider", FLAT, 5.4), posts("slider pin", 6, "z", [[65, 0, 11.6], [65, 0, 17]], "slider"),
      gap("slider in its rails", ["base", "slider"], [0.25, 0.32], "The drawn gap is 0.3 mm between upright faces. All faces are flat, so there is little to allow for."), gap("crank on its post", ["base", "crank"], [0.12, 0.25], TURNING), gap("rod on the crank", ["crank", "rod"], [0.12, 0.25], TURNING), gap("rod on the slider", ["rod", "slider"], [0.12, 0.25], TURNING),
      free("one turn of the crank", [["base", "crank"], ["base", "rod"], ["base", "slider"], ["crank", "rod"], ["rod", "slider"], ["crank", "slider"]], 0.1, 24, (t) => crankTurned(360 * t), "All drawn gaps are 0.2 mm or more. Flat pieces may cost 0.05 mm on each part."),
      sunk("one turn after everything has dropped", [["crank", ["base"]], ["slider", ["base"]], ["rod", ["crank", "slider", "base"]]], 24, (t) => crankTurned(360 * t),
        "Crank and slider drop by 0.4 mm onto the plate, and the rod by 0.8 mm onto them. Its underside then turns at z = 11, 0.4 mm above post and rails. 0.05 mm covers flat pieces."),
      blocked("rails hold the slider", ["base", "slider"], 4, { "1.5 mm up": (t) => ({ slider: shift(0, 0, 1.5 * t) }), "1 mm along y": (t) => ({ slider: shift(0, t, 0) }), "1 mm against y": (t) => ({ slider: shift(0, -t, 0) }) }, "The gaps are 0.3 mm sideways and 0.6 mm up."),
      blocked("crank moves the rod", ["crank", "rod"], 4, { "15° alone": (t) => ({ crank: turn(Z, 15 * t) }) }, "15° take the pin 3.9 mm away from the rod, which has 0.2 mm of room."),
      blocked("rod moves the slider", ["rod", "slider"], 4, { "1 mm along x": (t) => ({ rod: shift(t, 0, 0) }) }, "The pin has 0.2 mm of room in the rod."),
      overhang(5, "The rails close in at 45°. 5 mm² covers slivers in the mesh.", "base"), overhang(5, "Everything rises straight up or leans inward. 5 mm² covers slivers in the mesh.", "slider"),
      starts("base"), starts("slider"),
    ],
  },
];
