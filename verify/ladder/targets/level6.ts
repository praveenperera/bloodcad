import type { Pose, Target } from "../facts.ts";
import { areaOf, cap, disk, rounded, sum } from "../hand.ts";
import { FLAT, at, blocked, bodies, bounds, free, gap, holes, line, overhang, points, posts, section, starts, sunk, thread, tunnels, volume, wall } from "../say.ts";
import { shift, turn, type Vec } from "../vec.ts";

const { PI, cos, hypot, sin, sqrt } = Math;
const RAD = PI / 180;

/** The outside of the scale ring from the side: an arc through 30, 33 and 30 mm at z = 0, 15 and 30 */
const BULGE = 39;
export const ringRadius = (z: number) => 33 - BULGE + sqrt(BULGE ** 2 - (z - 15) ** 2);
/** A place on the ring, `across` mm to the right of an angle, seen from outside, and `depth` mm below the surface, square to it */
function onRing(degrees: number, across: number, z: number, depth: number): Vec {
  const up = (z - 15) / BULGE, out = sqrt(1 - up * up), r = ringRadius(z) - depth * out, a = degrees * RAD + across / ringRadius(z);
  return [r * cos(a), r * sin(a), z - depth * up];
}
/** The seven strokes of a digit, 3 x 5 mm outside and 0.8 mm wide: middle across, middle up, half its width and half its height */
const STROKES = { top: [0, 4.6, 1.5, 0.4], middle: [0, 2.5, 1.5, 0.4], bottom: [0, 0.4, 1.5, 0.4], highLeft: [-1.1, 3.75, 0.4, 1.25], highRight: [1.1, 3.75, 0.4, 1.25], lowLeft: [-1.1, 1.25, 0.4, 1.25], lowRight: [1.1, 1.25, 0.4, 1.25] } as const;
type Stroke = keyof typeof STROKES;
const DIGITS: Record<string, Stroke[]> = {
  0: ["top", "highLeft", "highRight", "lowLeft", "lowRight", "bottom"], 1: ["highRight", "lowRight"], 2: ["top", "highRight", "middle", "lowLeft", "bottom"], 3: ["top", "highRight", "middle", "lowRight", "bottom"],
  4: ["highLeft", "highRight", "middle", "lowRight"], 5: ["top", "highLeft", "middle", "lowRight", "bottom"], 6: ["top", "highLeft", "middle", "lowLeft", "lowRight", "bottom"], 7: ["top", "highRight", "lowRight"],
  8: ["top", "highLeft", "highRight", "middle", "lowLeft", "lowRight", "bottom"], 9: ["top", "highLeft", "highRight", "middle", "lowRight", "bottom"],
};
/** Every digit of the scale, with the angle of its number and how far its middle lies to the side */
export const SCALE = Array.from({ length: 12 }, (_, i) => 30 * i).flatMap((angle) => [...String(angle)].map((digit, i, all) => ({ angle, across: 4 * (i - (all.length - 1) / 2), strokes: DIGITS[digit].map((s) => STROKES[s]), empty: (Object.keys(STROKES) as Stroke[]).filter((s) => !DIGITS[digit].includes(s)).map((s) => STROKES[s]) })));
/** The middle of each upright stroke lies away from the bars, so that no other stroke is there */
const strokeAt = ([x, z, w, h]: readonly number[]) => [x, w < h ? z + (z > 2.5 ? -0.2 : 0.2) : z] as const;
const INK = SCALE.reduce((area, { strokes }) => {
  let cells = 0;
  for (let i = 0; i < 30; i++) for (let k = 0; k < 50; k++) if (strokes.some(([x, z, w, h]) => Math.abs(-1.45 + i / 10 - x) < w && Math.abs(0.05 + k / 10 - z) < h)) cells++;
  return area + cells / 100;
}, 0);
export const MARKS = Array.from({ length: 36 }, (_, i) => ({ angle: 10 * i, from: i % 3 ? 20 : 18 }));
export const GROOVES = Array.from({ length: 72 }, (_, i) => 5 * i);

