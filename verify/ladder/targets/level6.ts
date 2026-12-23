import type { Pose, Target } from "../facts.ts";
import { areaOf, cap, disk, frustum, gearArea, hexagon, rounded, sum, toothAngle } from "../hand.ts";
import { FLAT, ROUND, at, blocked, bodies, bounds, free, gap, holes, line, overhang, points, posts, ridge, seam, section, starts, sunk, teeth, thread, tunnels, volume, wall } from "../say.ts";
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
/** Places `off` mm outside the middle of each side of a stroke */
const besideStroke = ([x, z, w, h]: readonly number[], off: number) => [[x - w - off, z], [x + w + off, z], [x, z - h - off], [x, z + h + off]] as const;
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

/**
 * The vase from the side: an arc of 80 mm around x = -50 that bulges, and above it one of 30 mm around x = 48 that bends the other
 * way. They touch where the line between both middles crosses them
 */
const BELLY = 80, NECK = 30, WALL = 3, NECK_UP = 35 + sqrt((BELLY + NECK) ** 2 - 98 ** 2), LEAN = Math.asin((NECK_UP - 35) / (BELLY + NECK));
const FOOT = Math.asin(-35 / BELLY), MOUTH = Math.asin((100 - NECK_UP) / NECK), JOIN = BELLY * (LEAN - FOOT);
/** The way along the side from the foot to the rim */
export const SIDE = JOIN + NECK * (LEAN + MOUTH);
/** How far a place on the side is from the axis, how high it is, how much it looks up there, and how it bends */
export function onSide(way: number): { r: number; z: number; up: number; bend: number } {
  if (way < JOIN) { const a = FOOT + way / BELLY; return { r: BELLY * cos(a) - 50, z: 35 + BELLY * sin(a), up: a, bend: 1 / BELLY }; }
  const a = LEAN - (way - JOIN) / NECK;
  return { r: 48 - NECK * cos(a), z: NECK_UP - NECK * sin(a), up: a, bend: -1 / NECK };
}
/** A place `depth` mm below the side, square to it */
export function underSide(degrees: number, way: number, depth: number): Vec {
  const { r, z, up } = onSide(way), out = r - depth * cos(up);
  return [out * cos(degrees * RAD), out * sin(degrees * RAD), z - depth * sin(up)];
}
/** The picture lies between these two places on the side */
export const PICTURE = [5, SIDE - 5] as const;
/** How deep the picture is at an angle and a place on the side */
export function pictureDepth(degrees: number, way: number): number {
  const [low, high] = PICTURE, share = (way - low) / (high - low), a = degrees * RAD;
  if (share <= 0 || share >= 1) return 0;
  return Math.min(1, (way - low) / 10, (high - way) / 10) * (1.2 + 0.7 * sin(4 * a - 4 * PI * share) + 0.4 * cos(a) * sin(PI * share));
}
/** How far the side is from the axis at a height, `depth` mm below the outside. Both arcs meet on the line between their middles */
const vaseRadius = (z: number, depth: number) => (z < 35 + (BELLY - depth) * sin(LEAN) ? sqrt((BELLY - depth) ** 2 - (z - 35) ** 2) - 50 : 48 - sqrt((NECK + depth) ** 2 - (z - NECK_UP) ** 2));
/** What the picture takes from the wall */
const TAKEN = sum(PICTURE[0], PICTURE[1], 400, (way) => {
  const { r, up, bend } = onSide(way);
  // a layer at a depth is as wide as its own circle, and as tall as its own arc
  return sum(0, 360, 360, (a) => { const d = pictureDepth(a, way); return RAD * (r * d - ((cos(up) + r * bend) * d ** 2) / 2 + (cos(up) * bend * d ** 3) / 3); });
});

/** How far the picture leaves the vase wide toward each side, by the angle of that side */
const REACH = Object.fromEntries([0, 90, 180, 270].map((side) => [side, Math.max(...Array.from({ length: 91 }, (_, i) => side - 45 + i).flatMap((a) => Array.from({ length: 200 }, (_, i) => { const [x, y] = underSide(a, 20 + i / 4, pictureDepth(a, 20 + i / 4)); return x * cos(side * RAD) + y * sin(side * RAD); })))]));

/** Angles and places on the side that are spread over the whole picture */
const SHADES = Array.from({ length: 24 }, (_, i) => 15 * i + 4).flatMap((a) => Array.from({ length: 17 }, (_, i): [number, number] => [a, PICTURE[0] + 3 + (i * (PICTURE[1] - PICTURE[0] - 6)) / 16]));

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

/** The middle of the spring's wire after a number of turns: how far from the axis, and how far above its first place */
export const onSpring = (turns: number): [out: number, up: number] => {
  const from = (t: number) => (4 * t * t) / 1.5;
  return [14 - 1.5 * turns, turns < 1.5 ? from(turns) : turns < 2.5 ? 6 + 8 * (turns - 1.5) : 20 - from(4 - turns)];
};
/** Where the middle of the wire starts, and between which heights the spring is left after its flat cuts */
export const SPRING = { start: 4.7, low: 4.1, high: 25.3 };
/** A place in the upright cut through the wire, away from its middle by `out` and `up` */
const inWire = (turns: number, out: number, up: number): Vec => { const [r, z] = onSpring(turns), a = 2 * PI * turns; return [(r + out) * cos(a), (r + out) * sin(a), SPRING.start + z + up]; };
const TURNS = Array.from({ length: 39 }, (_, i) => (i + 1) / 10);
const left = (p: Vec) => p[2] > SPRING.low + 0.15 && p[2] < SPRING.high - 0.15;
const SCREWS = [45, 135, 225, 315].map((a) => [22.75 * cos(a * RAD), 22.75 * sin(a * RAD)] as const);

/** The worm turns around the line along x through y = -34 and z = 16, and the wheel around z. How wide the thread is at a distance from its axis */
export const threadWidth = (r: number) => PI - 0.2 - 2 * (r - 10) * Math.tan(20 * RAD);
const BOLTS = [[-26, -51.5], [26, -51.5], [-26, 26], [26, 26]] as const;
/** Whether a place above the split of the box is in material. Below it, the box is the same mirrored, but for the bolts and the way out of the shaft */
const inBox = (x: number, y: number, z: number) => {
  const r = hypot(x, y), s = hypot(y + 34, z - 16), up = z < 16 ? 32 - z : z;
  const wheel = up < 29 && r < 27.5 && !(up > 22 && r > 11.1 && r < 14), worm = s < 13 && Math.abs(x) < 19, seat = s < 11.1 && Math.abs(x) > 21.9 && Math.abs(x) < 29.1, neck = s < 6.5 && Math.abs(x) < 22, out = s < 4.5 && x > 29;
  return !wheel && !worm && !seat && !neck && !out && !(z > 28 && r < 4.5) && !BOLTS.some(([a, b]) => hypot(x - a, y - b) < 2.2);
};
const boxVolume = (from: number, to: number) => sum(from, to, 32, (z) => rounded(64, 90, 6) - 64 * 90 + areaOf((x, y) => inBox(x, y - 13, z), [-32, -45], [32, 45], 0.5));
/** Places on a round around the axis of the worm, in one half of the box. `way` is 1 for the upper half */
const halfRound = (r: number, xs: number[], way: number): Vec[] => xs.flatMap((x) => [15, 45, 75, 90, 105, 135, 165].map((a): Vec => [x, -34 + r * cos(a * RAD), 16 + way * r * sin(a * RAD)]));
const inHalf = (name: string, file: string, r: number, xs: number[], way: number, few = false) => points(`${name} of the ${file} half`, halfRound(r + 0.2, xs, way).filter(([x, y]) => !few || y < -42 || hypot(x, y) > 28), halfRound(r - 0.2, xs, way), "The points lie 0.2 mm on either side of the round.", file);