/** The mudguard: a wall whose cross-section is part of a circle around a place 330 mm from the axle. It gets wider toward the rear */
export const fenderRadius = (degrees: number) => 26 + (8 * (degrees - 42)) / 96;
/** A place at an angle around the axle, `side` degrees around the cross-section from its outermost point, `depth` mm below the outside */
export function onFender(degrees: number, side: number, depth: number, radius = fenderRadius(degrees)): Vec {
  const r = radius - depth, far = 330 + r * cos(side * RAD);
  return [far * cos(degrees * RAD), r * sin(side * RAD), far * sin(degrees * RAD)];
}
/** The volume of the wall between two angles and two depths */
const fender = (from: number, to: number, outer: number, inner: number) => sum(from, to, 400, (a) => {
  const [r, s] = [fenderRadius(a) - outer, fenderRadius(a) - inner], half = 70 * RAD;
  return RAD * (330 * half * (r * r - s * s) + (2 * sin(half) * (r ** 3 - s ** 3)) / 3);
});
/** One lug of the mudguard, less what lies inside its wall */
const LUG = sum(-8, 8, 160, (x) => sum(22, 27, 100, (y) => sum(326, 342, 320, (z) => {
  const far = hypot(x, z), r = hypot(far - 330, y), wall = fenderRadius(90 - x / 330 / RAD), side = Math.atan2(y, far - 330) / RAD;
  return (z >= 334 || hypot(x, z - 334) < 8) && hypot(x, z - 334) > 2.1 && !(r < wall && r > wall - 2.4 && side < 70) ? 1 : 0;
})));
const SIDES = [-66, -45, -20, 0, 20, 45, 66];
/** Points of the wall and beside it, between two angles */
const fenderWall = (angles: number[], outer = 0, inner = 2.4) => ({ inside: angles.flatMap((a) => SIDES.flatMap((s) => [onFender(a, s, outer + 0.2), onFender(a, s, inner - 0.2)])), outside: angles.flatMap((a) => SIDES.flatMap((s) => [onFender(a, s, outer - 0.2), onFender(a, s, inner + 0.2)])) });
/** The way around the axle at an angle, toward the rear or the front */
const tangent = (degrees: number, way: number): Vec => [-way * sin(degrees * RAD), 0, way * cos(degrees * RAD)];
const along = (degrees: number, way: number) => (t: number) => shift(-way * t * sin(degrees * RAD), 0, way * t * cos(degrees * RAD));

/** The channel of the elbow: half its width along y and half its height across that, at an angle of the bend */
const channel = (bend: number) => [12 + bend / 9, 12 - bend / 18] as const;
/** A place `grown` mm outside the channel, measured square to its edge, at an angle of the bend and a share of the way around it */
export function onElbow(bend: number, around: number, grown: number): Vec {
  const [a, b] = channel(bend), t = 2 * PI * around, long = hypot(b * cos(t), a * sin(t));
  const y = a * cos(t) + (grown * b * cos(t)) / long, u = b * sin(t) + (grown * a * sin(t)) / long;
  return [45 - (45 + u) * cos(bend * RAD), y, (45 + u) * sin(bend * RAD)];
}
/** The area between the channel and the same shape grown by some mm: a strip along its edge, and round corners that add up to a circle */
const grownBy = (bend: number, grown: number) => { const [a, b] = channel(bend); return grown * sum(0, 2 * PI, 2000, (t) => hypot(a * sin(t), b * cos(t))) + disk(grown); };
const ELBOW = [3, 15, 30, 45, 60, 75, 87], AROUND = Array.from({ length: 24 }, (_, i) => i / 24);
/** A place in the flange, `x` along the pipe */
const onFlange = (x: number, around: number, grown: number): Vec => { const [, y, z] = onElbow(90, around, grown); return [x, y, z]; };
/** The ridge of the thread: four turns, 2 mm wide at its foot and 0.8 mm at its crest */
const THREADS = 4 * 2 * PI * 15 * 1.4 * 1.2;
export const NOZZLE: Vec[] = [[0, 31.6, 45], [0, -31.6, 45], [0, 0, 61.6], [0, 0, 28.4]];

const Z: Vec = [0, 0, 1];
/** The wheel of the step drive around its axis: six slots, and between them six hollows for the disk of the crank */
const inWheel = (x: number, y: number) => {
  const r = hypot(x, y), a = Math.atan2(y, x) / RAD, sector = (((a + 30) % 60) + 60) % 60 - 30, slot = 30 - Math.abs(sector), beside = r * sin(slot * RAD), out = r * cos(slot * RAD);
  return r < 43.3 && r > 4.2 && !(out > 24.6 && beside < 3.2) && hypot(out - 24.6, beside) > 3.2 && hypot(r * cos(sector * RAD) - 50, r * sin(sector * RAD)) > 19.4;
};
/** Where the crank and the wheel are after the crank has turned by an angle from its first place, where its pin points away from the wheel */
export const stepped = (degrees: number): Pose => {
  const pin = ((degrees % 360) + 360) % 360 - 180, turns = Math.floor(degrees / 360);
  const moved = pin <= -60 ? 0 : pin >= 60 ? 60 : 30 + Math.atan2(25 * sin(pin * RAD), 50 - 25 * cos(pin * RAD)) / RAD;
  return { crank: turn(Z, degrees), wheel: turn(Z, -60 * turns - moved, [50, 0, 0]) };
};
/** A place on the wheel, given by a direction, how far out it is and how far to the left of that direction */
const onWheel = (degrees: number, out: number, left: number, z: number): Vec => [50 + out * cos(degrees * RAD) - left * sin(degrees * RAD), out * sin(degrees * RAD) + left * cos(degrees * RAD), z];
const DOTS = [[26, 4.5], [26, 0], [26, -4.5], [21, 4.5], [21, 0], [21, -4.5]] as const;
/** The dots of all six fields, and the places of a field that have none */
export const dotted = (z: number, some: boolean): Vec[] => [0, 1, 2, 3, 4, 5].flatMap((field) => DOTS.flatMap(([out, left], i) => (i <= field === some ? [onWheel(60 * field, out, left, z)] : [])));
const PILLARS = [[-29, -43], [-29, 43], [93, -43], [93, 43]] as const;

export const level6: Target[] = [
  {
    id: "scale-ring", level: 6, title: "Ring with a scale on a bulging face",
    ask: "A ring for turning a dial by hand. Its outside bulges like a barrel, and a scale is cut into it: a mark every 10°, and a number at every third mark. Below the numbers, a band of upright grooves gives grip.",
    sizes: ["30 mm tall. The outside is 60 mm across at both ends and 66 mm halfway up, and follows one circular arc in between", "Bore 54 mm across, but only 50 mm from the underside up to z = 4", "36 marks, each 0.8 mm wide, from z = 20 to 25. Those at the numbers already begin at z = 18", "The numbers 0, 30, 60 and so on up to 330, each centered below its mark, from z = 12 to 17", "Digits as on a pocket calculator, made of straight strokes 0.8 mm wide with square ends. Each digit is 3 mm wide and 5 mm tall outside, and there is 1 mm between two. A 1 is the two strokes at the right of its 3 mm, and a 7 has three strokes. A 6 has a bar at the top and a 9 one at the bottom", "Marks and digits are 0.6 mm deep everywhere, measured square to the bulging surface, and their sides go straight in", "72 evenly spaced grooves for grip, from z = 3 to 9 on the surface. Each is a V with 90° between its sides and 0.8 mm deep, also measured square to the surface"],
    placement: "Axis along z through x = y = 0, underside at z = 0. The mark and the number 0 are on the +x side, and so is the middle of one groove. Seen from above, the numbers grow counterclockwise. The digits stand upright, with their tops toward +z.",
    does: "Every mark and digit is equally deep, so that the scale can be filled with paint.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-33, -33, 0], [33, 33, 30], "part", 0.1),
      volume(sum(0, 30, 3000, (z) => disk(ringRadius(z))) - disk(25) * 4 - disk(27) * 26 - 0.6 * (INK + MARKS.reduce((area, { from }) => area + 0.8 * (25 - from), 0)) - 72 * 0.64 * 6.1, "part", 0.005, "0.5% covers curves cut into flat pieces. The digits are 1%, the marks 0.6% and the grooves 1.7%."),
      ...[1.5, 10.5, 28.5].map((z) => posts(`bulge at z = ${z}`, 2 * ringRadius(z), "z", [[0, 0, z]])), holes("stop in the bore", 50, "z", at([0.2, 2, 3.8], [[0, 0]])), holes("bore", 54, "z", at([4.2, 15, 29.8], [[0, 0]])),
      points("marks", MARKS.flatMap(({ angle, from }) => [onRing(angle, 0, 22.5, 0.75), onRing(angle, 0.55, 22.5, 0.3), onRing(angle, -0.55, 22.5, 0.3), onRing(angle, 0, from - 0.3, 0.3), onRing(angle, 0, 25.3, 0.3)]), MARKS.flatMap(({ angle, from }) => [onRing(angle, 0, 22.5, 0.45), onRing(angle, 0.25, 22.5, 0.3), onRing(angle, -0.25, 22.5, 0.3), onRing(angle, 0, from + 0.3, 0.3), onRing(angle, 0, 24.7, 0.3)]),
        "The points lie 0.15 mm on either side of the floor and the sides of each mark, and 0.3 mm on either side of its ends. Flat pieces cost 0.05 mm."),
      points("digits", SCALE.flatMap(({ angle, across, strokes, empty }) => [...strokes.map(strokeAt).map(([x, z]) => onRing(angle, across + x, 12 + z, 0.75)), ...empty.map(strokeAt).map(([x, z]) => onRing(angle, across + x, 12 + z, 0.3)), ...[1.25, 3.75].map((z) => onRing(angle, across, 12 + z, 0.2)), ...[-1.75, 1.75].map((x) => onRing(angle, across + x, 14.5, 0.2)), onRing(angle, across, 11.75, 0.2), onRing(angle, across, 17.25, 0.2)]),
        SCALE.flatMap(({ angle, across, strokes }) => strokes.map(strokeAt).map(([x, z]) => onRing(angle, across + x, 12 + z, 0.45))), "Each stroke that belongs to a digit is open 0.45 mm deep and closed at 0.75 mm, and each of the seven that does not is closed. The insides of the digits and the places around them are closed too."),
      points("grooves", GROOVES.flatMap((a) => [...[3.5, 6, 8.5].flatMap((z) => [onRing(a, 0, z, 0.95), onRing(a, 0.5, z, 0.5), onRing(a, -0.5, z, 0.5), onRing(a + 2.5, 0, z, 0.15)]), onRing(a, 0, 2.6, 0.3), onRing(a, 0, 9.4, 0.3)]), GROOVES.flatMap((a) => [3.5, 6, 8.5].flatMap((z) => [onRing(a, 0, z, 0.65), onRing(a, 0.5, z, 0.12), onRing(a, -0.5, z, 0.12)])),
        "The points lie 0.15 mm above and below the bottom of each groove and 0.13 mm or more on either side of its flanks, at three heights, and 0.4 mm beyond its ends."),
      line("stop", [26, 0, -5], [26, 0, 40], [4], 0.05, "part", FLAT, 5),
      overhang(165, "Only the upper ends of grooves, marks and strokes hang over, by 0.8 mm at most. Together they are 154 mm²."),
      starts(),
    ],
  },
  {
    id: "bike-fender", level: 6, title: "Mudguard in three pieces",
    ask: "A mudguard for a bicycle wheel, bent around the wheel and arched across it, and wider at the rear than at the front. It is too long for the printer, so it comes in three pieces that slide into each other and get glued. Two lugs in the middle hold the stays.",
    sizes: ["It goes around the axle of the wheel from 42° to 138°. Angles count from +x toward +z, so 90° is straight above the axle", "Cut at any angle by a plane through the axle, the wall shows as part of a ring: 70° to each side of its outermost point, around a middle that is 330 mm from the axle. The outer radius of this ring grows evenly from 26 mm at 42° to 34 mm at 138°, and the wall is 2.4 mm thick", "The edges along both sides are cut toward the middle of that ring", "The front piece goes from 42° to 74°, the middle one from 74.05° to 106°, and the rear one from 106.05° to 138°. All cuts lie in planes through the axle", "At its rear end, the front piece goes on for another 2° with only the inner 1.1 mm of its wall, as a tongue. The middle piece has the same tongue at its rear end", "For the tongue, the middle and rear pieces have only the outer 1.1 mm of their wall over their first 2.05°", "Two lugs on the middle piece, one on each side: plates from y = 22 to 27 and from y = -27 to -22, 16 mm wide along x and centered on x = 0. Each has a flat top at z = 342 inside the mudguard and a round lower end with an 8 mm radius around a hole 4.2 mm across at z = 334"],
    placement: "All three pieces as they sit on the bicycle: axle of the wheel along y through x = z = 0. The front, at 42°, is toward +x.",
    does: "Each piece fits on a 256 mm bed, standing on one end. The tongues leave room for glue, and rain finds no straight way through the joints.",
    files: ["front", "middle", "rear"], up: { front: tangent(42, 1), middle: tangent(74, 1), rear: tangent(138, -1) }, supports: { middle: "under both lugs" },
    facts: [
      bodies(1, "front"), bodies(1, "middle"), bodies(1, "rear"), tunnels(0, "front"), tunnels(2, "middle", "One hole in each lug."), tunnels(0, "rear"),
      volume(fender(42, 74, 0, 2.4) + fender(74, 76, 1.3, 2.4), "front", 0.01), volume(fender(76.1, 106, 0, 2.4) + fender(74.05, 76.1, 0, 1.1) + fender(106, 108, 1.3, 2.4) + 2 * LUG, "middle", 0.01), volume(fender(108.1, 138, 0, 2.4) + fender(106.05, 108.1, 0, 1.1), "rear", 0.01),
      ...(["front", "middle", "rear"] as const).map((file, i) => { const { inside, outside } = fenderWall([[42.3, 50, 58, 66, 73.7], [76.5, 82, 86, 94, 100, 105.7], [108.5, 114, 122, 130, 137.7]][i]); return points(`wall of the ${file} piece`, inside, outside, "The points lie 0.2 mm on either side of the outside and the inside, more than flat pieces cost.", file); }),
      ...(["front", "middle"] as const).map((file, i) => { const { inside, outside } = fenderWall([74.3 + 32 * i, 75.7 + 32 * i], 1.3); return points(`tongue of the ${file} piece`, inside, [...outside, ...SIDES.map((s) => onFender(76.2 + 32 * i, s, 1.85))], "The points lie 0.2 mm on either side of the tongue and 1 mm beyond its end.", file); }),
      ...(["middle", "rear"] as const).map((file, i) => { const { inside, outside } = fenderWall([74.3 + 32 * i, 75.7 + 32 * i], 0, 1.1); return points(`room for the tongue in the ${file} piece`, inside, [...outside, ...SIDES.map((s) => onFender(73.85 + 32 * i, s, 0.5))], "The points lie 0.2 mm on either side of the thin wall and 1 mm before its end.", file); }),
      points("side edges of the front piece", [50, 66].flatMap((a) => [-69.4, 69.4].map((s) => onFender(a, s, 1.2))), [50, 66].flatMap((a) => [-70.6, 70.6].map((s) => onFender(a, s, 1.2))), "The points lie 0.3 mm on either side of the edges.", "front"), points("side edges of the middle piece", [82, 100].flatMap((a) => [-69.4, 69.4].map((s) => onFender(a, s, 1.2))), [82, 100].flatMap((a) => [-70.6, 70.6].map((s) => onFender(a, s, 1.2))), "The points lie 0.3 mm on either side of the edges.", "middle"), points("side edges of the rear piece", [114, 130].flatMap((a) => [-69.4, 69.4].map((s) => onFender(a, s, 1.2))), [114, 130].flatMap((a) => [-70.6, 70.6].map((s) => onFender(a, s, 1.2))), "The points lie 0.3 mm on either side of the edges.", "rear"),
      points("ends of the mudguard, front", SIDES.map((s) => onFender(42.05, s, 1.2)), SIDES.map((s) => onFender(41.95, s, 1.2)), "The points lie 0.3 mm on either side of the end.", "front"), points("ends of the mudguard, rear", SIDES.map((s) => onFender(137.95, s, 1.2)), SIDES.map((s) => onFender(138.05, s, 1.2)), "The points lie 0.3 mm on either side of the end.", "rear"),
      holes("holes for the stays", 4.2, "y", [-26.5, -24.5, -22.5, 22.5, 24.5, 26.5].map((y): Vec => [0, y, 334]), "middle"), ...[-24.5, 24.5].map((y) => line(`thickness of the lug at y = ${y}`, [0, y - 10, 329], [0, y + 10, 329], [5], 0.05, "middle")),
      points("lugs", [-24.5, 24.5].flatMap((y): Vec[] => [[7.7, y, 336], [-7.7, y, 336], [0, y, 326.3], [5.4, y, 328.6], [-5.4, y, 328.6], [0, Math.sign(y) * 22.4, 341.7]]), [-24.5, 24.5].flatMap((y): Vec[] => [[8.3, y, 336], [-8.3, y, 336], [0, y, 325.7], [5.9, y, 328.1], [-5.9, y, 328.1], [0, Math.sign(y) * 22.4, 342.3]]), "The points lie 0.25 mm or more on either side of the outline.", "middle"),
      gap("front to middle", ["front", "middle"], [0.12, 0.3], "The drawn gap is 0.2 mm between tongue and wall and 0.3 mm at the ends. Flat pieces may cost 0.05 mm on each part, but both bend alike."), gap("middle to rear", ["middle", "rear"], [0.12, 0.3], "The drawn gap is 0.2 mm between tongue and wall and 0.3 mm at the ends. Flat pieces may cost 0.05 mm on each part, but both bend alike."),
      free("pieces slide together", [["front", "middle"], ["middle", "rear"]], 0.06, 12, (t) => ({ front: along(74, -20)(t), rear: along(106, 20)(t) }), "The tongues bend by 0.06 mm over their length and get wider by 0.17 mm, which takes some of the 0.2 mm. A straight pull still brings them out."),
      ...(["front", "rear"] as const).map((file) => blocked(`${file} piece is held sideways`, [file, "middle"], 4, { "1 mm along y": (t) => ({ [file]: shift(0, t, 0) }), "1 mm against y": (t) => ({ [file]: shift(0, -t, 0) }) }, "The tongue has 0.2 mm of room.")),
      ...(["front", "rear"] as const).map((file) => overhang(1, "Standing on its end, the wall leans by at most 35°. 1 mm² covers slivers in the mesh.", file)),
      starts("front"), starts("rear"),
    ],
  },
  {
    id: "hose-elbow", level: 6, title: "Elbow from a round thread to a flat nozzle",
    ask: "A pipe elbow that turns the flow by 90°. It starts with a round neck that has a thread for a nut, and ends in a wide and flat oval with a flange. On the way around the bend, the channel changes evenly from round to oval, and its wall is equally thick everywhere.",
    sizes: ["The middle line of the pipe comes up along z to the origin, bends toward +x around the line x = 45, z = 0 with a radius of 45 mm, and ends at x = 45, z = 45", "Cut square to the middle line, the channel is an ellipse at every angle of the bend. At the start it is a circle 24 mm across. At the end it is 44 mm wide along y and 14 mm high. Width and height both change evenly with the angle", "In each such cut, the wall is 2.4 mm thick all around, measured square to the edge of the channel", "Round neck below the bend, from z = -22 to 0: bore 24 mm, outside 28.8 mm across", "Collar around the neck, 36 mm across, from z = -3 to 0", "Right-hand thread on the neck: 3 mm rise per turn, 4 turns between z = -20 and -6, 1.2 mm tall. The ridge is 2 mm wide at the neck and 0.8 mm at its crest", "Flange from x = 45 to 49. Its outline is the oval end of the channel, grown by 14 mm all around. The channel goes straight through it", "Groove for a seal in the face of the flange, 1.6 mm deep. It follows the oval of the channel, from 3 mm to 5.4 mm outside its edge", "Four screw holes 4.4 mm across through the flange, their middles 9.6 mm outside the edge of the channel: one at the middle of each long and each short side"],
    placement: "Everything as the sizes say. The bend lies in the plane y = 0, the neck opens toward -z and the flange faces +x.",
    does: "Water flows through without a step. The seal lies in its groove all around, and the wall is never thinner than 2.4 mm.",
    files: ["part"], up: { part: [-1, 0, 0] }, supports: { part: "under the neck and the bend" },
    facts: [
      bodies(1), tunnels(5, "part", "The channel and four screw holes."), bounds([-18, -36, -22], [49, 36, 66], "part", 0.1),
      volume(sum(0, 90, 400, (bend) => 45 * RAD * grownBy(bend, 2.4)) + (disk(14.4) - disk(12)) * 22 + (disk(18) - disk(14.4)) * 3 + THREADS + 4 * (grownBy(90, 14) - 4 * disk(2.2)) - 1.6 * (grownBy(90, 5.4) - grownBy(90, 3)), "part", 0.015, "1.5% covers curves cut into flat pieces on both sides of a thin wall, thread ends that run out slowly, and what the flange and the collar share with the bend."),
      points("wall of the bend", ELBOW.flatMap((bend) => AROUND.flatMap((t) => [onElbow(bend, t, 0.2), onElbow(bend, t, 2.2)])), ELBOW.flatMap((bend) => [onElbow(bend, 0, -channel(bend)[0]), ...AROUND.flatMap((t) => [onElbow(bend, t, -0.2), ...(bend > 3 && bend < 87 ? [onElbow(bend, t, 2.6)] : [])])]), "The points lie 0.2 mm on either side of the inside and the outside, in 24 places around the pipe at seven angles. Flat pieces cost 0.05 mm."),
      holes("bore of the neck", 24, "z", at([-21.8, -11, -0.5], [[0, 0]])), { ...posts("neck", 28.8, "z", [[0, 0, -21.5], [0, 0, -13], [0, 0, -4]]), air: 15.75, why: "The ridge of the thread may start at any angle, so one circle lies just under it and the other just beyond its crest." }, posts("collar", 36, "z", [[0, 0, -1.5]]), ...[-16.5, 16.5].map((y) => line(`collar at y = ${y}`, [0, y, -25], [0, y, 5], [3], 0.05, "part", FLAT, 22)),
      thread("part", 15, 3, 1.4, -17.5, -8.5),
      section("flange", "x", 46, grownBy(90, 14) - 4 * disk(2.2), 1, 5),
      points("outline of the flange", AROUND.map((t) => onFlange(47, t, 13.8)), AROUND.map((t) => onFlange(47, t, 14.2)), "The points lie 0.2 mm on either side of the outline."), points("channel through the flange", AROUND.map((t) => onFlange(48.8, t, 0.2)), AROUND.map((t) => onFlange(48.8, t, -0.2)), "The points lie 0.2 mm on either side of the edge of the channel."),
      points("groove for the seal", AROUND.flatMap((t) => [onFlange(48.2, t, 2.8), onFlange(48.2, t, 5.6), onFlange(47.25, t, 4.2)]), AROUND.flatMap((t) => [onFlange(48.2, t, 3.2), onFlange(48.2, t, 5.2), onFlange(47.55, t, 4.2)]), "The points lie 0.2 mm on either side of its walls and 0.15 mm above and below its floor."),
      holes("screw holes", 4.4, "x", [45.2, 48.8].flatMap((x) => NOZZLE.map(([, y, z]): Vec => [x, y, z]))), ...NOZZLE.map(([, y, z]) => line(`thickness of the flange beside the hole at ${y}, ${z}`, [40, y + (y ? 0 : 3), z + (y ? 3 : 0)], [55, y + (y ? 0 : 3), z + (y ? 3 : 0)], [4], 0.05, "part", FLAT, 5)),
      wall(2.3, "The wall is 2.4 mm. Flat pieces may cost 0.05 mm on each side. The space holds the bend alone.", [[-40, -40, 0.2], [44.8, 40, 80]]),
    ],
  },
  {
    id: "step-drive", level: 6, title: "Drive that moves in steps",
    ask: "A counter to turn by hand. The crank turns evenly, but the wheel beside it moves by one sixth of a turn at a time and is held still in between. One to six dots on the wheel show through a window in the cover.",
    sizes: ["Base plate 136 x 100 mm, 4 mm thick, corners with an 8 mm radius. The axes of crank and wheel are 50 mm apart. The post for the crank is 8 mm across and ends at z = 13.6, the one for the wheel is 8 mm across and ends at z = 13", "Four pillars 9 mm across from the plate up to z = 16, with screw holes 2.9 mm across and 10 mm deep from the top, with a flat end. Their middles are 7 mm from the edges beside them", "Wheel 86.6 mm across, from z = 4.4 to 10.4, bore 8.4 mm", "Six slots in the wheel, 6.4 mm wide and evenly spaced. Each runs from the rim toward the axis and ends round, with the middle of the round end 24.6 mm from the axis", "Halfway between the slots, six hollows in the rim of the wheel. Each is part of a circle with a 19.4 mm radius around a place 50 mm from the axis of the wheel", "Dots on top of the wheel, 2.4 mm across and 0.8 mm deep, in the fields between the slots. A field has room for two rows of three. Seen from above, with the rim of the wheel up, the outer row is 26 mm from the axis and the inner one 21 mm, and the dots of a row are 4.5 mm apart. They fill the outer row first, each row from left to right", "Crank: a disk 38 mm across from z = 4.4 to 10.8, and on it an arm 10 mm wide with round ends from the axis to the pin, from z = 10.8 to 14.8. The pin is 6 mm across, hangs down from the arm to z = 4.8, and is 25 mm from the axis", "The disk of the crank lacks everything that is within 44 mm of the axis of the wheel when the pin points straight at it", "Hub of the crank, 14 mm across, from the arm up to z = 26. From z = 20 up it has two flat sides, 10 mm apart, that face along the arm and away from it. Bore from below, 8.4 mm across, up to z = 14, with a flat end", "Cover with the same outline as the base plate, from z = 16 to 19, with holes 3.4 mm across for the four screws, a hole 14.8 mm across for the hub, and a window from x = 68 to 79 and from y = -7 to 7"],
    placement: "Crank axis along z through x = y = 0, wheel axis through x = 50 and y = 0, underside of the base plate at z = 0. The plate reaches from x = -36 to 100 and has y = 0 in its middle. The pin of the crank points toward -x. Two of the slots point along y, and the field with one dot faces +x. Seen from above, the fields with more dots follow counterclockwise.",
    does: "One turn of the crank moves the wheel by one field, and the wheel cannot turn while the pin is away. The window then shows one whole field.",
    files: ["base", "crank", "wheel", "cover"], supports: { crank: "under the arm" },
    facts: [
      bodies(1, "base"), bodies(1, "crank"), bodies(1, "wheel"), bodies(1, "cover"), tunnels(0, "base"), tunnels(0, "crank"), tunnels(1, "wheel"), tunnels(6, "cover", "Four screws, the hub and the window."),
      bounds([-36, -50, 0], [100, 50, 16], "base"), bounds([-30, -19, 4.4], [19, 19, 26], "crank", 0.1), bounds([-36, -50, 16], [100, 50, 19], "cover"),
      volume(rounded(136, 100, 8) * 4 + disk(4) * (9.6 + 9) + 4 * (disk(4.5) * 12 - disk(1.45) * 10), "base"), volume(rounded(136, 100, 8) * 3 - 4 * disk(1.7) * 3 - disk(7.4) * 3 - 11 * 14 * 3, "cover"),
      volume(areaOf(inWheel, [-44, -44], [44, 44]) * 6 - 21 * disk(1.2) * 0.8, "wheel"),
      volume(areaOf((x, y) => hypot(x, y) < 19 && hypot(x, y) > 4.2 && hypot(x + 50, y) > 44, [-19, -19], [19, 19]) * 6.4 + (disk(5) + 250 - disk(4.2)) * 3.2 + (disk(5) + 250) * 0.8 + disk(3) * 6 + disk(7) * 5.2 + (disk(7) - 2 * cap(7, 5)) * 6, "crank"),
      section("wheel", "z", 7, areaOf(inWheel, [-44, -44], [44, 44]), 1, 1, "wheel"),
      holes("bore of the wheel", 8.4, "z", at([4.6, 7, 10.2], [[50, 0]]), "wheel"), points("slots", [0, 1, 2, 3, 4, 5].flatMap((i) => [onWheel(30 + 60 * i, 21.2, 0, 7), onWheel(30 + 60 * i, 32, 3.4, 7), onWheel(30 + 60 * i, 32, -3.4, 7), onWheel(30 + 60 * i, 25, 3.4, 7), onWheel(30 + 60 * i, 25, -3.4, 7)]), [0, 1, 2, 3, 4, 5].flatMap((i) => [onWheel(30 + 60 * i, 21.6, 0, 7), ...[25, 34, 43].flatMap((out) => [3, -3].map((left) => onWheel(30 + 60 * i, out, left, 7)))]), "The points lie 0.2 mm on either side of the edges.", "wheel"),
      points("hollows", [0, 1, 2, 3, 4, 5].flatMap((i) => [-30, -15, 0, 15, 30].map((a) => onWheel(60 * i, 50 - 19.6 * cos(a * RAD), 19.6 * sin(a * RAD), 7))), [0, 1, 2, 3, 4, 5].flatMap((i) => [-30, -15, 0, 15, 30].map((a) => onWheel(60 * i, 50 - 19.2 * cos(a * RAD), 19.2 * sin(a * RAD), 7))), "The points lie 0.2 mm on either side of the edges.", "wheel"),
      points("dots", [...dotted(10.2, false), ...dotted(9.45, true)], [...dotted(10.2, true), ...dotted(9.75, true)], "Every place of a field is open or closed near the surface, and each dot ends between 0.65 and 0.95 mm below it.", "wheel"), holes("edges of the dots", 2.4, "z", dotted(10, true), "wheel"),
      posts("posts", 8, "z", [[0, 0, 4.2], [0, 0, 13.4], [50, 0, 4.2], [50, 0, 12.8]], "base"), line("height of the crank post", [0, 0, -5], [0, 0, 20], [13.6], 0.05, "base", FLAT, 5), line("height of the wheel post", [50, 0, -5], [50, 0, 20], [13], 0.05, "base", FLAT, 5), line("base plate", [20, 30, -5], [20, 30, 20], [4], 0.05, "base", FLAT, 5),
      posts("pillars", 9, "z", at([4.2, 15.8], PILLARS), "base"), holes("screw holes of the pillars", 2.9, "z", at([6.2, 11, 15.8], PILLARS), "base"), ...PILLARS.map(([x, y]) => line(`screw hole depth at ${x}, ${y}`, [x, y, -5], [x, y, 20], [6], 0.05, "base", FLAT, 5)),
      holes("screw holes of the cover", 3.4, "z", at([16.2, 18.8], PILLARS), "cover"), holes("hole for the hub", 14.8, "z", at([16.2, 18.8], [[0, 0]]), "cover"), line("window along x", [-55, 6, 17.5], [120, 6, 17.5], [31.67, 8.66, 63.67, 11, 21], 0.15, "cover", "The line also crosses the round hole for the hub away from its middle, where flat pieces cost up to 0.06 mm on each side.", 19), line("window along y", [73.5, -55, 17.5], [73.5, 55, 17.5], [43, 14, 43], 0.05, "cover"),
      points("corners of the window", [[67.8, -7.2, 17.5], [79.2, 7.2, 17.5], [67.8, 7.2, 17.5], [79.2, -7.2, 17.5]], [[68.2, -6.8, 17.5], [78.8, 6.8, 17.5], [68.2, 6.8, 17.5], [78.8, -6.8, 17.5]], "The points lie 0.2 mm on either side of each corner.", "cover"),
      posts("pin", 6, "z", [[-25, 0, 5], [-25, 0, 10.6]], "crank"), line("length of the pin", [-25, 0, 0], [-25, 0, 20], [10], 0.05, "crank", FLAT, 4.8), holes("bore of the crank", 8.4, "z", at([4.6, 9, 13.8], [[0, 0]]), "crank"), line("end of the bore", [0, 0, 0], [0, 0, 30], [12], 0.05, "crank", FLAT, 14), posts("hub", 14, "z", [[0, 0, 15], [0, 0, 19.8]], "crank"),
      line("arm", [-15, -10, 13], [-15, 10, 13], [10], 0.05, "crank"), line("thickness of the arm", [-19.5, 0, 0], [-19.5, 0, 30], [4], 0.05, "crank", FLAT, 10.8), line("flat sides of the hub", [-10, 0, 23], [10, 0, 23], [10], 0.05, "crank"), line("hub across its flat sides", [0, -10, 23], [0, 10, 23], [14], 0.1, "crank"),
      points("disk of the crank", [...[-90, -60, -30, 0, 30, 60, 90].map((a): Vec => [18.8 * cos(a * RAD), 18.8 * sin(a * RAD), 7]), ...[-18, -9, 0, 9, 18].map((a): Vec => [-50 + 44.2 * cos(a * RAD), 44.2 * sin(a * RAD), 7])], [...[-90, -60, -30, 0, 30, 60, 90].map((a): Vec => [19.2 * cos(a * RAD), 19.2 * sin(a * RAD), 7]), ...[-18, -9, 0, 9, 18].map((a): Vec => [-50 + 43.8 * cos(a * RAD), 43.8 * sin(a * RAD), 7])], "The points lie 0.2 mm on either side of the round and of the hollow.", "crank"),
      gap("crank on its post", ["base", "crank"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part."), gap("wheel on its post", ["base", "wheel"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part."), gap("disk in a hollow", ["crank", "wheel"], [0.3, 0.45], "The drawn gap is 0.4 mm. Flat pieces may cost 0.05 mm on each part."),
      free("one turn of the crank", [["crank", "wheel"], ["base", "crank"], ["base", "wheel"], ["cover", "crank"], ["cover", "wheel"]], 0.08, 72, (t) => stepped(360 * t), "The wheel stands still for 240° of the turn, and moves by 60° while the pin is in a slot. The pin has 0.2 mm of room in the slot, less 0.05 mm for flat pieces on each part."),
      sunk("one turn after everything has dropped", [["wheel", ["base"]], ["crank", ["base", "wheel"]]], 24, (t) => stepped(360 * t)),
      ...([[180, "with the pin away"], [80, "just after its step"], [280, "just before its step"]] as const).map(([from, name]) => blocked(`wheel is held ${name}`, ["crank", "wheel"], 6, Object.fromEntries([5, -5].map((a) => [`${a}° alone`, (t: number) => ({ crank: turn(Z, from - 180), wheel: turn(Z, a * t, [50, 0, 0]) })])), "The disk has 0.4 mm of room in the hollow, which lets the wheel turn by about 1.5°.")),
      blocked("pin moves the wheel", ["crank", "wheel"], 6, { "15° alone": (t) => ({ ...stepped(180), crank: turn(Z, 180 + 15 * t) }) }, "The pin has 0.2 mm of room in its slot."),
      overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "base"), overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "wheel"), overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "cover"), starts("base"), starts("wheel"), starts("cover"),
    ],
  },
];