/** How far an arc that is highest at z = 60 has dropped at a height, if it drops by `drop` at both ends of the grip */
const sagging = (z: number, drop: number) => { const r = (3600 + drop * drop) / (2 * drop), d = z - 60; return { by: r - sqrt(r * r - d * d), slope: d / sqrt(r * r - d * d) }; };
/** The surface of the grip at a height and an angle, counted from the front counterclockwise from above, and the way out of it */
export function onGrip(degrees: number, z: number): { at: Vec; out: Vec } {
  const five = sagging(z, 5), three = sagging(z, 3), a = 17 - five.by, b = 13 - three.by, c = 5 - five.by, x = a * sin(degrees * RAD), v = -b * cos(degrees * RAD);
  // the slope of (x / a)² + ((y - c) / b)²
  const way: Vec = [(2 * x) / a ** 2, (2 * v) / b ** 2, (2 * x * x * five.slope) / a ** 3 + (2 * v * five.slope) / b ** 2 + (2 * v * v * three.slope) / b ** 3], long = hypot(...way);
  return { at: [x, c + v, z], out: [way[0] / long, way[1] / long, way[2] / long] };
}
/** The place on the front, seen along y at x and z, that lies `depth` mm below the surface of the grip, square to it */
export function underGrip(x: number, z: number, depth: number): Vec {
  let degrees = 0, height = z, found = onGrip(degrees, height);
  for (let i = 0; i < 40; i++) {
    const { out } = found;
    height = z + depth * out[2];
    degrees = Math.asin(Math.max(-1, Math.min(1, (x + depth * out[0]) / (17 - sagging(height, 5).by)))) / RAD;
    found = onGrip(degrees, height);
  }
  return [x, found.at[1] - depth * found.out[1], z];
}
/** Whether a place seen from the front is in the outline of the pad, grown by `grown` mm on all sides */
const inPad = (x: number, z: number, grown = 0) => { const u = Math.abs(x) - 4, v = Math.abs(z - 60) - 34; return hypot(Math.max(u, 0), Math.max(v, 0)) <= 6 + grown || (u < 0 && v < 6 + grown) || (v < 0 && u < 6 + grown); };
/** Adds up over the outline of the pad, seen from the front */
const overPad = (grown: number, f: (x: number, z: number) => number) => { let total = 0; for (let x = -10.75; x < 11; x += 0.5) for (let z = 19.25; z < 101; z += 0.5) if (inPad(x, z, grown)) total += f(x, z) / 4; return total; };
const PAD = overPad(0, (x, z) => underGrip(x, z, 1.8)[1] - underGrip(x, z, 0)[1]) + overPad(1, (x, z) => underGrip(x, z, 3)[1] - underGrip(x, z, 1.8)[1]);
const gripAt = (degrees: number, z: number, depth: number): Vec => { const { at: [x, y, h], out } = onGrip(degrees, z); return [x - depth * out[0], y - depth * out[1], h - depth * out[2]]; };
/** Where the rounding of an end starts on the side, and the middle of its round there. The round touches the end 3 mm from there */
export function endOfGrip(degrees: number, top: boolean): { z: number; middle: Vec; out: Vec } {
  let z = top ? 117 : 3;
  for (let i = 0; i < 30; i++) z = (top ? 117 : 3) + 3 * onGrip(degrees, z).out[2];
  return { z, middle: gripAt(degrees, z, 3), out: onGrip(degrees, z).out };
}
const gripEnds = (depth: number): Vec[] => [false, true].flatMap((top) => [0, 45, 90, 135, 180, 225, 270, 315].flatMap((a) => { const { middle, out } = endOfGrip(a, top), way: Vec = [out[0], out[1], out[2] + (top ? 1 : -1)], long = hypot(...way); return [[middle[0] + ((3 - depth) * way[0]) / long, middle[1] + ((3 - depth) * way[1]) / long, middle[2] + ((3 - depth) * way[2]) / long] as Vec]; }));
const SEEN = [[0, 60], [0, 25], [0, 95], [-8.5, 40], [8.5, 40], [-8.5, 80], [8.5, 80], [-9.6, 60], [9.6, 60], [-6, 22.5], [6, 97.5]] as const;
const RIM = Array.from({ length: 4 }, (_, i) => [[10, 30 + 20 * i], [-10, 30 + 20 * i]] as const).flat().concat([[0, 20], [0, 100], ...[1, -1].flatMap((s) => [1, -1].map((t) => [s * (4 + 6 * sin(45 * RAD)), 60 + t * (34 + 6 * sin(45 * RAD))] as const))] as never);
/** Places beside the rim of the pad, `off` mm further out as seen from the front, at a depth */
const rim = (off: number, depth: number): Vec[] => RIM.map(([x, z]) => { const u = Math.sign(x) * Math.max(0, Math.abs(x) - 4), v = Math.sign(z - 60) * Math.max(0, Math.abs(z - 60) - 34), long = hypot(u, v); return underGrip(x + (off * u) / long, z + (off * v) / long, depth); });

/** The nearest place to one seen from above that a 6 mm ball in the sensor housing can stand at, and how far away it is */
const inHousing = (x: number, y: number) => {
  const u = Math.max(-33, Math.min(33, x)), v = Math.max(-18, Math.min(18, y)), far = hypot(x - u, y - v), share = far > 6 ? 6 / far : 1;
  return { x: u + (x - u) * share, y: v + (y - v) * share, far: Math.max(0, far - 6) };
};
/** How high the top of the sensor housing is, `grown` mm below its outside */
const domeAt = (x: number, y: number, grown: number) => { const q = inHousing(x, y), s = hypot(q.x, q.y); return q.far > 0 ? -110 + sqrt(144 ** 2 - s * s) + sqrt(Math.max(0, (6 - grown) ** 2 - q.far ** 2)) : -110 + sqrt((150 - grown) ** 2 - x * x - y * y); };
/** Adds up over the outline of the sensor housing, shrunk by some mm */
const overHousing = (grown: number, f: (x: number, y: number) => number) => { let total = 0; for (let x = -44.75; x < 45; x += 0.5) for (let y = -29.75; y < 30; y += 0.5) if (inHousing(x, y).far < 6 - grown) total += f(x, y) / 4; return total; };
/** Places on the rounded edge of the housing at an angle seen from above, a share of the way up it, `depth` mm below the outside */
const onRim = (depth: number): Vec[] => [[0, 90], [-20, 90], [33, 0], [33, 45], [-33, 135], [-33, 200], [-33, 270], [10, 270], [33, 310]].flatMap(([x, a]) => [0.25, 0.5, 0.75].map((share): Vec => {
  const out: Vec = [cos(a * RAD), sin(a * RAD), 0], q = [x + 6 * out[0], (Math.abs(out[1]) < 0.01 ? 0 : 18 * Math.sign(out[1])) + 6 * out[1]], up: Vec = [q[0] / 144, q[1] / 144, sqrt(1 - (q[0] ** 2 + q[1] ** 2) / 144 ** 2)];
  const whole = Math.acos(out[0] * up[0] + out[1] * up[1]), i = Math.sin(whole * (1 - share)) / Math.sin(whole), j = Math.sin(whole * share) / Math.sin(whole), r = 6 - depth;
  return [q[0] + r * (i * out[0] + j * up[0]), q[1] + r * (i * out[1] + j * up[1]), -110 + 144 * up[2] + r * (i * out[2] + j * up[2])];
}));
const DOME = [[0, 25], [20, 0], [-20, 10], [28, 20], [-35, 0], [-28, -22], [0, -20], [22, -20]] as const;
const STANDS = [[-32, -18], [-32, 18], [32, -18], [32, 18]] as const;
const VENTS = [-15, -10, -5, 0, 5, 10, 15];
const ventEnds = (r: number) => [1, -1].flatMap((i) => [1, -1].map((j) => [i * r * sin(45 * RAD), j * (13.75 + r * sin(45 * RAD))] as const));
/** The four round corners of a plate between two places */
const rounds = (name: string, file: string, [x0, y0]: readonly [number, number], [x1, y1]: readonly [number, number], r: number, heights: number[]) => {
  const off = (by: number) => heights.flatMap((z) => ([[x0, y0, 1, 1], [x1, y0, -1, 1], [x0, y1, 1, -1], [x1, y1, -1, -1]] as const).flatMap(([x, y, i, j]) => [20, 45, 70].map((a): Vec => [x + i * (r - (r - by) * cos(a * RAD)), y + j * (r - (r - by) * sin(a * RAD)), z])));
  return points(name, off(0.2), off(-0.2), "The points lie 0.2 mm on either side of each round.", file);
};
const TONGUES = [[-20, -1], [20, -1], [-20, 1], [20, 1]] as const;

export const level6: Target[] = [
  {
    id: "scale-ring", level: 6, title: "Ring with a scale on a bulging face",
    ask: "A ring for turning a dial by hand. Its outside bulges like a barrel, and a scale is cut into it: a mark every 10°, and a number at every third mark. Below the numbers, a band of upright grooves gives grip.",
    sizes: ["30 mm tall. The outside is 60 mm across at both ends and 66 mm halfway up, and follows one circular arc in between", "Bore 54 mm across, but only 50 mm from the underside up to z = 4", "36 marks, each 0.8 mm wide, from z = 20 to 25. Those at the numbers already begin at z = 18", "The numbers 0, 30, 60 and so on up to 330, each from z = 12 to 17 and centered below its mark by the full widths of its digits, also where one is a 1", "Digits as on a pocket calculator, made of straight strokes 0.8 mm wide with square ends. Each digit is 3 mm wide and 5 mm tall outside, and there is 1 mm between two. A 1 is the two strokes at the right of its 3 mm, and a 7 has three strokes. A 6 has a bar at the top and a 9 one at the bottom", "Marks and digits are 0.6 mm deep everywhere, measured square to the bulging surface, and their sides go straight in", "72 evenly spaced grooves for grip, from z = 3 to 9 on the surface. Each is a V with 90° between its sides and 0.8 mm deep, also measured square to the surface"],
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
      points("sides of the strokes", SCALE.flatMap(({ angle, across, strokes }) => strokes.flatMap((own) => besideStroke(own, 0.15).filter(([x, z]) => !strokes.some(([a, b, w, h]) => Math.abs(x - a) < w + 0.1 && Math.abs(z - b) < h + 0.1)).map(([x, z]) => onRing(angle, across + x, 12 + z, 0.3)))), SCALE.flatMap(({ angle, across, strokes }) => strokes.flatMap((own) => besideStroke(own, -0.15).map(([x, z]) => onRing(angle, across + x, 12 + z, 0.3)))),
        "The points lie 0.15 mm on either side of each long and each short side of the strokes, but where another stroke goes on. Flat pieces cost 0.05 mm."),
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
    does: "Each piece fits on a 256 mm bed and prints standing on one end, which then lies flat on it: the front piece on its end at 42°, the middle one on that at 74.05° and the rear one on that at 138°. The tongues leave room for glue, and rain finds no straight way through the joints.",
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
    sizes: ["The middle line of the pipe comes up along z to the origin, bends toward +x around the line x = 45, z = 0 with a radius of 45 mm, and ends at x = 45, z = 45", "Cut square to the middle line, the channel is an ellipse at every angle of the bend. At the start it is a circle 24 mm across. At the end it is 44 mm wide along y and 14 mm high. Width and height both change evenly with the angle", "In each such cut, the wall is 2.4 mm thick all around, measured square to the edge of the channel", "Round neck below the bend, from z = -22 to 0: bore 24 mm, outside 28.8 mm across", "Collar around the neck, 36 mm across, from z = -3 to 0", "Right-hand thread on the neck: 3 mm rise per turn, 4 turns between z = -20 and -6, 1.2 mm tall. The ridge has straight sides and is 2 mm wide at the neck and 0.8 mm at its crest. Each end may run out over the last sixth of a turn", "Flange from x = 45 to 49. Its outline is the oval end of the channel, grown by 14 mm all around. The channel goes straight through it", "Groove for a seal in the face of the flange, 1.6 mm deep. It follows the oval of the channel, from 3 mm to 5.4 mm outside its edge", "Four screw holes 4.4 mm across through the flange, their middles 9.6 mm outside the edge of the channel: one at the middle of each long and each short side"],
    placement: "Everything as the sizes say. The bend lies in the plane y = 0, the neck opens toward -z and the flange faces +x.",
    does: "Water flows through without a step. The seal lies in its groove all around, and the wall is never thinner than 2.4 mm.",
    files: ["part"], up: { part: [-1, 0, 0] }, supports: { part: "under the neck and the bend" },
    facts: [
      bodies(1), tunnels(5, "part", "The channel and four screw holes."), bounds([-18, -36, -22], [49, 36, 66], "part", 0.1),
      volume(sum(0, 90, 400, (bend) => 45 * RAD * grownBy(bend, 2.4)) + (disk(14.4) - disk(12)) * 22 + (disk(18) - disk(14.4)) * 3 + THREADS + 4 * (grownBy(90, 14) - 4 * disk(2.2)) - 1.6 * (grownBy(90, 5.4) - grownBy(90, 3)), "part", 0.015, "1.5% covers curves cut into flat pieces on both sides of a thin wall, thread ends that run out slowly, and what the flange and the collar share with the bend."),
      points("wall of the bend", ELBOW.flatMap((bend) => AROUND.flatMap((t) => [onElbow(bend, t, 0.2), onElbow(bend, t, 2.2)])), ELBOW.flatMap((bend) => [onElbow(bend, 0, -channel(bend)[0]), ...AROUND.flatMap((t) => [onElbow(bend, t, -0.2), ...(bend > 3 && bend < 87 ? [onElbow(bend, t, 2.6)] : [])])]), "The points lie 0.2 mm on either side of the inside and the outside, in 24 places around the pipe at seven angles. Flat pieces cost 0.05 mm."),
      holes("bore of the neck", 24, "z", at([-21.8, -11, -0.5], [[0, 0]])), { ...posts("neck", 28.8, "z", [[0, 0, -21.5], [0, 0, -13], [0, 0, -4]]), air: 15.75, why: "The ridge of the thread may start at any angle, so one circle lies just under it and the other just beyond its crest." }, posts("collar", 36, "z", [[0, 0, -1.5]]), ...[-16.5, 16.5].map((y) => line(`collar at y = ${y}`, [0, y, -25], [0, y, 5], [3], 0.05, "part", FLAT, 22)),
      ...ridge("part", { radius: 14.4, pitch: 3, turns: 4, tall: 1.2, foot: 2, crest: 0.8 }, -20, -6),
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
    sizes: ["Base plate 136 x 100 mm, 4 mm thick, corners with an 8 mm radius. The axes of crank and wheel are 50 mm apart. The post for the crank is 8 mm across and ends at z = 13.6, the one for the wheel is 8 mm across and ends at z = 13", "Four pillars 9 mm across from the plate up to z = 16, with screw holes 2.9 mm across and 10 mm deep from the top, with a flat end. Their middles are 7 mm from the edges beside them", "Wheel 86.6 mm across, from z = 4.4 to 10.4, bore 8.4 mm", "Six slots in the wheel, 6.4 mm wide and evenly spaced. Each runs from the rim toward the axis and ends round, with the middle of the round end 24.6 mm from the axis", "Halfway between the slots, six hollows in the rim of the wheel. Each is part of a circle with a 19.4 mm radius around a place 50 mm from the axis of the wheel", "Dots on top of the wheel, 2.4 mm across and 0.8 mm deep, in the fields between the slots. A field has room for two rows of three. Seen from above, with the rim of the wheel up, the outer row is 26 mm from the axis and the inner one 21 mm, and the dots of a row are 4.5 mm apart. They fill the outer row first, each row from left to right", "Crank: a disk 38 mm across from z = 4.4 to 10.8, and on it an arm 10 mm wide with round ends from the axis to the pin, from z = 10.8 to 14.8. The pin is 6 mm across, hangs down from the arm to z = 4.8, and is 25 mm from the axis", "The disk of the crank lacks everything that is within 44 mm of the axis of the wheel when the pin points straight at it", "Hub of the crank, 14 mm across, from the disk up to z = 26. From z = 20 up it has two flat sides, 10 mm apart, that face along the arm and away from it. Bore from below, 8.4 mm across, up to z = 14, with a flat end", "Cover with the same outline as the base plate, from z = 16 to 19, with holes 3.4 mm across for the four screws, a hole 14.8 mm across for the hub, and a window from x = 68 to 79 and from y = -7 to 7"],
    placement: "Crank axis along z through x = y = 0, wheel axis through x = 50 and y = 0, underside of the base plate at z = 0. The plate reaches from x = -36 to 100 and has y = 0 in its middle. The pin of the crank points toward -x. Two of the slots point along y, and the field with one dot faces +x. Seen from above, the fields with more dots follow counterclockwise.",
    does: "One turn of the crank moves the wheel by one field, and the wheel cannot turn while the pin is away. Just before the pin enters a slot and just after it leaves one, the disk has little hold, and the wheel can turn by about 3°. This is meant: the pin still meets the slot and pushes the wheel into place. The window then shows one whole field.",
    files: ["base", "crank", "wheel", "cover"], supports: { crank: "under the arm" },
    facts: [
      bodies(1, "base"), bodies(1, "crank"), bodies(1, "wheel"), bodies(1, "cover"), tunnels(0, "base"), tunnels(0, "crank"), tunnels(1, "wheel"), tunnels(6, "cover", "Four screws, the hub and the window."),
      bounds([-36, -50, 0], [100, 50, 16], "base"), bounds([-30, -19, 4.4], [19, 19, 26], "crank", 0.1), bounds([-36, -50, 16], [100, 50, 19], "cover"),
      volume(rounded(136, 100, 8) * 4 + disk(4) * (9.6 + 9) + 4 * (disk(4.5) * 12 - disk(1.45) * 10), "base"), volume(rounded(136, 100, 8) * 3 - 4 * disk(1.7) * 3 - disk(7.4) * 3 - 11 * 14 * 3, "cover"),
      volume(areaOf(inWheel, [-44, -44], [44, 44]) * 6 - 21 * disk(1.2) * 0.8, "wheel"),
      volume(areaOf((x, y) => hypot(x, y) < 19 && hypot(x, y) > 4.2 && hypot(x + 50, y) > 44, [-19, -19], [19, 19]) * 6.4 + (disk(5) + 250) * 4 - disk(4.2) * 3.2 + areaOf((x, y) => hypot(x, y) < 7 && !(x < 0 && Math.abs(y) < 5) && hypot(x, y) > 5, [-7, -7], [7, 7]) * 4 + disk(3) * 6 + disk(7) * 5.2 + (disk(7) - 2 * cap(7, 5)) * 6, "crank"),
      section("wheel", "z", 7, areaOf(inWheel, [-44, -44], [44, 44]), 1, 1, "wheel"),
      holes("bore of the wheel", 8.4, "z", at([4.6, 7, 10.2], [[50, 0]]), "wheel"), points("slots", [0, 1, 2, 3, 4, 5].flatMap((i) => [onWheel(30 + 60 * i, 21.2, 0, 7), onWheel(30 + 60 * i, 32, 3.4, 7), onWheel(30 + 60 * i, 32, -3.4, 7), onWheel(30 + 60 * i, 25, 3.4, 7), onWheel(30 + 60 * i, 25, -3.4, 7)]), [0, 1, 2, 3, 4, 5].flatMap((i) => [onWheel(30 + 60 * i, 21.6, 0, 7), ...[25, 34, 43].flatMap((out) => [3, -3].map((left) => onWheel(30 + 60 * i, out, left, 7)))]), "The points lie 0.2 mm on either side of the edges.", "wheel"),
      points("hollows", [0, 1, 2, 3, 4, 5].flatMap((i) => [-30, -15, 0, 15, 30].map((a) => onWheel(60 * i, 50 - 19.6 * cos(a * RAD), 19.6 * sin(a * RAD), 7))), [0, 1, 2, 3, 4, 5].flatMap((i) => [-30, -15, 0, 15, 30].map((a) => onWheel(60 * i, 50 - 19.2 * cos(a * RAD), 19.2 * sin(a * RAD), 7))), "The points lie 0.2 mm on either side of the edges.", "wheel"),
      points("dots", [...dotted(10.2, false), ...dotted(9.45, true)], [...dotted(10.2, true), ...dotted(9.75, true)], "Every place of a field is open or closed near the surface, and each dot ends between 0.65 and 0.95 mm below it.", "wheel"), holes("edges of the dots", 2.4, "z", dotted(10, true), "wheel"),
      rounds("corners of the base plate", "base", [-36, -50], [100, 50], 8, [2]), rounds("corners of the cover", "cover", [-36, -50], [100, 50], 8, [17.5]),
      posts("posts", 8, "z", [[0, 0, 4.2], [0, 0, 13.4], [50, 0, 4.2], [50, 0, 12.8]], "base"), line("height of the crank post", [0, 0, -5], [0, 0, 20], [13.6], 0.05, "base", FLAT, 5), line("height of the wheel post", [50, 0, -5], [50, 0, 20], [13], 0.05, "base", FLAT, 5), line("base plate", [20, 30, -5], [20, 30, 20], [4], 0.05, "base", FLAT, 5),
      posts("pillars", 9, "z", at([4.2, 15.8], PILLARS), "base"), holes("screw holes of the pillars", 2.9, "z", at([6.2, 11, 15.8], PILLARS), "base"), ...PILLARS.map(([x, y]) => line(`screw hole depth at ${x}, ${y}`, [x, y, -5], [x, y, 20], [6], 0.05, "base", FLAT, 5)),
      holes("screw holes of the cover", 3.4, "z", at([16.2, 18.8], PILLARS), "cover"), holes("hole for the hub", 14.8, "z", at([16.2, 18.8], [[0, 0]]), "cover"), line("window along x", [-55, 6, 17.5], [120, 6, 17.5], [31.67, 8.66, 63.67, 11, 21], 0.15, "cover", "The line also crosses the round hole for the hub away from its middle, where flat pieces cost up to 0.06 mm on each side.", 19), line("window along y", [73.5, -55, 17.5], [73.5, 55, 17.5], [43, 14, 43], 0.05, "cover"),
      points("corners of the window", [[67.8, -7.2, 17.5], [79.2, 7.2, 17.5], [67.8, 7.2, 17.5], [79.2, -7.2, 17.5]], [[68.2, -6.8, 17.5], [78.8, 6.8, 17.5], [68.2, 6.8, 17.5], [78.8, -6.8, 17.5]], "The points lie 0.2 mm on either side of each corner.", "cover"),
      posts("pin", 6, "z", [[-25, 0, 5], [-25, 0, 10.6]], "crank"), line("length of the pin", [-25, 0, 0], [-25, 0, 20], [10], 0.05, "crank", FLAT, 4.8), holes("bore of the crank", 8.4, "z", at([4.6, 9, 13.8], [[0, 0]]), "crank"), line("end of the bore", [0, 0, 0], [0, 0, 30], [12], 0.05, "crank", FLAT, 14), posts("hub", 14, "z", [[0, 0, 15], [0, 0, 19.8]], "crank"), points("lower end of the hub", [[0, 6.8, 11], [0, -6.8, 11], [6.8, 0, 11]], [[0, 7.2, 11], [0, -7.2, 11], [7.2, 0, 11]], "The points lie 0.2 mm on either side of the round, beside the arm.", "crank"),
      line("arm", [-15, -10, 13], [-15, 10, 13], [10], 0.05, "crank"), points("round end of the arm", [105, 135, 180, 225, 255].map((a): Vec => [-25 + 4.8 * cos(a * RAD), 4.8 * sin(a * RAD), 13]), [105, 135, 180, 225, 255].map((a): Vec => [-25 + 5.2 * cos(a * RAD), 5.2 * sin(a * RAD), 13]), "The points lie 0.2 mm on either side of the round.", "crank"), line("thickness of the arm", [-19.5, 0, 0], [-19.5, 0, 30], [4], 0.05, "crank", FLAT, 10.8), line("flat sides of the hub", [-10, 0, 23], [10, 0, 23], [10], 0.05, "crank"), line("hub across its flat sides", [0, -10, 23], [0, 10, 23], [14], 0.1, "crank"),
      points("disk of the crank", [...[-90, -60, -30, 0, 30, 60, 90].map((a): Vec => [18.8 * cos(a * RAD), 18.8 * sin(a * RAD), 7]), ...[-18, -9, 0, 9, 18].map((a): Vec => [-50 + 44.2 * cos(a * RAD), 44.2 * sin(a * RAD), 7])], [...[-90, -60, -30, 0, 30, 60, 90].map((a): Vec => [19.2 * cos(a * RAD), 19.2 * sin(a * RAD), 7]), ...[-18, -9, 0, 9, 18].map((a): Vec => [-50 + 43.8 * cos(a * RAD), 43.8 * sin(a * RAD), 7])], "The points lie 0.2 mm on either side of the round and of the hollow.", "crank"),
      gap("crank on its post", ["base", "crank"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part."), gap("wheel on its post", ["base", "wheel"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part."), gap("disk in a hollow", ["crank", "wheel"], [0.3, 0.45], "The drawn gap is 0.4 mm. Flat pieces may cost 0.05 mm on each part."),
      free("one turn of the crank", [["crank", "wheel"], ["base", "crank"], ["base", "wheel"], ["cover", "crank"], ["cover", "wheel"]], 0.08, 72, (t) => stepped(360 * t), "The wheel stands still for 240° of the turn, and moves by 60° while the pin is in a slot. The pin has 0.2 mm of room in the slot, less 0.05 mm for flat pieces on each part."),
      sunk("one turn after everything has dropped", [["wheel", ["base"]], ["crank", ["base", "wheel"]]], 24, (t) => stepped(360 * t)),
      ...([[180, "with the pin away"], [80, "just after its step"], [280, "just before its step"], [67, "as the pin leaves"], [293, "as the pin comes"]] as const).map(([from, name]) => blocked(`wheel is held ${name}`, ["crank", "wheel"], 6, Object.fromEntries([5, -5].map((a) => [`${a}° alone`, (t: number) => ({ crank: turn(Z, from - 180), wheel: turn(Z, a * t, [50, 0, 0]) })])), "The disk has 0.4 mm of room in the hollow, which lets the wheel turn by about 1.5°, and by about 3° where the pin is at the rim of the wheel.")),
      blocked("pin moves the wheel", ["crank", "wheel"], 6, { "15° alone": (t) => ({ ...stepped(180), crank: turn(Z, 180 + 15 * t) }) }, "The pin has 0.2 mm of room in its slot."),
      overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "base"), overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "wheel"), overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "cover"), starts("base"), starts("wheel"), starts("cover"),
    ],
  },
  {
    id: "spring-button", level: 6, title: "Push button with a printed spring",
    ask: "A large push button for a game controller at home. A cone-shaped spring, printed too, lifts the button up again. The spring starts and ends almost flat so that it stands well, and is steepest in the middle.",
    sizes: ["Base: round plate 54 mm across and 4 mm thick. On it stand a post in the middle, 10 mm across, up to z = 14, and a ring that keeps the spring in place, 31.2 mm across inside and 35 mm outside, up to z = 6", "Four screw holes 3.4 mm across through the base, with room below for heads 6.8 mm across: the holes widen at 45° to 6.8 mm at the underside", "Spring: the wire is 2 x 2 mm. Wherever an upright plane through the axis cuts it, the cut is an upright square", "Seen from above, the middle of the wire runs counterclockwise around the axis as it climbs, 4 turns in all. Its distance from the axis shrinks evenly with the angle, from 14 mm at the bottom to 8 mm at the top", "Climb of the wire, as the height that a whole turn would gain: it grows evenly with the angle from 0 to 8 mm in the first one and a half turns, stays at 8 mm for one turn, and goes evenly back to 0 in the last one and a half turns", "Both ends of the spring are cut flat: the lowest 0.4 mm and the highest 0.4 mm of the wire are taken off", "Button: a flange 36 mm across from z = 25.4 to 28.4, above it a stem 26 mm across up to z = 41.6 whose top edge is rounded with a 3 mm radius, and below the flange a round peg 13 mm across that reaches down to z = 22 into the spring", "Housing: a round block 54 mm across from z = 4 to 31.6, with a round room 37 mm across from below up to z = 28.6, and from there a hole 26.6 mm across through the top", "Four screw holes 2.9 mm across from below into the housing, 10 mm deep with a flat end, above the ones in the base. All eight holes are 22.75 mm from the axis, at 45° to x and y"],
    placement: "As built together, with the axis of all pieces along z through x = y = 0 and the underside of the base at z = 0. The spring reaches from z = 4.1 to 25.3, and the lower end of its wire lies at +x.",
    does: "The button goes down by 8 mm until it meets the post, and cannot come out of the housing.",
    files: ["base", "spring", "button", "housing"], up: { housing: [0, 0, -1] }, supports: { spring: "between its turns", button: "under the flange" },
    facts: [
      bodies(1, "base"), bodies(1, "spring"), bodies(1, "button"), bodies(1, "housing"), tunnels(4, "base"), tunnels(0, "spring"), tunnels(0, "button"), tunnels(1, "housing"),
      bounds([-27, -27, 0], [27, 27, 14], "base", 0.1), bounds([-14.25, -13.88, 4.1], [15, 14.63, 25.3], "spring", 0.1), bounds([-18, -18, 22], [18, 18, 41.6], "button", 0.1), bounds([-27, -27, 4], [27, 27, 31.6], "housing", 0.1),
      volume(disk(27) * 4 + disk(5) * 10 + (disk(17.5) - disk(15.6)) * 2 - 4 * (disk(1.7) * 2.3 + frustum(3.4, 1.7, 1.7)), "base"),
      volume(sum(0, 4, 8000, (t) => { const [r, z] = onSpring(t); return 2 * PI * r * 2 * (2 - Math.max(0, 0.4 - z) - Math.max(0, z - 19.6)); }), "spring"),
      volume(disk(6.5) * 3.4 + disk(18) * 3 + disk(13) * 10.2 + sum(0, 3, 400, (z) => disk(10 + sqrt(9 - z * z))), "button"), volume(disk(27) * 27.6 - disk(18.5) * 24.6 - disk(13.3) * 3 - 4 * disk(1.45) * 10, "housing"),
      points("wire of the spring", TURNS.flatMap((t) => ([[0, 0], [0.8, 0.8], [0.8, -0.8], [-0.8, 0.8], [-0.8, -0.8]] as const).map(([out, up]) => inWire(t, out, up)).filter(left)), TURNS.flatMap((t) => ([[1.2, 0], [-1.2, 0], [0, 1.2], [0, -1.2], [1.2, 0.8], [1.2, -0.8], [-1.2, 0.8], [-1.2, -0.8]] as const).map(([out, up]) => inWire(t, out, up)).filter(left)), "Every tenth of a turn, the points lie 0.2 mm on either side of the four sides of the square.", "spring"),
      points("ends of the wire", [inWire(0.005, 0, 0), inWire(3.995, 0, 0)], [inWire(-0.005, 0, 0), inWire(4.005, 0, 0)], "The points lie 0.4 mm and 0.25 mm on either side of each end, along the wire.", "spring"),
      posts("post", 10, "z", [[0, 0, 4.2], [0, 0, 13.8]], "base"), posts("ring", 35, "z", [[0, 0, 4.2], [0, 0, 5.8]], "base"), line("inside of the ring", [-30, 0, 5], [30, 0, 5], [1.9, 10.6, 10, 10.6, 1.9], 0.1, "base"), line("height of the ring", [16.5, 0, -5], [16.5, 0, 20], [6], 0.05, "base", FLAT, 5), line("base plate", [10, 0, -5], [10, 0, 20], [4], 0.05, "base", FLAT, 5),
      holes("screw holes of the base", 3.4, "z", at([1.9, 3.8], SCREWS), "base"), holes("room for screw heads", 5.8, "z", at([0.5], SCREWS), "base"), holes("wide end of the room for screw heads", 6.6, "z", at([0.1], SCREWS), "base"),
      posts("peg", 13, "z", [[0, 0, 22.2], [0, 0, 25.2]], "button"), posts("flange", 36, "z", [[0, 0, 25.6], [0, 0, 28.2]], "button"), posts("stem", 26, "z", [[0, 0, 28.6], [0, 0, 38.4]], "button"),
      line("flange under its rim", [15.5, 0, 10], [15.5, 0, 50], [3], 0.05, "button", FLAT, 15.4), points("rounded edge", [30, 60].flatMap((a) => [0, 90, 180, 270].map((b): Vec => [(10 + 2.8 * cos(a * RAD)) * cos(b * RAD), (10 + 2.8 * cos(a * RAD)) * sin(b * RAD), 38.6 + 2.8 * sin(a * RAD)])), [30, 60].flatMap((a) => [0, 90, 180, 270].map((b): Vec => [(10 + 3.2 * cos(a * RAD)) * cos(b * RAD), (10 + 3.2 * cos(a * RAD)) * sin(b * RAD), 38.6 + 3.2 * sin(a * RAD)])), "The points lie 0.2 mm on either side of the round.", "button"),
      holes("room in the housing", 37, "z", [[0, 0, 4.2], [0, 0, 28.4]], "housing"), holes("hole for the stem", 26.6, "z", [[0, 0, 28.8], [0, 0, 31.4]], "housing"), line("top of the housing", [16, 0, 0], [16, 0, 40], [3], 0.05, "housing", FLAT, 28.6),
      holes("screw holes of the housing", 2.9, "z", at([4.2, 9, 13.8], SCREWS), "housing"), ...SCREWS.map(([x, y], i) => line(`depth of screw hole ${i + 1}`, [x, y, 0], [x, y, 40], [17.6], 0.05, "housing", FLAT, 14)),
      gap("spring on the base", ["spring", "base"], [0.05, 0.15], "The drawn gap is 0.1 mm. Flat faces cost nothing."), gap("spring under the button", ["spring", "button"], [0.05, 0.15], "The drawn gap is 0.1 mm. Flat faces cost nothing."),
      free("button goes down", [["button", "housing"], ["button", "base"]], 0.08, 30, (t) => ({ button: shift(0, 0, -7.9 * t) }), "The button has 8 mm to the post. At 7.9 mm it still has 0.1 mm, and flat faces cost nothing."),
      blocked("post stops the button", ["button", "base"], 20, { "8.2 mm down": (t) => ({ button: shift(0, 0, -8.2 * t) }) }, "The peg meets the post after 8 mm."), blocked("button stays in", ["button", "housing"], 6, { "0.5 mm up": (t) => ({ button: shift(0, 0, 0.5 * t) }) }, "The flange has 0.2 mm of room under the top of the housing."),
      overhang(5, "The room for screw heads widens at 45°, and everything else rises straight up. 5 mm² covers slivers in the mesh.", "base"), overhang(5, "Upside down, everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "housing"), starts("base"), starts("housing"),
    ],
  },
  {
    id: "worm-box", level: 6, title: "Worm gearbox for a turntable",
    ask: "A small gearbox that turns a turntable slowly: a worm drives a wheel with 24 teeth. Both run in ball bearings that I have bought. The box comes apart through the middle, so that everything can be laid in, and four M4 screws hold it together.",
    sizes: ["Box 64 x 90 x 32 mm, upright edges with a 6 mm radius, split level at half its height", "Bearings: size 608, 22 mm across outside, 8 mm inside and 7 mm wide. Their seats are 22.2 mm across. The seats of the wheel's bearings are 7 mm deep and those of the worm's bearings 7.2 mm long", "The axes are 34 mm apart. The worm lies level in the split, and the wheel turns around an upright axis", "Worm: one right-hand thread that moves 6.283 mm per turn, 24 mm across outside and 15 mm across at its bottom, from x = -18 to 18, ends cut flat. A cut along its axis shows straight sides that lean by 20°, and the thread is 2.94 mm wide halfway between, at 20 mm across", "Shaft of the worm, in one piece with it: 11 mm across from the thread to x = -22 and 22, and 7.9 mm from there to x = -29 and 50. From x = 36 on, a flat 3 mm from its axis faces away from the wheel", "Wheel: involute teeth with module 2 and a pressure angle of 20° in its flat plane, 52 mm across outside and 43 mm at the bottom of the teeth, 10 mm wide from z = 11 to 21. Each tooth is 2.94 mm wide along the circle of 48 mm across. The teeth are right-handed and lean by 5.71° there, just as the thread climbs", "Shaft of the wheel, in one piece with it: 11 mm across from z = 10.2 to 21.8, and 7.9 mm from there down to z = 3.5 and up to z = 45. From z = 33 on, a flat 3 mm from its axis faces +y", "Room in the box for the wheel: 55 mm across, from z = 3 to 29. In it, a ring 28 mm across around each bearing of the wheel, as tall as the bearing", "Room for the worm: 26 mm across from x = -19 to 19, and 13 mm across from there to the bearings", "The worm's shaft leaves the box at +x, and the wheel's shaft at the top, both through holes 9 mm across. The other ends are closed", "Four screw holes 4.4 mm across straight through the box, 6 mm from the edges at the sides, and 6.5 mm from the front edge and 6 mm from the rear one. From below, six-sided pockets for M4 nuts, 7.2 mm between flat sides and 5.4 mm deep. From above, round room for the screw heads, 8 mm across and 5.4 mm deep. A screw of 25 mm below its head then reaches through the nut and ends inside the pocket"],
    placement: "As built together, with the wheel in the spaces of the thread. The wheel turns around z through x = y = 0, and the worm around the line along x through y = -34 and z = 16. The box stands on z = 0 and reaches from x = -32 to 32 and from y = -58 to 32.",
    does: "One turn of the worm moves the wheel by one tooth, and the wheel cannot turn the worm. Both turn without rubbing, with 0.2 mm of play along the axis beside each bearing.",
    files: ["bottom", "top", "worm", "wheel"], up: { top: [0, 0, -1] }, supports: { worm: "under the thread and the shaft", wheel: "under the teeth" },
    facts: [
      bodies(1, "bottom"), bodies(1, "top"), bodies(1, "worm"), bodies(1, "wheel"), tunnels(4, "bottom", "The four screw holes. The way of the worm's shaft is open toward the other half."), tunnels(5, "top", "The four screw holes and the way out of the wheel's shaft."), tunnels(0, "worm"), tunnels(0, "wheel"),
      bounds([-32, -58, 0], [32, 32, 16], "bottom"), bounds([-32, -58, 16], [32, 32, 32], "top"), bounds([-29, -46, 4], [50, -22, 28], "worm", 0.1), bounds([-26, -26, 3.5], [26, 26, 45], "wheel", 0.2, "No tooth has to point along x or y. The tip of the nearest one is then up to 0.1 mm short, and flat pieces may cost 0.05 mm."),
      volume(boxVolume(0, 16) - 4 * (hexagon(7.2) - disk(2.2)) * 5.4, "bottom"), volume(boxVolume(16, 32) - 4 * (disk(4) - disk(2.2)) * 5.4, "top"),
      volume(disk(7.5) * 36 + sum(7.5, 12, 400, (r) => 36 * r * threadWidth(r)) + disk(5.5) * 8 + disk(3.95) * 35 - cap(3.95, 3) * 14, "worm"), volume(gearArea(24, 2, 0.2) * 10 + disk(5.5) * 1.6 + disk(3.95) * 29.9 - cap(3.95, 3) * 12, "wheel"),
      ...[8.5, 10, 11.5].map((r) => thread("worm", r, 2 * PI, threadWidth(r), -18, 18, 35.8 - threadWidth(r), `worm at ${r} mm`, { axis: "x", at: [0, -34, 16] })), points("bottom of the thread", halfRound(7.3, [-17, -15.5, -14, -12.5, -11, 0, 11, 12.5, 14, 15.5, 17], 1), [], "The points lie 0.2 mm inside the core.", "worm"),
      posts("shaft of the worm", 7.9, "x", [[-28.8, -34, 16], [-22.2, -34, 16], [22.2, -34, 16], [35.8, -34, 16]], "worm"), posts("shoulders of the worm", 11, "x", [[-21.8, -34, 16], [-18.2, -34, 16], [18.2, -34, 16], [21.8, -34, 16]], "worm"), ...[36.2, 49.8].map((x) => line(`flat of the worm at x = ${x}`, [x, -50, 16], [x, -20, 16], [6.95], 0.1, "worm", ROUND, 13)),
      teeth("wheel", 24, 21.75, [22.75, 24, 25.5], (r) => toothAngle(24, 2, 0.2, r), [11.2, 16, 20.8], [0, 0.48 / 24 / RAD, 0.96 / 24 / RAD]),
      posts("shaft of the wheel", 7.9, "z", [[0, 0, 3.7], [0, 0, 10], [0, 0, 22], [0, 0, 32.8]], "wheel"), posts("shoulders of the wheel", 11, "z", [[0, 0, 10.4], [0, 0, 10.8], [0, 0, 21.2], [0, 0, 21.6]], "wheel"), ...[33.2, 44.8].map((z) => line(`flat of the wheel at z = ${z}`, [0, -20, z], [0, 20, z], [6.95], 0.1, "wheel", ROUND, 16.05)),
      ...(["bottom", "top"] as const).flatMap((file) => { const way = file === "top" ? 1 : -1, z = (h: number) => 16 + way * h; return [
        rounds(`upright edges of the ${file} half`, file, [-32, -58], [32, 32], 6, [z(1), z(15)]),
        inHalf("seats for the worm's bearings", file, 11.1, [-28.9, -22.1, 22.1, 28.9], way), inHalf("room for the worm", file, 13, [-18.8, -9, 0, 9, 18.8], way, true), inHalf("way of the worm's shaft", file, 4.5, [29.3, 31.8], way),
        points(`ways from the worm to its bearings in the ${file} half`, [...halfRound(6.7, [-21.7, -19.3, 19.3, 21.7], way), ...[-19.2, 19.2].map((x): Vec => [x, -34, z(10)])], [...halfRound(6.3, [-21.7, -19.3, 19.3, 21.7], way), ...[-18.8, 18.8].map((x): Vec => [x, -34, z(10)])], "The points lie 0.2 mm on either side of the round, and of the end of the room for the worm.", file),
        points(`length of the worm's seats in the ${file} half`, [-21.7, 21.7, -29.3, 29.3].map((x): Vec => [x, -34, z(9)]), [-22.1, 22.1, -28.9, 28.9].map((x): Vec => [x, -34, z(9)]), "The points lie 0.2 mm on either side of the ends.", file),
        holes(`seat for the wheel's bearing in the ${file} half`, 22.2, "z", [[0, 0, z(6.2)], [0, 0, z(12.8)]], file), points(`ring around the wheel's bearing in the ${file} half`, [0, 60, 120, 180, 240, 300].map((a): Vec => [13.8 * cos(a * RAD), 13.8 * sin(a * RAD), z(6.2)]), [0, 60, 120, 180, 240, 300].flatMap((a): Vec[] => [[14.2 * cos(a * RAD), 14.2 * sin(a * RAD), z(12.8)], [12.5 * cos(a * RAD), 12.5 * sin(a * RAD), z(5.8)]]), "The points lie 0.2 mm on either side of the ring and of its end.", file),
        points(`room for the wheel in the ${file} half`, [0, 30, 60, 90, 120, 150, 180].map((a): Vec => [27.7 * cos(a * RAD), 27.7 * sin(a * RAD), z(8)]), [0, 30, 60, 90, 120, 150, 180].map((a): Vec => [27.3 * cos(a * RAD), 27.3 * sin(a * RAD), z(8)]), "The points lie 0.2 mm on either side of the round.", file),
        line(`end of the wheel's room in the ${file} half`, [0, 20, -10], [0, 20, 42], [3], 0.05, file, FLAT, file === "top" ? 39 : 10), holes(`screw holes of the ${file} half`, 4.4, "z", at(file === "top" ? [16.2, 26.4] : [5.6, 15.8], BOLTS), file)];
      }),
      points("closed end of the box at -x", [[-30, -34, 15.8], [-31.8, -34, 15.8]], [], "The points lie on the axis of the worm, just below the split.", "bottom"), line("floor under the wheel's shaft", [0, 0, -5], [0, 0, 20], [3], 0.05, "bottom", FLAT, 5), holes("way of the wheel's shaft", 9, "z", [[0, 0, 29.2], [0, 0, 31.8]], "top"),
      holes("room for screw heads", 8, "z", at([26.8, 31.8], BOLTS), "top"), ...BOLTS.flatMap(([x, y], i) => [line(`depth of nut pocket ${i + 1}`, [x + 2.9, y, -5], [x + 2.9, y, 20], [10.6], 0.05, "bottom", FLAT, 10.4)]), points("nut pockets", BOLTS.flatMap(([x, y]) => [0, 60, 120, 180, 240, 300].map((a): Vec => [x + 4.36 * cos(a * RAD), y + 4.36 * sin(a * RAD), 1.7])), BOLTS.flatMap(([x, y]) => [0, 45, 90, 135, 180, 225, 270, 315].map((a): Vec => [x + 3.4 * cos(a * RAD), y + 3.4 * sin(a * RAD), 1.7])), "A pocket may point in any direction. The points lie 0.2 mm inside its flat sides and 0.2 mm outside its corners.", "bottom"),
      gap("teeth of worm and wheel", ["worm", "wheel"], [0.08, 0.25], "The slack of 0.4 mm along the circle leaves 0.19 mm on each side when the wheel stands in the middle. Flat pieces may cost 0.05 mm on each part."),
      free("one turn of the worm", [["worm", "wheel"], ["worm", "bottom"], ["worm", "top"], ["wheel", "bottom"], ["wheel", "top"]], 0.05, 36, (t) => ({ worm: turn([1, 0, 0], 360 * t, [0, -34, 16]), wheel: turn(Z, -15 * t) }), "One turn of the worm moves the wheel by one of its 24 teeth. The least gap is the one between the teeth."),
      blocked("wheel cannot turn alone", ["worm", "wheel"], 6, Object.fromEntries([2, -2].map((a) => [`${a}° alone`, (t: number) => ({ wheel: turn(Z, a * t) })])), "The slack lets the wheel turn by about 1°."),
      overhang(130, "Only the roofs of the four nut pockets hang over, 30 mm² each. A hole in the middle of each lets the printer bridge the rest.", "bottom"), overhang(150, "Upside down, only the roofs of the four rooms for screw heads hang over, 35 mm² each.", "top"),
    ],
  },
  {
    id: "tool-grip", level: 6, title: "File handle with a soft pad",
    ask: "A handle for a file, thicker in the middle and slightly bent, so that it fills the hand. The printer lays a soft material into the front of it, so the pad has to fit into the handle without any gap and must not peel off.",
    sizes: ["120 mm long. Every level cut through handle and pad together is an ellipse", "The ellipse is 24 mm along x and 20 mm along y at both ends, and 34 x 26 mm halfway up. Seen from the front and from the side, each half of the width follows one arc through these three sizes, measured from the middle of the ellipse", "The middle of the ellipse lies on an arc too: at y = 0 at both ends and at y = 5 halfway up. It never leaves x = 0", "Both ends are flat, and their edges are rounded with a 3 mm radius", "Seen straight from the front, the pad is a rounded rectangle, 20 mm wide, from z = 20 to 100, with corners of 6 mm radius. Its edges go straight back along y", "The pad is 3 mm thick, measured square to the surface everywhere. Its front is the surface of the handle", "The lower 1.2 mm of these 3 mm reach 1 mm further on all sides, seen from the front, so that the handle holds the pad", "Hole for the file from the lower end, 8 mm across and 70 mm deep with a flat end, straight up around x = 0 and y = 2"],
    placement: "Standing on its lower end at z = 0, front toward -y.",
    does: "Prints in two materials at once: the two pieces share their faces, with no gap and no overlap.",
    files: ["body", "pad"], supports: { pad: "none, because both pieces print together" },
    facts: [
      bodies(1, "body"), bodies(1, "pad"), tunnels(0, "body"), tunnels(0, "pad"),
      volume(sum(0, 120, 1200, (z) => PI * (17 - sagging(z, 5).by) * (13 - sagging(z, 3).by)) - 2 * (1 - PI / 4) * 9 * 65 - PAD - disk(4) * 70, "body", 0.01, "1% covers flat pieces and the rounding at the ends, which is worked out for a straight wall."), volume(PAD, "pad"),
      seam("pad in the body", ["pad", "body"], overPad(0, (x, z) => 1 / Math.abs(onGrip(Math.asin(x / (17 - sagging(z, 5).by)) / RAD, z).out[1])), "Only the front of the pad is open. Flat pieces may cost 0.05 mm on each part, and 4% covers the places that the checker happens to look at."),
      points("surface of the body", [10, 35, 60, 85, 110].flatMap((z) => [75, 105, 135, 165, 195, 225, 255, 285].map((a) => gripAt(a, z, 0.2))), [10, 35, 60, 85, 110].flatMap((z) => [75, 105, 135, 165, 195, 225, 255, 285].map((a) => gripAt(a, z, -0.2))), "The points lie 0.2 mm on either side of the surface.", "body"),
      points("front above and below the pad", [8, 15, 105, 112].flatMap((z) => [-40, 0, 40].map((a) => gripAt(a, z, 0.2))), [8, 15, 105, 112].flatMap((z) => [-40, 0, 40].map((a) => gripAt(a, z, -0.2))), "The points lie 0.2 mm on either side of the surface.", "body"),
      points("rounded ends", gripEnds(0.2), gripEnds(-0.2), "The points lie 0.2 mm on either side of the round, halfway along it.", "body"), line("length", [0, -4, -10], [0, -4, 130], [120], 0.05, "body"),
      points("pad", SEEN.flatMap(([x, z]) => [underGrip(x, z, 0.2), underGrip(x, z, 1.5), underGrip(x, z, 2.8)]), SEEN.flatMap(([x, z]) => [underGrip(x, z, -0.2), underGrip(x, z, 3.2)]), "The points lie 0.2 mm on either side of the front and of the back of the pad.", "pad"),
      points("edge of the pad", [...rim(-0.2, 0.3), ...rim(-0.2, 1.6)], [...rim(0.2, 0.3), ...rim(0.2, 1.6)], "The points lie 0.2 mm on either side of the edge, near its front and just above the wider part.", "pad"), points("wider part of the pad", [...rim(0.8, 2), ...rim(0.8, 2.8)], [...rim(0.8, 1.6), ...rim(1.2, 2.4), ...rim(0.8, 3.2)], "The points lie 0.2 mm on either side of each face of the part that reaches further.", "pad"),
      holes("hole for the file", 8, "z", [[0, 2, 0.3], [0, 2, 35], [0, 2, 69.7]], "body"), line("depth of the hole", [0, 3, -5], [0, 3, 130], [50], 0.05, "body", FLAT, 75),
    ],
  },
  {
    id: "sensor-housing", level: 6, title: "Housing with a domed top for an air sensor",
    ask: "A small housing with a gently domed top for an air sensor on a shelf. Air goes in through slots in the dome, the circuit board hangs on four posts inside, and a bottom plate clicks in with four springy tongues.",
    sizes: ["Housing 90 x 60 mm, upright edges with a 12 mm radius, open below. The top is part of a ball with a 150 mm radius and is 40 mm tall in the middle", "The edge between the walls and the dome is rounded with a 6 mm radius all around", "Walls, dome and rounded edge are 2 mm thick everywhere, measured square to the surface", "Seven slots 2.5 mm wide and 30 mm long in all, with round ends, straight up through the dome. They run along y, 5 mm apart from middle to middle, the middle one at x = 0", "Four round posts 7 mm across hang from the inside of the dome down to z = 6, where they end flat, at x = -32 and 32 and y = -18 and 18. Screw holes from below, 2.5 mm across and 10 mm deep with a flat end", "Four windows straight through the long walls, 8.6 mm wide, from z = 13.8 to 18, with their middles at x = -20 and 20", "Bottom plate with the outline of the housing, 2.4 mm thick, and on it a raised field 85.4 x 55.4 mm, 1.6 mm tall, corners with a 9.7 mm radius", "Four tongues stand along the edge of the plate, one behind each window: 8 mm wide and 1.4 mm thick, their outside flush with the raised field, up to z = 17.5", "A hook as wide as the tongue on the outside of each one, reaching out 1.5 mm. Its underside is flat at z = 14, its outside upright up to z = 15, and then slants straight back to the tongue at z = 17.5"],
    placement: "As closed, with the middle at x = y = 0 and the long side along x. The housing stands on z = 0, and the bottom plate lies 0.2 mm below it, from z = -2.6 to -0.2.",
    does: "The hooks hold the bottom plate in the windows until someone presses them in from outside. The tongues have room to bend by 1.4 mm.",
    files: ["housing", "plate"], supports: { housing: "under the dome" },
    facts: [
      bodies(1, "housing"), bodies(1, "plate"), tunnels(11, "housing", "Seven slots and four windows. The open underside is no way through on its own."), tunnels(0, "plate"),
      bounds([-45, -30, 0], [45, 30, 40], "housing", 0.1), bounds([-45, -30, -2.6], [45, 30, 17.5], "plate"),
      volume(overHousing(0, (x, y) => domeAt(x, y, 0)) - overHousing(2, (x, y) => domeAt(x, y, 2)) + 4 * (disk(3.5) * (domeAt(32, 18, 2) - 6) - disk(1.25) * 10) - 4 * 8.6 * 4.2 * 2 - VENTS.reduce((all, x) => all + (2.5 * 27.5 + disk(1.25)) * (domeAt(x, 7, 0) - domeAt(x, 7, 2)), 0), "housing"),
      volume(rounded(90, 60, 12) * 2.4 + rounded(85.4, 55.4, 9.7) * 1.6 + 4 * 8 * (16.1 * 1.4 + 1.5 + (1.5 * 2.5) / 2), "plate"),
      points("dome", DOME.flatMap(([x, y]): Vec[] => [[x, y, domeAt(x, y, 0.2)], [x, y, domeAt(x, y, 1.8)]]), DOME.flatMap(([x, y]): Vec[] => [[x, y, domeAt(x, y, -0.2)], [x, y, domeAt(x, y, 2.2)]]), "The points lie 0.2 mm on either side of the outside and of the inside.", "housing"),
      points("rounded edge", [...onRim(0.2), ...onRim(1.8)], [...onRim(-0.2), ...onRim(2.2)], "The points lie 0.2 mm on either side of the outside and of the inside.", "housing"),
      line("walls along x", [-50, 5, 10], [50, 5, 10], [2, 86, 2], 0.05, "housing"), line("walls along y", [0, -35, 10], [0, 35, 10], [2, 56, 2], 0.05, "housing"),
      points("upright edges", [1, -1].flatMap((i) => [1, -1].flatMap((j) => [2, 20].flatMap((z) => [10.2, 11.8].map((r): Vec => [i * (33 + r * sin(45 * RAD)), j * (18 + r * sin(45 * RAD)), z])))), [1, -1].flatMap((i) => [1, -1].flatMap((j) => [2, 20].flatMap((z) => [9.8, 12.2].map((r): Vec => [i * (33 + r * sin(45 * RAD)), j * (18 + r * sin(45 * RAD)), z])))), "The points lie 0.2 mm on either side of the outside and of the inside, halfway around each edge.", "housing"),
      points("slots", VENTS.flatMap((x) => [[1.45, 0], [-1.45, 0], [1.45, 13], [-1.45, -13], [0, 15.2], [0, -15.2]].map(([a, b]): Vec => [x + a, b, domeAt(x + a, b, 1)])), VENTS.flatMap((x) => [[1.05, 0], [-1.05, 0], [1.05, 13], [-1.05, -13], [0, 14.8], [0, -14.8]].flatMap(([a, b]) => [0.2, 1, 1.8].map((depth): Vec => [x + a, b, domeAt(x + a, b, depth)]))), "The points lie 0.2 mm on either side of the edges.", "housing"),
      points("round ends of the slots", VENTS.flatMap((x) => ventEnds(1.45).map(([a, b]): Vec => [x + a, b, domeAt(x + a, b, 1)])), VENTS.flatMap((x) => ventEnds(1.05).map(([a, b]): Vec => [x + a, b, domeAt(x + a, b, 1)])), "The points lie 0.2 mm on either side of the round, halfway to the straight sides.", "housing"),
      posts("posts", 7, "z", at([6.2, 20, 31], STANDS), "housing"), holes("screw holes", 2.5, "z", at([6.2, 11, 15.8], STANDS), "housing"),
      points("ends of the posts and of their holes", STANDS.flatMap(([x, y]): Vec[] => [[x + 2.4, y, 6.2], [x, y, 16.2]]), STANDS.flatMap(([x, y]): Vec[] => [[x + 2.4, y, 5.8], [x, y, 15.8]]), "The points lie 0.2 mm on either side of each flat end.", "housing"),
      ...[-1, 1].map((side) => line(`windows at y = ${29 * side}`, [-50, 29 * side, 16], [50, 29 * side, 16], [33 + sqrt(23) - 24.3, 8.6, 31.4, 8.6, 33 + sqrt(23) - 24.3], 0.15, "housing", "The line enters the rounded edges at a slant, where flat pieces cost up to 0.13 mm.")),
      points("lower and upper ends of the windows", TONGUES.flatMap(([x, side]) => [-4, 4].flatMap((a) => [13.6, 18.2].map((z): Vec => [x + a, 29 * side, z]))), TONGUES.flatMap(([x, side]) => [-4, 4].flatMap((a) => [28.2, 29.8].flatMap((y) => [14, 17.8].map((z): Vec => [x + a, y * side, z])))), "The points lie 0.2 mm on either side of each end.", "housing"),
      line("plate along z", [0, 0, -10], [0, 0, 10], [4], 0.05, "plate", FLAT, 7.4), rounds("corners of the bottom plate", "plate", [-45, -30], [45, 30], 12, [-1.4]), line("raised field along x", [-50, 0, 1], [50, 0, 1], [85.4], 0.05, "plate"), line("raised field along y", [0, -35, 1], [0, 35, 1], [55.4], 0.05, "plate"), line("edge of the plate", [44, 0, -10], [44, 0, 10], [2.4], 0.05, "plate", FLAT, 7.4),
      points("corners of the raised field", [1, -1].flatMap((i) => [1, -1].map((j): Vec => [i * (33 + 9.5 * sin(45 * RAD)), j * (18 + 9.5 * sin(45 * RAD)), 1])), [1, -1].flatMap((i) => [1, -1].map((j): Vec => [i * (33 + 9.9 * sin(45 * RAD)), j * (18 + 9.9 * sin(45 * RAD)), 1])), "The points lie 0.2 mm on either side of each round.", "plate"),
      ...[-20, 20].flatMap((x) => [line(`tongues at x = ${x}`, [x, -35, 8], [x, 35, 8], [1.4, 52.6, 1.4], 0.05, "plate"), line(`hooks at x = ${x}`, [x, -35, 14.5], [x, 35, 14.5], [2.9, 52.6, 2.9], 0.05, "plate"), line(`slant of the hooks at x = ${x}`, [x, -35, 16.25], [x, 35, 16.25], [2.15, 52.6, 2.15], 0.05, "plate")]),
      ...[-1, 1].flatMap((side) => [line(`width of the tongues at y = ${27 * side}`, [-50, 27 * side, 8], [50, 27 * side, 8], [8, 32, 8], 0.05, "plate"), line(`width of the hooks at y = ${28.5 * side}`, [-50, 28.5 * side, 14.5], [50, 28.5 * side, 14.5], [8, 32, 8], 0.05, "plate")]),
      ...TONGUES.flatMap(([x, side]) => [line(`height of the hook at ${x}, ${28.4 * side}`, [x, 28.4 * side, 5], [x, 28.4 * side, 25], [2.333], 0.05, "plate", FLAT, 9), line(`height of the tongue at ${x}, ${27 * side}`, [x, 27 * side, -10], [x, 27 * side, 25], [20.1], 0.05, "plate", FLAT, 7.4)]),
      gap("plate in the housing", ["housing", "plate"], [0.12, 0.25], "The drawn gap is 0.2 mm below the housing and under the hooks, and 0.3 mm beside them. Below 0.12 mm the parts stick, above 0.25 mm the plate rattles."),
      blocked("plate holds", ["housing", "plate"], 4, { "1 mm down": (t) => ({ plate: shift(0, 0, -t) }), "1 mm up": (t) => ({ plate: shift(0, 0, t) }), "1 mm along x": (t) => ({ plate: shift(t, 0, 0) }), "1 mm along y": (t) => ({ plate: shift(0, t, 0) }) }, "No gap in the request is wider than 0.3 mm, so 1 mm always meets the housing. The hooks reach 1.2 mm into the windows."),
      overhang(52, "The four hooks hang over by 1.5 x 8 mm each, 48 mm² together, which is short enough to print.", "plate"), starts("plate", [{ what: "patch", count: 4, height: [16.5, 16.7], length: 8.3 }], "Each hook starts with a flat ledge that the tongue holds along its whole width of 8 mm. It reaches out 1.5 mm, which is short enough to print."),
    ],
  },
  {
    id: "picture-vase", level: 6, title: "Vase with a picture in its wall",
    ask: "A vase for a small light. A picture goes all the way around it: the wall is thinner where the picture is bright, so that it shows when the light is on. The inside stays smooth.",
    sizes: ["100 mm tall. From the side, the outside follows two circular arcs that join without a corner. The lower one bulges with an 80 mm radius, and is widest, 60 mm across, at z = 35. The upper one bends the other way with a 30 mm radius, and is narrowest at 36 mm across", "The wall is 3 mm thick before the picture, measured square to the outside. The floor is flat and 3 mm thick, and the vase is open above", "The picture is cut into the outside. It starts 5 mm above the foot and ends 5 mm below the rim, measured along the side, and closes all the way around", "Its depth in mm, measured square to the outside, is 1.2 + 0.7 sin(4a - 4πu) + 0.4 cos(a) sin(πu). Here a is the angle around the axis, and u rises from 0 at the lower edge of the picture to 1 at its upper edge, evenly along the side", "Over the first and the last 10 mm along the side, the picture fades: its depth is multiplied by a share that grows evenly from 0 at the edge to 1"],
    placement: "Axis along z through x = y = 0, foot at z = 0. The angle a is 0 on the +x side and grows counterclockwise seen from above.",
    does: "No spot of the picture is thinner than 0.7 mm, so the wall is closed, and it prints without supports.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(0), bounds([-REACH[180], -REACH[270], 0], [REACH[0], REACH[90], 100], "part", 0.1),
      volume(sum(0, 100, 4000, (z) => disk(vaseRadius(z, 0))) - sum(3, 100, 4000, (z) => disk(vaseRadius(z, 3))) - TAKEN, "part", 0.01, "1% covers curves cut into flat pieces, and 0.02 mm of the depth. The picture takes a third of the wall."),
      points("picture", SHADES.map(([a, w]) => underSide(a, w, pictureDepth(a, w) + 0.2)), SHADES.map(([a, w]) => underSide(a, w, pictureDepth(a, w) - 0.2)), "The points lie 0.2 mm on either side of the bottom of the picture, square to the outside, at 24 angles and 17 heights."),
      points("inside of the wall", SHADES.map(([a, w]) => underSide(a, w, WALL - 0.2)), SHADES.map(([a, w]) => underSide(a, w, WALL + 0.2)), "The points lie 0.2 mm on either side of the smooth inside, 3 mm below the outside."),
      posts("foot", 2 * vaseRadius(2, 0), "z", [[0, 0, 2]]), posts("rim", 2 * vaseRadius(98, 0), "z", [[0, 0, 98]]),
      ...[0, 45, 90, 135].map((a) => { const w = BELLY * -FOOT, [front, back] = [a, a + 180].map((b) => WALL - pictureDepth(b, w)), way = (r: number): Vec => [r * cos(a * RAD), r * sin(a * RAD), 35]; return line(`through the belly at ${a}°`, way(-40), way(40), [back, 54, front], 0.1, "part", ROUND, 13 - back); }),
      line("floor", [2, 1, -5], [2, 1, 50], [3], 0.05, "part", FLAT, 5),
      wall(0.6, "Where the picture is deepest, 0.7 mm of the wall stay. Flat pieces cost up to 0.05 mm on each side."),
      overhang(20, "The side leans by up to 30°, and the picture adds 15° where it ends below the rim. A step of 0.1 mm at its edge has 14 mm²."), starts(),
    ],
  },
];
