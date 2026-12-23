import type { Pose, Target } from "../facts.ts";
import { areaOf, cap, disk, frustum, hexagon, rounded, sum } from "../hand.ts";
import { FLAT, ROUND, at, blocked, bodies, bounds, faces, free, gap, holes, line, overhang, pattern, points, posts, ridge, seam, section, starts, sunk, tunnels, volume, wall, type Place } from "../say.ts";
import { add, cross, dot, length, scale, shift, sub, then, turn, unit, type Vec } from "../vec.ts";

const { PI, acos, asin, atan2, abs, cos, hypot, max, min, sin, sqrt, tan } = Math;
const RAD = PI / 180;
const Z: Vec = [0, 0, 1];
type Flat = readonly [x: number, y: number];

// ---- the clamp that locks

/** The four joints as printed: the arm turns on A, the lever on D, and the link joins them at B and C */
export const JOINTS = { A: [0, 0], B: [0, 30], C: [48, 30], D: [66, 0] } as const satisfies Record<string, Flat>;
const { A, B, C, D } = JOINTS, LEVER = hypot(C[0] - D[0], C[1] - D[1]), LINK = C[0] - B[0], ARM = B[1];
/** Where the joints are once the lever has turned by an angle: the link keeps its length, so B lies on two circles */
const jointsAt = (degrees: number) => {
  const way = atan2(C[1] - D[1], C[0] - D[0]) + degrees * RAD, c: Flat = [D[0] + LEVER * cos(way), LEVER * sin(way)], far = hypot(...c);
  const up = atan2(c[1], c[0]) + acos((ARM ** 2 + far ** 2 - LINK ** 2) / (2 * ARM * far)), b: Flat = [ARM * cos(up), ARM * sin(up)];
  return { b, c, arm: up / RAD - 90, link: atan2(c[1] - b[1], c[0] - b[0]) / RAD };
};
export const clamped = (degrees: number): Pose => {
  const { b, arm, link } = jointsAt(degrees);
  return { arm: turn(Z, arm), lever: turn(Z, degrees, [D[0], D[1], 0]), link: then(turn(Z, link, [B[0], B[1], 0]), shift(b[0] - B[0], b[1] - B[1], 0)) };
};
/** The lever, the link and D lie in one line when D and B are as far apart as they get. The stop comes a little later */
export const DEAD = 180 - acos((D[0] ** 2 + (LEVER + LINK) ** 2 - ARM ** 2) / (2 * D[0] * (LEVER + LINK))) / RAD - atan2(C[1], C[0] - D[0]) / RAD;
/** The socket at C touches the top of the stop, which is at y = -4.2 */
export const STOP = 180 - asin((13 - 4.2) / LEVER) / RAD - atan2(C[1], C[0] - D[0]) / RAD;
/** Half the width of a pin at a height, and of its hole with the gap */
export const pinAt = (z: number) => 8 + 1.5 * (1 - abs(z - 4) / 4);
const from = (p: Flat, x: number, y: number) => hypot(x - p[0], y - p[1]);
const angle = (p: Flat, x: number, y: number) => (atan2(y - p[1], x - p[0]) / RAD + 360) % 360;
/** A straight bar from a place in a direction: how far along it and beside it a place is */
const inBar = (p: Flat, degrees: number, long: number, wide: number, x: number, y: number) => { const c = cos(degrees * RAD), s = sin(degrees * RAD), u = (x - p[0]) * c + (y - p[1]) * s, v = (y - p[1]) * c - (x - p[0]) * s; return u > 0 && u < long && abs(v) < wide / 2; };
const DOWN = atan2(D[1] - C[1], D[0] - C[0]) / RAD;
/** The openings of the sockets, counted counterclockwise from +x */
export const OPENINGS = { A: [220, 295], B: [288, 385], C: [87, 205], D: [200, 295] } as const;
const opened = (name: keyof typeof OPENINGS, x: number, y: number) => { const [low, high] = OPENINGS[name], a = angle(JOINTS[name], x, y); return from(JOINTS[name], x, y) < 13 && ((a > low && a < high) || a + 360 < high); };
const inClamp = {
  base: (x: number, y: number, z: number) => from(A, x, y) < pinAt(z) || from(D, x, y) < pinAt(z) || ([A, D] as const).some((p) => abs(x - p[0]) < 3 && y < 0 && y > -20) || (x > -50 && x < 80 && y > -30 && y < -18) || (x > -50 && x < -30 && y > -20 && y < -8) || (x > 28 && x < 36 && y > -20 && y < -4.2),
  link: (x: number, y: number, z: number) => from(B, x, y) < pinAt(z) || from(C, x, y) < pinAt(z) || (x > 0 && x < 48 && abs(y - 30) < 3),
  arm: (x: number, y: number, z: number) => (from(A, x, y) < 13 || from(B, x, y) < 13 || (abs(x) < 4 && y > 0 && y < 30) || inBar(A, 156, 50, 10, x, y)) && from(A, x, y) > pinAt(z) + 0.4 && from(B, x, y) > pinAt(z) + 0.4 && !opened("A", x, y) && !opened("B", x, y),
  lever: (x: number, y: number, z: number) => (from(C, x, y) < 13 || from(D, x, y) < 13 || inBar(C, DOWN, LEVER, 8, x, y) || inBar(D, 0, 60, 10, x, y)) && from(C, x, y) > pinAt(z) + 0.4 && from(D, x, y) > pinAt(z) + 0.4 && !opened("C", x, y) && !opened("D", x, y),
};
type ClampPart = keyof typeof inClamp;
const CLAMP_PARTS = Object.keys(inClamp) as ClampPart[];
const clampArea = (part: ClampPart, z: number) => areaOf((x, y) => inClamp[part](x, y, z), [-52, -32], [128, 46], 0.25);
/** Upper and lower half are alike, and the area is close to a parabola in between */
const clampVolume = (part: ClampPart) => (8 * (clampArea(part, 0) + 4 * clampArea(part, 2) + clampArea(part, 4))) / 6;
/** Places on a round around a joint, at three heights */
const aroundJoint = (name: keyof typeof JOINTS, angles: readonly number[], gap: number): Place[] => [0.6, 4, 7.4].flatMap((z) => angles.map((a): Place => { const [x, y] = JOINTS[name], r = pinAt(z) + gap, way: Vec = [cos(a * RAD), sin(a * RAD), 0]; return gap ? [[x + r * way[0], y + r * way[1], z], [-way[0], -way[1], 0]] : [[x + r * way[0], y + r * way[1], z], way]; }));
const outsideJoint = (name: keyof typeof JOINTS, angles: readonly number[]): Place[] => angles.map((a) => { const [x, y] = JOINTS[name], way: Vec = [cos(a * RAD), sin(a * RAD), 0]; return [[x + 13 * way[0], y + 13 * way[1], 4], way]; });
/** Both edges of an opening, halfway through the wall of the socket */
const edges = (name: keyof typeof OPENINGS): Place[] => OPENINGS[name].map((a, i) => { const [x, y] = JOINTS[name], way = i ? 1 : -1; return [[x + 11.5 * cos(a * RAD), y + 11.5 * sin(a * RAD), 4], [-way * -sin(a * RAD), -way * cos(a * RAD), 0]]; });

// ---- the blower

/** How far the wall of the spiral room is from the axis, at an angle from +x counterclockwise */
export const spiral = (degrees: number) => 33 + (12 * (((degrees % 360) + 360) % 360)) / 360;
/** The room that the wheel turns in and the straight way out of it, seen from above */
const inRoom = (x: number, y: number) => hypot(x, y) < spiral(atan2(y, x) / RAD) || (x > 23 && x < 45 && y > 0 && y < 60);
const ALONG_ROOM: Flat[] = [
  ...Array.from({ length: 361 }, (_, i): Flat => { const a = i, r = a === 360 ? 45 : spiral(a); return [r * cos(a * RAD), r * sin(a * RAD)]; }),
  ...Array.from({ length: 61 }, (_, i): Flat[] => [[23, i], [45, i]]).flat(),
];
/** The outline of the housing: the room and 2.4 mm around it, up to where the round pipe begins */
const inOutline = (x: number, y: number) => y < 50 && (inRoom(x, y) || ALONG_ROOM.some(([a, b]) => (x - a) ** 2 + (y - b) ** 2 < 2.4 ** 2));
export const EARS: Flat[] = [...[110, 200, 290].map((a): Flat => [(spiral(a) + 5) * cos(a * RAD), (spiral(a) + 5) * sin(a * RAD)]), [50, 40], [18, 44]];
const inEar = (x: number, y: number, r = 4) => EARS.some(([a, b]) => hypot(x - a, y - b) < r);
const ROOM = areaOf((x, y) => y < 50 && inRoom(x, y), [-46, -46], [46, 50], 0.2);
const OUTLINE = areaOf((x, y) => inOutline(x, y) || (inEar(x, y) && y < 50), [-50, -50], [56, 50], 0.5);
/** The floor and the walls of the closed pipe in a level cut */
const pipeCut = (z: number) => {
  const wide = (y: number, half: number) => { const r = corner(y, half), h = abs(z - 13.4) - (half - r); return h < 0 ? 2 * half : h < r ? 2 * (half - r + sqrt(r * r - h * h)) : 0; };
  return sum(50, 95, 900, (y) => wide(y, 13.4) - wide(y, 11));
};
/** How far the housing reaches */
const OUT = [0, 1].map((k) => [min(...ALONG_ROOM.map((p) => p[k] - 2.4), ...EARS.map((p) => p[k] - 4)), max(...EARS.map((p) => p[k] + 4))]);
const MOTOR = [45, 135, 225, 315].map((a): Flat => [12.5 * cos(a * RAD), 12.5 * sin(a * RAD)]);
/** The pipe turns from a square with sharp corners into a circle: the radius of its corners at y */
const corner = (y: number, half: number) => half * min(1, max(0, (y - 50) / 25));
/** Places on the pipe around x = 34 and z = 13.4, `half` being half its width: the middle of each side and of each corner, and both ends of each side */
const onPipe = (y: number, half: number, inward = false): Place[] => [0, 45, 90, 135, 180, 225, 270, 315].map((a) => {
  const c = cos(a * RAD), s = sin(a * RAD), r = corner(y, half), far = a % 90 ? half - r + r * sin(45 * RAD) : half, sign = inward ? -1 : 1;
  return [[34 + far * Math.sign(Math.round(c * 9)), y, 13.4 + far * Math.sign(Math.round(s * 9))], [sign * c, 0, sign * s]] as Place;
}).concat([0, 90, 180, 270].flatMap((a) => [-1, 1].map((end): Place => {
  const c = cos(a * RAD), s = sin(a * RAD), along = end * 0.9 * (half - corner(y, half)), sign = inward ? -1 : 1;
  return [[34 + half * c - along * s, y, 13.4 + half * s + along * c], [sign * c, 0, sign * s]];
})));
/** The middle of a blade: a circle of 20 mm around a place 24 mm from the axis, as far out as asked */
const onBlade = (blade: number, r: number, beside: number, z: number): Vec => {
  const turned = (40 * blade) * RAD, across = 20 + beside, k = acos((r * r + 24 ** 2 - across ** 2) / (2 * 24 * r));
  return [r * cos(turned + k), r * sin(turned + k), z];
};
const inBlade = (x: number, y: number) => { const r = hypot(x, y), a = atan2(y, x); return r > 12 && r < 30 && Array.from({ length: 9 }, (_, i) => a - 40 * i * RAD).some((b) => sin(b) > 0 && abs(hypot(r * cos(b) - 24, r * sin(b)) - 20) < 0.8); };
const BLADES = Array.from({ length: 9 }, (_, i) => i);
const BLADE_AREA = areaOf(inBlade, [-30, -30], [30, 30], 0.1);
/** The inlet widens on an arc of 10 mm that is upright at z = 24.4 */
const inlet = (z: number, off = 0) => 28 - sqrt((10 - off) ** 2 - (z - 24.4) ** 2);

// ---- the jar

/** The belly: an arc of 66.25 mm through 28, 38 and 28 mm from the axis at z = 0, 35 and 70 */
const BELLY = 66.25;
export const belly = (z: number, off = 0) => 38 - BELLY + sqrt((BELLY + off) ** 2 - (z - 35) ** 2);
/** A place of the drawing, `u` to the right of its middle and `v` above it, wrapped onto the belly and `h` mm above it */
export const onBelly = (u: number, v: number, h: number): Vec => { const up = v / BELLY, r = 38 - BELLY + (BELLY + h) * cos(up), a = u / 38; return [r * cos(a), r * sin(a), 35 + (BELLY + h) * sin(up)]; };
const inJar = (r: number, z: number) => r < belly(z, -3) && r < 19 + max(0, 66 - z);
/** The fish as drawn in fish.svg, in mm from the upper left corner of the drawing, with y down */
export const FISH: Flat[] = [[1, 8], [16, 6.5], [23, 3], [21, 8], [23, 13], [16, 9.5]];
/** The middle of an arc of 10 mm between two places. Its bulge lies above for the back and below for the belly of the fish */
const arcMiddle = ([x0, y0]: Flat, [x1, y1]: Flat, below: 1 | -1): Flat => { const mx = (x0 + x1) / 2, my = (y0 + y1) / 2, half = hypot(x1 - x0, y1 - y0) / 2, off = sqrt(100 - half * half) * below; return [mx - (off * (y1 - y0)) / (2 * half), my + (off * (x1 - x0)) / (2 * half)]; };
const BACK = arcMiddle(FISH[0], FISH[1], 1), UNDER = arcMiddle(FISH[0], FISH[5], -1), EYE: Flat = [5.5, 7];
const inFish = (x: number, y: number) => {
  let within = false;
  FISH.forEach(([a, b], i) => { const [c, d] = FISH[(i + 1) % FISH.length]; if (b > y !== d > y && x < a + ((y - b) * (c - a)) / (d - b)) within = !within; });
  const back = x > 1 && x < 16.2 && hypot(x - BACK[0], y - BACK[1]) < 10 && y < 8 - ((x - 1) * 1.5) / 15 + 1e-9, under = x > 1 && x < 16.2 && hypot(x - UNDER[0], y - UNDER[1]) < 10 && y > 8 + ((x - 1) * 1.5) / 15 - 1e-9;
  return (within || back || under) && hypot(x - EYE[0], y - EYE[1]) > 1.1;
};
export const FISH_AREA = areaOf(inFish, [0, 0], [24, 16], 0.04);
/** Places on the outline of the fish and the way out of it, in the drawing */
const FISH_EDGE: [Flat, Flat][] = [
  ...[3, 6, 9, 12, 14.5].flatMap((x): [Flat, Flat][] => ([[BACK, -1], [UNDER, 1]] as const).map(([[a, b], way]) => { const y = b + way * sqrt(100 - (x - a) ** 2); return [[x, y], [(x - a) / 10, (y - b) / 10]]; })),
  ...([[1, 2], [2, 3], [3, 4], [4, 5]] as const).flatMap(([i, j]): [Flat, Flat][] => { const [a, b] = FISH[i], [c, d] = FISH[j], long = hypot(c - a, d - b); return [0.3, 0.6].map((t) => [[a + t * (c - a), b + t * (d - b)], [(d - b) / long, -(c - a) / long]]); }),
  ...[0, 90, 180, 270].map((a): [Flat, Flat] => [[EYE[0] + 1.1 * cos(a * RAD), EYE[1] + 1.1 * sin(a * RAD)], [-cos(a * RAD), -sin(a * RAD)]]),
];
const fishPlaces = (h: number, by: number) => FISH_EDGE.map(([[x, y], [i, j]]) => onBelly(x + by * i - 12, 8 - y - by * j, h));
const FISH_INNER: Flat[] = [[3, 8], [4, 7.6], [8, 5.5], [8, 8], [8, 10.5], [12, 6], [12, 10], [16, 8], [19, 6], [19, 10], [22, 4.5], [22, 11.5]];
const FLUTES = Array.from({ length: 18 }, (_, i) => 20 * i);
/** The dome of the lid belongs to a ball of 35 mm around z = 69 */
const DOME = 69;
const inLid = (x: number, y: number) => { const r = hypot(x, y), near = (Math.round(atan2(y, x) / RAD / 20) * 20) * RAD; return r < 28 && hypot(x - 29.5 * cos(near), y - 29.5 * sin(near)) > 2.5; };
const THREAD = { pitch: 8, turns: 1, tall: 1.2, foot: 3.2, crest: 0.8 };
const threadVolume = (r: number, way: number) => 2 * 2 * PI * (r + way * 0.48) * 1.2 * 2;
/** Places on both ridges of a double thread at one radius, `off` mm above and below the middle of a ridge */
const threadPlaces = (r: number, start: number, off: number): Vec[] => [40, 100, 160, 220, 280, 320].flatMap((a) => [0, 180].flatMap((turned) => [-off, off].map((d): Vec => [r * cos((a + turned) * RAD), r * sin((a + turned) * RAD), start + (8 * a) / 360 + d])));
const polar = ([r, a, z]: readonly [number, number, number]): Vec => [r * cos(a * RAD), r * sin(a * RAD), z];

// ---- the holder for a tube

/** The round face of the machine part: its middle, the way out of it, a level direction in it and the one uphill */
export const TILTED = (() => { const n: Vec = [sin(25 * RAD) * cos(40 * RAD), sin(25 * RAD) * sin(40 * RAD), cos(25 * RAD)], u = unit(cross(Z, n)); return { middle: [10, 5, 42] as Vec, n, u, v: cross(n, u) }; })();
/** A place given by its distance from the axis of the face, an angle around it and a height above the face */
export const onFace = (r: number, degrees: number, up: number): Vec => add(TILTED.middle, add(scale(TILTED.n, up), add(scale(TILTED.u, r * cos(degrees * RAD)), scale(TILTED.v, r * sin(degrees * RAD)))));
export const FACE_HOLES = [110, 230, 350];
/** The middle of the tube, 38 mm above the face. The tube is level and runs along x */
export const TUBE = onFace(0, 0, 38);
const alongFace = (p: Vec) => { const d = sub(p, TILTED.middle), up = dot(d, TILTED.n); return { up, r: length(sub(d, scale(TILTED.n, up))), a: atan2(dot(d, TILTED.v), dot(d, TILTED.u)) / RAD }; };
const SCREWS: Flat[] = [[TUBE[0], TUBE[1] - 22], [TUBE[0], TUBE[1] + 22]];
/** Half of the hexagon's width, seen along z, with two sides facing along x */
const inHex = (x: number, y: number, across: number) => abs(x) < across / 2 && abs(x / 2) + (abs(y) * sqrt(3)) / 2 < across / 2;
const inSaddle = (p: Vec) => { const [x, y, z] = sub(p, TUBE); return (abs(x) < 15 && hypot(y, z) < 16) || (abs(x) < 7 && abs(y) < 28 && abs(z) < 8.5); };
const inTube = (p: Vec) => hypot(p[1] - TUBE[1], p[2] - TUBE[2]) < 11;
const inHolder = (p: Vec) => {
  const { up, r } = alongFace(p), [x, y, z] = sub(p, TUBE);
  if (inTube(p) || z > -0.5) return false;
  if (z > -8.5 && SCREWS.some(([a, b]) => hypot(p[0] - a, p[1] - b) < 2.2 || (z < -5.1 && inHex(p[0] - a, p[1] - b, 7.2)))) return false;
  if (inSaddle(p) || (up > 0 && up < 38 && r < 10)) return true;
  if (up < 0) return up > -4 && r < 5.9;
  if (up > 11 || r > 32 || (up > 6 && r > 15 - sqrt(25 - (11 - up) ** 2))) return false;
  return FACE_HOLES.every((a) => { const far = length(sub(p, onFace(26, a, up))); return far > 2.2 && (up < 3 || far > 4); });
};
const holderVolume = sum(4, 78, 111, (z) => areaOf((x, y) => inHolder([x, y, z]), [-24, -30], [45, 46], 0.75));
/** The way from the axis of the face to a place around it */
const outward = (degrees: number): Vec => add(scale(TILTED.u, cos(degrees * RAD)), scale(TILTED.v, sin(degrees * RAD)));
/** Places on a level of the foot, away from its screws */
const levelOfFoot = (radii: number[], up: number, way: number): Place[] => radii.flatMap((r) => [50, 170, 290].map((a): Place => [onFace(r, a, up), scale(TILTED.n, way)]));
/** A place around the tube */
const tubeAt = (x: number, r: number, degrees: number, way: number): Place => { const out: Vec = [0, cos(degrees * RAD), sin(degrees * RAD)]; return [add(TUBE, add([x, 0, 0], scale(out, r))), scale(out, way)]; };
const capVolume = areaOf((y, z) => hypot(y, z) < 16 && hypot(y, z) > 11, [-16, 0.5], [16, 16.5]) * 30 + areaOf((y, z) => hypot(y, z) >= 16 && z < 8.5, [-28, 0.5], [28, 8.5]) * 14 - 2 * disk(2.2) * 8;

// ---- the marble track

const BEND = 100, STRAIGHT = 150, LONG = STRAIGHT * 2 + (BEND * PI) / 2;
/** How far the channel leans toward the inside of the bend, by the way along the track */
export const leans = (s: number) => { const a = (s - STRAIGHT) / BEND / RAD; return 18 * max(0, min(1, a / 30, (90 - a) / 30)); };
/** The middle of the groove, `s` mm along the track as seen from above, and the level directions along the track and to its left */
export const onTrack = (s: number): { at: Vec; way: Vec; left: Vec } => {
  const a = max(0, min(PI / 2, (s - STRAIGHT) / BEND)), c = cos(a), d = sin(a), before = min(s, STRAIGHT), after = max(0, s - STRAIGHT - (BEND * PI) / 2);
  return { at: [before + BEND * d, BEND * (1 - c) + after, 60 - 0.06 * s], way: [c, d, 0], left: [-d, c, 0] };
};
/** A place in the upright cut across the track, `w` to the left of the groove's middle and `h` above it, before the channel leans */
export const inTrack = (s: number, w: number, h: number): Vec => { const { at, left } = onTrack(s), c = cos(leans(s) * RAD), d = sin(leans(s) * RAD); return add(at, add(scale(left, w * c + h * d), [0, 0, h * c - w * d])); };
/** The outline of the channel in that cut: 36 mm wide, from 12 mm below the middle of the groove to 4 mm above it. The groove is 18 mm wide */
const TRACK_EDGE = (s: number): Place[] => {
  const way = (w: number, h: number): Vec => sub(inTrack(s, w, h), inTrack(s, 0, 0)), place = (w: number, h: number, i: number, j: number): Place => [inTrack(s, w, h), way(i, j)];
  return [place(18, -4, 1, 0), place(-18, -4, -1, 0), place(-13, -12, 0, -1), place(13, -12, 0, -1), place(13.5, 4, 0, 1), place(-13.5, 4, 0, 1), place(9, 2, -1, 0), place(-9, 2, 1, 0), ...[-20, -55, -90, -125, -160].map((a) => place(9 * cos(a * RAD), 9 * sin(a * RAD), -cos(a * RAD), -sin(a * RAD)))];
};
const TRACK_AREA = 36 * 16 - disk(9) / 2 - 18 * 4;
/** The channel between two places along it. In the bend, what lies further inside has a shorter way */
const trackVolume = (from: number, to: number) => {
  // the area times how far its middle lies below the groove's middle
  const below = 36 * 16 * 4 - (2 * 9 ** 3) / 3 + 18 * 4 * 2;
  return sum(from, to, 2000, (s) => (s > STRAIGHT && s < LONG - STRAIGHT ? TRACK_AREA + (below * sin(leans(s) * RAD)) / BEND : TRACK_AREA));
};
/** Where each post stands, along the track. Its top ends in the floor of the channel */
export const POSTS = [40, 190, 267, 417];
const HALFWAY = LONG / 2;
/** How high the underside of the channel is over a place on the ground, near a place along the track */
const underside = (s: number, x: number, y: number) => {
  let along = s;
  for (let i = 0; i < 6; i++) { const { at, way } = onTrack(along), a = (along - STRAIGHT) / BEND; along += a > 0 && a < PI / 2 ? (atan2(x - STRAIGHT, BEND - y) - a) * BEND : (x - at[0]) * way[0] + (y - at[1]) * way[1]; }
  const { at, left } = onTrack(along), c = cos(leans(along) * RAD), d = sin(leans(along) * RAD), side = (x - at[0]) * left[0] + (y - at[1]) * left[1], w = (side + 12 * d) / c;
  return at[2] - 12 * c - w * d;
};
const postVolume = (s: number) => { const { at: [x, y] } = onTrack(s); let up = 0, n = 0; for (let i = -6.75; i < 7; i += 0.5) for (let j = -6.75; j < 7; j += 0.5) if (hypot(i, j) < 7) { up += underside(s, x + i, y + j) - 4; n++; } return disk(20) * 4 + (disk(7) * up) / n; };
/** The holes for the pins, square to the cut in the middle of the bend and beside the groove */
const pinHole = (side: 1 | -1, along: number): Vec => add(inTrack(HALFWAY, 13 * side, -4), scale(onTrack(HALFWAY).way, along));
/** Which side of the cut a place is on: the distance along the track from the cut */
export const CUT = onTrack(HALFWAY);
/** Places of the channel in the cut between the pieces, away from the holes */
const cutPlaces = (way: 1 | -1): Place[] => [[15.5, 2], [-15.5, 2], [0, -10.5], [8, -10.5], [-8, -10.5]].map(([w, h]): Place => [inTrack(HALFWAY, w, h), scale(CUT.way, way)]);

// ---- the case

/** The case is everything within some distance of a flat rectangle of 52 x 112 mm. The distance depends on the height */
const LEAN = 3 * RAD, ROUND_AT = 14 + 6 * tan(LEAN) - 6 / cos(LEAN);
export const caseOut = (z: number) => (z < 6 - 6 * sin(LEAN) ? ROUND_AT + sqrt(max(0, 36 - (6 - z) ** 2)) : 14 + z * tan(LEAN));
export const caseIn = (z: number) => (z < 6 - 3.6 * sin(LEAN) ? ROUND_AT + sqrt(max(0, 3.6 ** 2 - (6 - z) ** 2)) : 14 + z * tan(LEAN) - 2.4 / cos(LEAN));
const far = (x: number, y: number) => hypot(max(0, abs(x) - 26), max(0, abs(y) - 56));
export const BOSSES = [[-33, -63], [-33, 63], [33, -63], [33, 63]] as const;
/** How far the round edge of the back rises behind the middle of a post */
const BEHIND = 6 - sqrt(36 - (hypot(7, 7) - ROUND_AT) ** 2);
const inRib = (x: number, y: number) => abs(abs(y) - 20) < 1 || (abs(x) < 1 && abs(y) < 20);
const VENTS = [-12, -6, 0, 6, 12];
const inVent = (x: number, y: number, z: number) => abs(x) > 30 && z < 16 && VENTS.some((v) => abs(y - v) < 1.25);
/** A round of 2 mm along the foot of the ribs and bosses */
const inFoot = (x: number, y: number, z: number) => {
  const beside = min(abs(abs(y) - 20) - 1, abs(y) < 20 ? abs(x) - 1 : 99, ...BOSSES.map(([a, b]) => hypot(x - a, y - b) - 4));
  return z < 4.4 && beside < 2 && beside < 2 - sqrt(max(0, 4 - (4.4 - z) ** 2));
};
const inCase = (x: number, y: number, z: number) => {
  const off = far(x, y), boss = BOSSES.some(([a, b]) => hypot(x - a, y - b) < 4) && z < 30, drilled = z > 8 && BOSSES.some(([a, b]) => hypot(x - a, y - b) < 1.45);
  return off < caseOut(z) && !drilled && !inVent(x, y, z) && (z < 2.4 || off > caseIn(z) || boss || (z < 12 && inRib(x, y)) || inFoot(x, y, z));
};
const caseVolume = sum(0, 34, 68, (z) => 4 * areaOf((x, y) => inCase(x, y, z), [0, 0], [43, 73], 0.5));
const KEYS = [-16, 0, 16].flatMap((x) => [4, -10, -24, -38].map((y): Flat => [x, y]));
/** The outside of the lip under the lid, 0.25 mm inside the case */
const lipOut = (z: number) => caseIn(z) - 0.25;
/** The edge of the lid is a round of 2 mm, from upright at z = 35 to level at z = 37 */
const lidOut = (z: number) => caseOut(34) - (z > 35 ? 2 - sqrt(4 - (z - 35) ** 2) : 0);
const inLidOf = (x: number, y: number, z: number) => {
  const off = far(x, y), screw = min(...BOSSES.map(([a, b]) => hypot(x - a, y - b)));
  if (screw < 1.7 + max(0, z - 35.3)) return false;
  if (z < 34) return off < lipOut(z) && ((z > 31 && off > lipOut(z) - 1.6) || (z > 30.2 && screw < 4));
  const wider = max(0, z - 35.5);
  return off < lidOut(z) && !(abs(x) < 22 + wider && abs(y - 32) < 13 + wider) && !KEYS.some(([a, b]) => hypot(x - a, y - b) < 4.5);
};
const lidVolume = sum(30.2, 37, 34, (z) => 2 * areaOf((x, y) => inLidOf(x, y, z), [0, -73], [43, 73], 0.5));
/** Places all around a wall of the case, by a height, how far it is from the flat rectangle there and which way it faces */
const caseWall = (z: number, off: number, lean: number, inward = false): Place[] => [[0, -56, 270], [0, 56, 90], [-26, 38, 180], [26, 38, 0], [-26, -38, 180], [26, -38, 0], ...[20, 45, 70].flatMap((a) => [[26, 56, a], [-26, 56, 180 - a], [-26, -56, 180 + a], [26, -56, 360 - a]])].map(([x, y, a]): Place => {
  const c = cos(a * RAD), s = sin(a * RAD), way = inward ? -1 : 1;
  return [[x + off * c, y + off * s, z], [way * c * cos(lean), way * s * cos(lean), way * -sin(lean)]];
});
/** The lengths of walls, rooms and ribs along y at a height above the rounds */
const ribLine = (z: number) => { const thick = caseOut(z) - caseIn(z), room = 56 + caseIn(z) - 21; return [thick, room, 2, 38, 2, room, thick]; };
/** Places on a round of 2 mm, by the middle of the round and the ways to both faces that it joins */
const inCorner = (middle: Vec, one: Vec, other: Vec): Place => { const way = unit(add(one, other)); return [add(middle, scale(way, 2)), scale(way, -1)]; };
const ribFeet: Place[] = [...[23, 17, -17, -23].flatMap((y): Place[] => [12, -20].map((x) => inCorner([x, y, 4.4], [0, abs(y) > 20 ? -Math.sign(y) : Math.sign(y), 0], [0, 0, -1]))), ...[-1, 1].flatMap((i) => [-8, 8].map((y) => inCorner([3 * i, y, 4.4], [-i, 0, 0], [0, 0, -1])))];
const ribWalls: Place[] = [-1, 1].flatMap((i) => [23, 17, -17, -23].map((y) => inCorner([i * (40 + 8 * tan(LEAN) - 4.4 / cos(LEAN)), y, 8], [0, abs(y) > 20 ? -Math.sign(y) : Math.sign(y), 0], [i * cos(LEAN), 0, -sin(LEAN)])));
/** The rounds between posts and walls: a ball of 2 mm touches both, so its middle is 6 mm from the post and 2 mm inside the wall */
const bossWalls: Place[] = BOSSES.flatMap(([x, y]) => [12, 20, 27].flatMap((z) => {
  const i = Math.sign(x), j = Math.sign(y), far = hypot(7, 7), out = caseIn(z) - 2 / cos(LEAN), beside = Math.acos((out ** 2 + far ** 2 - 36) / (2 * out * far));
  return [45 * RAD - beside, 45 * RAD + beside].map((a): Place => {
    const [u, v] = [out * cos(a), out * sin(a)];
    return inCorner([i * (26 + u), j * (56 + v), z], unit([i * (7 - u), j * (7 - v), 0]), [i * cos(a) * cos(LEAN), j * sin(a) * cos(LEAN), -sin(LEAN)]);
  });
}));

// ---- the handle

const SPINE = 160, REACH = 45, HAND = SPINE * REACH * RAD;
/** Where the spine is, `s` mm along it from the front, and the way across it on the upper side */
export const onSpine = (s: number): { at: Vec; up: Vec } => { const a = s / SPINE; return { at: [SPINE * sin(a), 0, SPINE * cos(a) - SPINE], up: [sin(a), 0, cos(a)] }; };
/** Half the width of the skin, and how far it reaches above and below the spine. Behind the hand, all of it shrinks like the end of a ball */
export const handle = (s: number) => {
  const t = min(1, s / HAND), end = s > HAND ? sqrt(max(0, 1 - ((s - HAND) / 10) ** 2)) : 1;
  return { side: (11 + 3 * (2 * t - 1) ** 2) * end, over: 12 * end, under: (14 - 1.5 * cos(8 * PI * t)) * end };
};
/** A place around the skin at an angle from the side upward, and the way out of it. The slope along the spine is measured */
export function onHandle(s: number, degrees: number): Place {
  const spot = (s: number, a: number): Vec => { const { side, over, under } = handle(s), { at, up } = onSpine(s), h = sin(a); return add(at, add([0, side * cos(a), 0], scale(up, h * (h > 0 ? over : under)))); };
  const a = degrees * RAD, e = 1e-4, place = spot(s, a), along = sub(spot(s + e, a), spot(s - e, a)), around = sub(spot(s, a + e), spot(s, a - e)), out = unit(cross(around, along)), away = sub(place, onSpine(s).at);
  return [place, dot(out, away) > 0 ? out : scale(out, -1)];
}
/** A place given by its way along the spine, to the side and above the spine */
export const inHand = (s: number, y: number, up: number): Vec => { const spine = onSpine(s); return add(spine.at, add([0, y, 0], scale(spine.up, up))); };
const inHexBar = (y: number, up: number) => abs(up) < 7 && abs(up) / 2 + (abs(y) * sqrt(3)) / 2 < 7;
/** Adds up over cuts across the spine. What lies above it has a longer way */
const alongHand = (from: number, to: number, f: (y: number, up: number, s: number) => boolean) => sum(from, to, Math.ceil(to - from), (s) => { let total = 0; for (let y = -17.75; y < 18; y += 0.5) for (let up = -17.75; up < 18; up += 0.5) if (f(y, up, s)) total += (1 + up / SPINE) / 4; return total; });
const PINS = [8, 18];
const inSkin = (y: number, up: number, s: number) => { const { side, over, under } = handle(s); return (y / side) ** 2 + (up / (up > 0 ? over : under)) ** 2 < 1; };
const inGuard = (y: number, up: number) => (y / 17) ** 2 + (up / (up > 0 ? 15 : 15.5)) ** 2 < 1;
/** How far a place at z = 0 lies above the spine, which bends away below it */
const above = (x: number) => hypot(x, SPINE) - SPINE;
const skinWide = (x: number) => { const { side, over } = handle(atan2(x, SPINE) * SPINE); return 2 * side * sqrt(1 - (above(x) / over) ** 2); };
const barWide = (x: number) => (4 * (7 - above(x) / 2)) / sqrt(3);

const NEAR = "Flat pieces may cost 0.05 mm on each part.";
const HOLDS = "The gap is 0.4 mm to the side, and the slanted sides use it up after 1.1 mm.";
/** The way along the spine */
const alongSpine = (s: number): Vec => { const a = s / SPINE; return [cos(a), 0, -sin(a)]; };
const pinsIn = (wide: (x: number) => number) => disk(1.6) * (wide(PINS[0]) + wide(PINS[1]));
const SLOT = 2.2 * 8 * 28;
/** The middle of each side of the hexagon and two more places on it, moved out by some mm */
const hexPlaces = (s: number, grown: number): Vec[] => [30, 90, 150, 210, 270, 330].flatMap((a) => [-3, 0, 3].map((d) => { const c = cos(a * RAD), e = sin(a * RAD); return inHand(s, (7 + grown) * c - d * e, (7 + grown) * e + d * c); }));
const half = (side: number, over: number, under: number) => (PI * side * (over + under)) / 2;
const CORE_OPEN = (() => {
  const edge = sum(0, 2 * PI, 2000, (a) => hypot(17 * sin(a), (sin(a) > 0 ? 15 : 15.5) * cos(a))) * 4, front = half(17, 15, 15.5) - 17.6, back = half(17, 15, 15.5) - half(14, 12, 12.5);
  return edge + front + back + 2 * (2.2 + 8) * 28 + 17.6 - 4 * disk(1.6) + 2 * PI * 1.6 * (barWide(PINS[0]) + barWide(PINS[1]) - 4.4);
})();
export const level7: Target[] = [
  {
    id: "lock-clamp", level: 7, title: "Clamp that locks, printed in one go",
    ask: "A flat clamp that holds a thin stack of paper or a folded bag. It comes off the printer in one go with all four parts already joined. Swinging the lever closes the jaw, and then goes a little past the point where the lever and the link are in line, so that the clamp stays shut by itself.",
    sizes: [
      "8 mm thick everywhere, all flat on the bed. Four parts: a base, an arm with the jaw, a lever and a link between arm and lever",
      "Joints: the arm turns on the base at (0, 0), the link on the arm at (0, 30) and on the lever at (48, 30), and the lever on the base at (66, 0)",
      "Every joint is a round pin in a socket, side by side in the same plane. A pin is 16 mm across at its underside and top and 19 mm halfway up, with straight slanted sides, so that it cannot fall out. The hole of its socket is 0.8 mm wider at every height, and the socket is 26 mm across outside, with upright sides",
      "The base has the pins at (0, 0) and (66, 0), the link has the other two. A straight neck 6 mm wide joins each pin to its part: straight down from both pins of the base, and along the line between the two pins of the link",
      "The sockets are open for the necks. Between these directions, counted counterclockwise from +x, nothing of the socket is left within 13 mm of its middle: from 220° to 295° at (0, 0), from 288° over 0° to 25° at (0, 30), from 87° to 205° at (48, 30), and from 200° to 295° at (66, 0)",
      "Base: a bar from x = -50 to 80 and y = -30 to -18, which both necks run into, an anvil on it from x = -50 to -30 up to y = -8, and a stop from x = 28 to 36 up to y = -4.2",
      "Arm: a bar 8 mm wide between its sockets, and the jaw, a bar 10 mm wide from (0, 0) in the direction 156°, cut off square 50 mm from there",
      "Lever: a bar 8 mm wide between its sockets, and a handle 10 mm wide from (66, 0) along +x, cut off square at x = 126",
    ],
    placement: "Lying flat in its open position, as it prints, underside at z = 0. All sizes above are for this position.",
    does: "The lever turns counterclockwise by 44.5° until the lever's socket meets the stop. On the way it passes the point where lever and link are in line, and the jaw comes down on the anvil, with 3 mm between them.",
    files: ["part"], pieces: { base: { file: "part", at: [15, -24, 4] }, arm: { file: "part", at: [0, 15, 4] }, link: { file: "part", at: [24, 30, 4] }, lever: { file: "part", at: [100, 0, 4] } },
    facts: [
      bodies(4), bounds([-50, -30, 0], [126, 43, 8], "part", 0.1), ...CLAMP_PARTS.map((part) => volume(clampVolume(part), part)), tunnels(0, "base"), tunnels(0, "link"), tunnels(0, "arm", "Both sockets are open."), tunnels(0, "lever", "Both sockets are open."),
      ...[0.5, 4, 7.5].map((z) => section(`all parts at z = ${z}`, "z", z, CLAMP_PARTS.reduce((area, part) => area + clampArea(part, z), 0), 4, 0)),
      faces("pins of the base", [...aroundJoint("A", [-30, 0, 45, 90, 135, 180, 210], 0), ...aroundJoint("D", [-30, 0, 45, 90, 135, 180, 210], 0)]), faces("pins of the link", [...aroundJoint("B", [45, 90, 135, 180, 225, 270, 315], 0), ...aroundJoint("C", [225, 270, 315, 0, 45, 90, 135], 0)]),
      faces("holes of the sockets", [...aroundJoint("A", [-30, 0, 45, 90, 135, 180, 210], 0.4), ...aroundJoint("D", [-30, 0, 45, 90, 135, 180], 0.4), ...aroundJoint("B", [45, 90, 135, 180, 225, 270], 0.4), ...aroundJoint("C", [225, 270, 315, 0, 45, 80], 0.4)], "part", 0.15),
      faces("outside of the sockets", [...outsideJoint("A", [0, 45, 130, 210]), ...outsideJoint("B", [30, 90, 135, 180, 225]), ...outsideJoint("C", [0, 45, 80, 240, 270]), ...outsideJoint("D", [40, 90, 150, 180])]), faces("openings of the sockets", [...edges("A"), ...edges("B"), ...edges("C"), ...edges("D")], "part", 0.3),
      line("necks and bar of the base", [-60, -15, 4], [90, -15, 4], [20, 27, 6, 25, 8, 27, 6], 0.05, "part", FLAT, 10), faces("ends of the bar of the base", [[[-50, -24, 4], [-1, 0, 0]], [[80, -24, 4], [1, 0, 0]]]), line("neck of the link", [24, 20, 4], [24, 40, 4], [6]), line("bar of the arm", [-10, 15, 4], [10, 15, 4], [8]), line("handle", [110, -20, 4], [110, 10, 4], [10], 0.05, "part", FLAT, 15), line("anvil and bar", [-40, -40, 4], [-40, 0, 4], [22], 0.05, "part", FLAT, 10), line("stop", [32, -40, 4], [32, 10, 4], [25.8], 0.05, "part", FLAT, 10),
      line("jaw", [-36.54 - 10 * sin(24 * RAD), 16.27 - 10 * cos(24 * RAD), 4], [-36.54 + 10 * sin(24 * RAD), 16.27 + 10 * cos(24 * RAD), 4], [10]), faces("end of the jaw", [[[-50 * cos(24 * RAD), 50 * sin(24 * RAD), 4], [-cos(24 * RAD), sin(24 * RAD), 0]]]), line("bar of the lever", [57 - 10 * sin(-DOWN * RAD), 15 - 10 * cos(DOWN * RAD), 4], [57 + 10 * sin(-DOWN * RAD), 15 + 10 * cos(DOWN * RAD), 4], [8]),
      ...([["base", "arm"], ["base", "lever"], ["link", "arm"], ["link", "lever"]] as [string, string][]).map((pair) => gap(`joint of ${pair.join(" and ")}`, pair, [0.27, 0.39], `The drawn gap is 0.4 mm to the side, and 0.375 mm square to the slanted sides. ${NEAR}`)),
      free("closing", [["base", "arm"], ["base", "lever"], ["link", "arm"], ["link", "lever"], ["base", "link"], ["arm", "lever"]], 0.25, 40, (t) => clamped((STOP - 1) * t), "The joints keep 0.375 mm, less 0.05 mm for flat pieces on each part. The lever ends 1° before its stop."),
      blocked("stop holds the lever", ["lever", "base"], 20, { "past the stop": (t) => clamped(STOP - 1 + 2 * t) }, "The lever's socket meets the stop 44.5° from the open position, 4.7° after lever and link were in line."),
      blocked("closed jaw stays down", ["arm", "link"], 6, { "arm alone by 3°": (t) => { const pose = clamped(STOP - 0.2); return { ...pose, arm: then(pose.arm, turn(Z, -3 * t)) }; } }, "The link pushes the lever against its stop, so the arm would have to pass through the link."),
      ...([["arm", "base"], ["lever", "base"], ["link", "arm"], ["link", "lever"]] as [string, string][]).map(([a, b]) => blocked(`${a} cannot leave the ${b}`, [a, b], 6, { up: (t) => ({ [a]: shift(0, 0, 3 * t) }), down: (t) => ({ [a]: shift(0, 0, -3 * t) }) }, HOLDS)),
      blocked("link cannot slip out sideways", ["link", "lever"], 6, { "away from the arm": (t) => ({ link: shift(-4 * t, 0, 0) }) }, "The socket goes around the pin by 242°, more than half of it."),
      sunk("closing with loose joints", [["arm", ["base"]], ["lever", ["base"]], ["link", ["arm", "lever"]]], 12, (t) => clamped((STOP - 1) * t)),
      wall(3, "The sockets are 3.1 mm thick at their thinnest, less flat pieces."), overhang(5, "The sides lean by 21° at most. 5 mm² covers slivers in the mesh."), starts(),
    ],
  },
  {
    id: "blower", level: 7, title: "Blower with a spiral housing",
    ask: "A small blower that sucks solder fumes away. A motor turns a wheel with nine bent blades in a room that gets wider like a snail shell, and the air leaves through a pipe that starts square and ends round, for a hose.",
    sizes: [
      "Housing, seen from above: the wall of the room is 33 mm from the axis at +x, and its distance grows evenly with the angle, counterclockwise, to 45 mm after one whole turn. A straight way out runs along +y from there: from x = 23 to 45 and from y = 0 on",
      "The room is 22 mm high, from z = 2.4 to 24.4. Around it is a wall of 2.4 mm, measured square to the room, with outer corners that are round. The floor is 2.4 mm thick and has the outline of the walls. The housing is open at the top up to y = 50",
      "From y = 50 the way out is a closed pipe around x = 34 and z = 13.4, 22 mm wide inside and 26.8 mm outside. Its cut across y is a square at y = 50 and a circle from y = 75 to the end at y = 95. In between it is a square with round corners whose radius grows evenly, inside from 0 to 11 mm and outside from 0 to 13.4 mm",
      "Five round posts for screws, 8 mm across, from z = 0 to 24.4. Three stand 5 mm outside the room, measured away from the axis, at 110°, 200° and 290°, and two at (50, 40) and (18, 44). Each has a hole 2.9 mm across, 12 mm deep from the top with a flat end. What would reach into the room is left out",
      "Floor: a hole 10 mm across in the middle and four of 3.2 mm for the motor, 12.5 mm from the axis at 45° to x and y",
      "Cover: a plate from z = 24.4 to 26.8 with the outline of the housing and its posts, but only up to y = 49.8, with screw holes 3.4 mm across",
      "Inlet in the cover: 36 mm across at its narrowest, at z = 24.4. From there it widens up to z = 31 along an arc with a 10 mm radius that starts upright. The lip around it is 2 mm thick, measured square to the arc, and ends flat at z = 31",
      "Wheel: a disk 60 mm across from z = 3.4 to 5.4, a hub 14 mm across up to z = 20, and a hole 5 mm across through both with one flat side, 2 mm from the axis",
      "Nine blades, 1.6 mm thick, from the disk up to z = 22.4, evenly spaced. The middle of each lies on a circle with a 20 mm radius around a place 24 mm from the axis, and goes from 12 to 30 mm from the axis, where the blade is cut off along circles around the axis",
    ],
    placement: "As built together, with the axis of the wheel along z through x = y = 0 and the underside of the housing at z = 0. The circle of the first blade has its middle on +x, and the blade lies on the side of +y. The flat side of the hole in the wheel faces +x.",
    does: "The wheel turns freely in the housing with the cover on.",
    files: ["housing", "cover", "wheel"], supports: { housing: "under the round end of the pipe" },
    facts: [
      bodies(1, "housing"), bodies(1, "cover"), bodies(1, "wheel"), tunnels(6, "housing", "The middle, four motor screws and the pipe."), tunnels(6, "cover", "The inlet and five screws."), tunnels(1, "wheel"),
      volume(OUTLINE * 24.4 - ROOM * 22 - 5 * disk(1.45) * 12 - (disk(5) + 4 * disk(1.6)) * 2.4 + sum(50, 75, 200, (y) => rounded(26.8, 26.8, corner(y, 13.4)) - rounded(22, 22, corner(y, 11))) + (disk(13.4) - disk(11)) * 20, "housing"),
      volume((OUTLINE - 26.8 * 0.2 - 5 * disk(1.7)) * 2.4 - sum(24.4, 26.8, 50, (z) => disk(inlet(z))) + sum(26.8, 31, 100, (z) => disk(inlet(z, 2)) - disk(inlet(z))), "cover"),
      volume(disk(30) * 2 + disk(7) * 14.6 - (disk(2.5) - cap(2.5, 2)) * 16.6 + BLADE_AREA * 17, "wheel"),
      section("housing", "z", 8, OUTLINE - ROOM + pipeCut(8), undefined, undefined, "housing"), section("wheel", "z", 21, BLADE_AREA, 9, 0, "wheel"), section("floor", "z", 1.2, OUTLINE - disk(5) - 4 * disk(1.6) + pipeCut(1.2), undefined, 5, "housing"),
      faces("spiral wall", [60, 90, 130, 170, 210, 250, 300, 345].map((a): Place => [[spiral(a) * cos(a * RAD), spiral(a) * sin(a * RAD), 13], [-cos(a * RAD), -sin(a * RAD), 0]]), "housing"), faces("outside of the spiral wall", [80, 150, 180, 240, 270, 330, 350].map((a): Place => [[(spiral(a) + 2.4) * cos(a * RAD), (spiral(a) + 2.4) * sin(a * RAD), 13], [cos(a * RAD), sin(a * RAD), 0]]), "housing"),
      line("way out", [17, 34, 13], [70, 34, 13], [2.4, 22, 2.4], 0.05, "housing", FLAT, 3.6), points("tongue between room and way out", [[21.8, 27.5, 13], [22.5, 32, 13]], [[23.4, 27, 13], [20.6, 26, 13]], "The points lie in the wedge between the spiral and the way out, and beside it.", "housing"), line("floor", [10, 25, -5], [10, 25, 40], [2.4], 0.05, "housing", FLAT, 5), line("height of the walls", [46.2, 20, -5], [46.2, 20, 40], [24.4], 0.05, "housing", FLAT, 5),
      ...[50.5, 55, 62.5, 70, 74, 85, 94].flatMap((y) => [...(y > 52 ? [faces(`pipe outside at y = ${y}`, onPipe(y, 13.4), "housing")] : []), faces(`pipe inside at y = ${y}`, onPipe(y, 11, true), "housing")]), line("ends of the pipe", [34, 40, 25.6], [34, 110, 25.6], [45], 0.05, "housing", FLAT, 10),
      ...([["housing", 5], ["cover", 25.6]] as const).map(([file, z]) => faces(`posts for screws of the ${file}`, EARS.map(([x, y]): Place => { const a = x === 50 ? 0 : x === 18 ? PI : atan2(y, x); return [[x + 4 * cos(a), y + 4 * sin(a), z], [cos(a), sin(a), 0]]; }), file)), holes("screw holes of the housing", 2.9, "z", at([12.6, 18, 24.2], EARS), "housing"), ...EARS.map(([x, y], i) => line(`end of screw hole ${i + 1}`, [x, y, -5], [x, y, 40], [12.4], 0.05, "housing", FLAT, 5)),
      holes("hole for the motor", 10, "z", at([0.2, 2.2], [[0, 0]]), "housing"), holes("screw holes for the motor", 3.2, "z", at([0.2, 2.2], MOTOR), "housing"),
      bounds([OUT[0][0], OUT[1][0], 0], [OUT[0][1], 95, 26.8], "housing", 0.1),
      line("cover", [10, 30, 10], [10, 30, 40], [2.4], 0.05, "cover", FLAT, 14.4), faces("end of the cover", [[[34, 49.8, 25.6], [0, 1, 0]]], "cover", 0.1), holes("screw holes of the cover", 3.4, "z", at([24.6, 26.6], EARS), "cover"),
      faces("inlet", [24.6, 26, 28, 30, 30.8].flatMap((z) => [0, 90, 180, 270, 45].map((a): Place => { const s = (z - 24.4) / 10, c = sqrt(1 - s * s); return [[inlet(z) * cos(a * RAD), inlet(z) * sin(a * RAD), z], [-c * cos(a * RAD), -c * sin(a * RAD), s]]; })), "cover"), faces("outside of the lip", [28, 29.5, 30.6].flatMap((z) => [0, 90, 180, 270].map((a): Place => { const s = (z - 24.4) / 8, c = sqrt(1 - s * s); return [[inlet(z, 2) * cos(a * RAD), inlet(z, 2) * sin(a * RAD), z], [c * cos(a * RAD), c * sin(a * RAD), -s]]; })), "cover"), line("height of the lip", [22, 0, 10], [22, 0, 40], [2.4, 24.4 + sqrt(64 - 36) - 26.8, 31 - 24.4 - sqrt(64 - 36)], 0.1, "cover", "The line meets the plate, then the outside of the lip 6 mm from the middle of its arc, and leaves at its flat top.", 14.4),
      posts("disk of the wheel", 60, "z", at([3.6, 5.2], [[0, 0]]), "wheel"), posts("hub", 14, "z", at([5.6, 13, 19.8], [[0, 0]]), "wheel"), line("height of the hub", [4, 0, 0], [4, 0, 40], [16.6], 0.05, "wheel", FLAT, 3.4), line("flat side of the hole", [-11, 0, 12], [11, 0, 12], [4.5, 4.5, 5], 0.1, "wheel", "The flat side leaves 5 mm of the hub on +x and the round one 4.5 mm on -x, with 4.5 mm between them. The blades begin beyond the line.", 4), line("round side of the hole", [0, -11, 12], [0, 11, 12], [4.5, 5, 4.5], 0.1, "wheel"),
      points("blades", BLADES.flatMap((i) => [13, 18, 24, 29].flatMap((r) => [onBlade(i, r, 0.6, 14), onBlade(i, r, -0.6, 14)])).concat(BLADES.map((i) => onBlade(i, 24, 0, 22.2))), BLADES.flatMap((i) => [13, 18, 24, 29].flatMap((r) => [onBlade(i, r, 1, 14), onBlade(i, r, -1, 14)])).concat(BLADES.flatMap((i) => [onBlade(i, 24, 0, 22.6), onBlade(i, 30.2, 0, 14), onBlade(i, 11.8, 0, 14)])), "The points lie 0.2 mm on either side of both faces of each blade, and of its top and ends.", "wheel"),
      gap("wheel under the cover", ["wheel", "cover"], [1.9, 2.1], `The blades end 2 mm below the cover. ${NEAR}`), gap("wheel over the floor", ["wheel", "housing"], [0.95, 1.05], "Flat faces cost nothing."),
      free("one turn of the wheel", [["wheel", "housing"], ["wheel", "cover"]], 0.9, 36, (t) => ({ wheel: turn(Z, 360 * t) }), "The wheel has 1 mm to the floor, and more on all other sides."),
      overhang(5, "Everything rises straight up from the bed. 5 mm² covers slivers in the mesh.", "wheel"), overhang(120, "The outside of the lip leans by 50° to 56° over its last 0.5 mm, which is 113 mm². Everything else leans less.", "cover"), starts("wheel"), starts("cover"),
    ],
  },
  {
    id: "fish-jar", level: 7, title: "Jar with a fish and a quick screw lid",
    ask: "A jar for fish food, with a round belly like a vase. The drawing in fish.svg goes on the belly, raised. The lid screws on with a double thread, so that one turn takes it off, and has a knob on a domed top.",
    sizes: [
      "Outside of the jar: 28 mm from the axis at z = 0 and at z = 70, 38 mm at z = 35, on one circular arc. At z = 70 a flat shoulder goes in to a neck 44 mm across, which ends flat at z = 88",
      "The inside follows the belly 3 mm below it, measured square to it, from a flat floor at z = 4. Under the neck it narrows at 45° to 38 mm across at z = 66 and stays so up to the rim",
      "The fish is raised by 1 mm, measured square to the belly, and its sides go straight out. The drawing is 24 x 16 mm, and its middle lies on the belly at z = 35 on +x. Distances to its left and right are measured along the widest circle of the belly, and distances up and down along the arc of the belly. The fish reads the right way around from outside",
      "Thread of the neck: two equal right-hand ridges on opposite sides, each climbing 8 mm per turn. Each makes one whole turn. A ridge is 3.2 mm wide at its foot and 0.8 mm at its crest, 1.2 mm tall, with straight sides. The first one starts at +x with its middle at z = 75.6. The ends may run out",
      "Lid: 56 mm across from z = 70.4 to z = 90. Above that, its top belongs to a ball with a 35 mm radius around z = 69. The knob is a ball 14 mm across around z = 108",
      "18 grooves in the side of the lid, from its underside to z = 86. Each is part of a circle with a 2.5 mm radius around a place 29.5 mm from the axis, the first one on +x",
      "Inside of the lid: 47 mm across. Its ceiling belongs to a ball with a 31 mm radius around z = 69",
      "Thread of the lid: two ridges of the same shape, pointing inward from the 47 mm bore, one whole turn each. The first one starts at +x with its middle at z = 73.6",
    ],
    given: [{ file: "fish.svg", what: "the drawing of the fish, in mm" }],
    placement: "Closed, with the axis along z through x = y = 0 and the underside of the jar at z = 0.",
    does: "The lid turns counterclockwise and rises by 8 mm per turn. After one turn and 15° more it lifts straight off. Before that it does not come off by pulling.",
    files: ["jar", "lid"], supports: { lid: "inside, under its ceiling" },
    facts: [
      bodies(1, "jar"), bodies(1, "lid"), tunnels(0, "jar"), tunnels(0, "lid"),
      volume(sum(0, 70, 2000, (z) => disk(belly(z))) + disk(22) * 18 - sum(4, 88, 4000, (z) => disk(z > 70 ? 19 : min(belly(z, -3), 19 + max(0, 66 - z)))) + threadVolume(22, 1) + FISH_AREA * (1 + 1 / (2 * BELLY)) * (1 + 0.5 / 38), "jar", 0.007, "0.7% covers curves cut into flat pieces. The fish is 0.2% and has facts of its own, and the thread is 1.7%."),
      volume(areaOf(inLid, [-28, -28], [28, 28], 0.1) * 15.6 + disk(28) * 4 + sum(90, 115, 2000, (z) => disk(sqrt(max(0, 35 ** 2 - (z - DOME) ** 2, 49 - (z - 108) ** 2)))) - sum(70.4, 100, 2000, (z) => disk(min(23.5, sqrt(31 ** 2 - (z - DOME) ** 2)))) + threadVolume(23.5, -1), "lid"),
      ...[2, 20, 50, 68].map((z) => posts(`belly at z = ${z}`, 2 * belly(z), "z", [[0, 0, z]], "jar")), ...[5, 20, 35, 50, 60].map((z) => holes(`inside at z = ${z}`, 2 * min(belly(z, -3), 19 + max(0, 66 - z)), "z", [[0, 0, z]], "jar")), holes("bore of the neck", 38, "z", at([66.5, 87.8], [[0, 0]]), "jar"), posts("neck", 44, "z", at([70.6, 72, 87], [[0, 0]]), "jar"),
      line("floor", [0, 0, -5], [0, 0, 100], [4], 0.05, "jar", FLAT, 5), line("shoulder and rim", [25, 0, 110], [25, 0, 50], [10], 0.1, "jar", "The line meets the shoulder at z = 70 and leaves where the inside narrows, at z = 60.", 40), line("rim", [20.5, 0, 100], [20.5, 0, -10], [88 - 64.5, 60.5, 4], 0.1, "jar", "The line leaves the neck where the inside narrows, at z = 64.5.", 12),
      points("fish stands out", FISH_INNER.map(([x, y]) => onBelly(x - 12, 8 - y, 0.85)), [...FISH_INNER.map(([x, y]) => onBelly(x - 12, 8 - y, 1.15)), onBelly(EYE[0] - 12, 8 - EYE[1], 0.15), ...([[2, 2], [2, 14], [12, 2], [12, 14], [22.8, 8], [19, 3], [19, 13]] as const).map(([x, y]) => onBelly(x - 12, 8 - y, 0.2))], "The points lie 0.15 mm above and below the face of the fish, and just above the belly beside it and in its eye.", "jar"),
      points("edge of the fish", fishPlaces(0.6, -0.2), fishPlaces(0.6, 0.2), "The points lie 0.2 mm on either side of the outline, halfway up.", "jar"),
      ...ridge("jar", { radius: 22, ...THREAD }, 74, 85.2), ...ridge("lid", { radius: 23.5, ...THREAD, tall: -1.2 }, 72, 83.2),
      points("both ridges of the jar", threadPlaces(22.6, 75.6, 0.8), threadPlaces(22.6, 75.6, 1.2), "Halfway up, a ridge is 2 mm wide. The points lie 0.2 mm on either side of its flanks, on both ridges.", "jar"), points("both ridges of the lid", threadPlaces(22.9, 73.6, 0.8), threadPlaces(22.9, 73.6, 1.2), "Halfway up, a ridge is 2 mm wide. The points lie 0.2 mm on either side of its flanks, on both ridges.", "lid"),
      bounds([-28, -28, 70.4], [28, 28, 115], "lid", 0.1), holes("bore of the lid", 47, "z", at([70.6, 71.5, 86, 88], [[0, 0]]), "lid"), line("top of the lid", [0, 0, 60], [0, 0, 130], [15], 0.1, "lid", ROUND, 40), line("dome", [15, 0, 60], [15, 0, 130], [sqrt(35 ** 2 - 225) - sqrt(31 ** 2 - 225)], 0.1, "lid", ROUND, 9 + sqrt(31 ** 2 - 225)),
      points("knob", [[6.8, 0, 108], [0, -6.8, 108], [0, 0, 114.8], [4.8, 0, 112.8]], [[7.2, 0, 108], [0, -7.2, 108], [0, 0, 115.2], [5.1, 0, 113.1]], "The points lie 0.2 mm on either side of the ball.", "lid"),
      points("grooves of the lid", FLUTES.flatMap((a) => [[26.8, a, 70.9], [27.8, a + 6, 70.9], [26.8, a, 78], [27.8, a + 6, 78], [27.2, a, 86.2]] as const).map(polar), FLUTES.flatMap((a) => [[27.2, a, 70.9], [27.8, a + 3, 70.9], [27.2, a, 78], [27.8, a + 3, 78], [27.2, a, 85.8]] as const).map(polar), "The points lie 0.2 mm on either side of the bottom of each groove, of its upper end, and beside its edge. The bottom and the edge are checked near the underside of the lid and halfway up.", "lid"),
      gap("lid on the jar", ["lid", "jar"], [0.13, 0.32], "The sides of the ridges are 0.21 mm apart, measured square to them. Flat pieces may cost 0.04 mm on each part. The ends of the ridges may be shorter."),
      free("unscrewing", [["lid", "jar"]], 0.1, 24, (t) => ({ lid: then(turn(Z, 375 * t), shift(0, 0, (375 / 45) * t)) }), "The ridges keep their 0.21 mm along the whole way."), free("lid lifts off after its turn", [["lid", "jar"]], 0.1, 12, (t) => ({ lid: then(turn(Z, 375), shift(0, 0, 375 / 45 + 10 * t)) }), "The ridges of the lid are above those of the jar then."),
      blocked("lid does not pull off", ["lid", "jar"], 8, { "straight up by 2 mm": (t) => ({ lid: shift(0, 0, 2 * t) }) }, "The ridges meet after 0.3 mm."), blocked("lid cannot turn without rising", ["lid", "jar"], 8, { "a quarter turn": (t) => ({ lid: turn(Z, 90 * t) }) }, "A quarter turn needs 2 mm of rise, and the ridges leave 0.3 mm."),
      sunk("unscrewing a lid that lies on its thread", [["lid", ["jar"]]], 8, (t) => ({ lid: then(turn(Z, 180 * t), shift(0, 0, 4 * t)) })),
      bounds([-38, -38, 0], [39, 38, 88], "jar", 0.1), overhang(60, "The lower sides of the fish stand out by 1 mm, along less than 60 mm of its outline. Everything else leans by 45° at most.", "jar"), starts("jar", (["point", "edge"] as const).map((what) => ({ what, count: 2, height: [29.7, 31] as [number, number], length: 3 })), "The sides of the fish go straight out from the belly, so its two lowest places lie 0.1 mm deeper outside than at the belly. That is less than a layer."),
    ],
  },
  {
    id: "tube-holder", level: 7, title: "Holder for a tube on a slanted face",
    ask: "My machine has a round face with three screw holes that leans to the side. The file machine.stl is a model of that part. I want a holder that sits on this face, centered by the round recess in it, and holds a tube of 22 mm level, along the long side of the machine. The tube is clamped by a cap with two screws.",
    sizes: [
      "The machine part is in machine.stl, in the place where it is. The face, its recess and its three holes are not given in numbers: find them in the file",
      "Foot of the holder: a round plate 64 mm across and 6 mm thick, flat on the face and centered on it, with a pin below it, 11.8 mm across and 4 mm long, that goes into the recess",
      "Three holes 4.4 mm across through the foot, in line with the holes in the face. On top, room for the screw heads, 8 mm across and 3 mm deep with a flat end",
      "Stem: 20 mm across, square to the face and centered on it, up to the tube. Where it meets the top of the foot, a round of 5 mm goes all around",
      "The tube is 22 mm across, level, along x. Its middle crosses the axis of the face 38 mm above the face, measured along that axis",
      "Around the tube, a ring 32 mm across outside and 30 mm long, and on both sides ears for the screws, 14 mm wide along x, that reach 28 mm from the middle of the tube to both sides, and from 8.5 mm below its middle to 8.5 mm above it. Along x, the ring, the ears and the two upright screw holes are centered on the place where the tube crosses the axis of the face",
      "Holder and cap meet at the middle of the tube with a gap of 1 mm, half of it on each side. The cap is the half above the gap, and the holder the one below it",
      "Two upright screw holes 4.4 mm across through the ears, 22 mm from the middle of the tube. From below, each ear of the holder has room for a nut, a hexagon 7.2 mm wide with two sides facing along x, up to 5.1 mm below the middle of the tube",
    ],
    given: [{ file: "machine.stl", what: "the part of the machine that the holder sits on" }],
    placement: "As built onto the machine part, in the coordinates of its file.",
    does: "The three screws of the foot can be reached with a straight screwdriver while the cap is off.",
    files: ["holder", "cap"],
    facts: [
      bodies(1, "holder"), bodies(1, "cap"), tunnels(5, "holder", "Three screws in the foot and two in the ears."), tunnels(2, "cap"),
      volume(holderVolume, "holder", 0.015, "1.5% covers curves cut into flat pieces and the small cubes that this number was added up from. Every part of the shape has a fact of its own."), volume(capVolume, "cap"),
      faces("underside of the foot", levelOfFoot([8, 20, 31], 0, -1), "holder"), faces("top of the foot", levelOfFoot([17, 31], 6, 1), "holder"), faces("rim of the foot", [0, 45, 90, 135, 180, 225, 270, 315].flatMap((a) => [1, 5].map((up): Place => [onFace(32, a, up), outward(a)])), "holder"),
      faces("pin in the recess", [0, 90, 180, 270].map((a): Place => [onFace(5.9, a, -2), outward(a)]), "holder"), faces("end of the pin", levelOfFoot([0, 4], -4, -1), "holder"),
      holes("screw holes of the foot", 4.4, TILTED.n, FACE_HOLES.flatMap((a) => [0.2, 2.8].map((up) => onFace(26, a, up))), "holder"), holes("room for the screw heads", 8, TILTED.n, FACE_HOLES.flatMap((a) => [3.2, 5.8].map((up) => onFace(26, a, up))), "holder"),
      points("way for the screwdriver", [], FACE_HOLES.flatMap((a) => [8, 20, 32, 44, 60, 90].flatMap((up) => [onFace(26, a, up), ...[0, 90, 180, 270].map((b) => add(onFace(26, a, up), scale(outward(b), 3)))])), "A screwdriver 6 mm thick fits straight above each screw.", "holder"),
      posts("stem", 20, TILTED.n, [11.5, 14].map((up) => onFace(0, 0, up)), "holder"), faces("round at the foot of the stem", [0, 60, 120, 180, 240, 300].flatMap((a) => [25, 45, 65].map((b): Place => [onFace(15 - 5 * cos(b * RAD), a, 11 - 5 * sin(b * RAD)), add(scale(outward(a), cos(b * RAD)), scale(TILTED.n, sin(b * RAD)))])), "holder"),
      faces("seat of the tube", [-14, 0, 14].flatMap((x) => [185, 225, 270, 315, 355].map((a): Place => tubeAt(x, 11, a, -1))), "holder"), faces("bore of the cap", [-14, 0, 14].flatMap((x) => [5, 45, 90, 135, 175].map((a): Place => tubeAt(x, 11, a, -1))), "cap"),
      faces("outside of the ring", [-13, 13].flatMap((x) => [200, 340].map((a) => tubeAt(x, 16, a, 1))), "holder"), faces("outside of the cap", [-13, 0, 13].flatMap((x) => [40, 90, 140].map((a) => tubeAt(x, 16, a, 1))), "cap"),
      faces("ends of the ring", [-1, 1].flatMap((side) => [200, 340].map((a): Place => [add(TUBE, [15 * side, 13.5 * cos(a * RAD), 13.5 * sin(a * RAD)]), [side, 0, 0]])), "holder"), faces("ends of the cap", [-1, 1].flatMap((side) => [40, 140].map((a): Place => [add(TUBE, [15 * side, 13.5 * cos(a * RAD), 13.5 * sin(a * RAD)]), [side, 0, 0]])), "cap"),
      ...([["holder", -1], ["cap", 1]] as const).map(([file, way]) => faces(`ears of the ${file}`, [-1, 1].flatMap((side): Place[] => [[add(TUBE, [0, 26.5 * side, 0.5 * way]), [0, 0, -way]], [add(TUBE, [5, 25 * side, 8.5 * way]), [0, 0, way]], [add(TUBE, [0, 28 * side, 4 * way]), [0, side, 0]], [add(TUBE, [7, 25 * side, 4 * way]), [1, 0, 0]], [add(TUBE, [-7, 25 * side, 4 * way]), [-1, 0, 0]]]), file)),
      holes("screw holes of the cap", 4.4, "z", at([0.7, 4, 8.3].map((z) => TUBE[2] + z), SCREWS), "cap"), holes("screw holes of the ears", 4.4, "z", at([0.7, 4.9].map((z) => TUBE[2] - z), SCREWS), "holder"),
      points("room for the nuts", SCREWS.flatMap(([x, y]): Vec[] => [[x + 3.8, y, TUBE[2] - 7], [x - 3.8, y, TUBE[2] - 7], [x, y + 4.36, TUBE[2] - 7], [x, y - 4.36, TUBE[2] - 7], [x + 3.2, y, TUBE[2] - 4.9]]), SCREWS.flatMap(([x, y]): Vec[] => [[x + 3.4, y, TUBE[2] - 7], [x - 3.4, y, TUBE[2] - 7], [x, y + 3.9, TUBE[2] - 7], [x, y - 3.9, TUBE[2] - 7], [x + 3.2, y, TUBE[2] - 5.3]]), "The points lie 0.2 mm on either side of the sides, corners and end of each room.", "holder"),
      gap("cap over the holder", ["holder", "cap"], [0.95, 1.05], "Flat faces cost nothing."),
    ],
  },
  {
    id: "marble-track", level: 7, title: "Banked track for marbles",
    ask: "A track for 16 mm marbles that goes around a corner. It drops all the way at an even slope, and leans into the bend like a cycling track. It is too long for my printer, so it comes in two pieces that meet in the middle of the bend and are held by two pins. It stands on four posts.",
    sizes: [
      "Seen from above, the middle of the groove runs 150 mm along +x from (0, 0), then turns left through 90° with a radius of 100 mm, and goes on for 150 mm along +y",
      "The middle of the groove starts at z = 60 and drops by 0.06 mm for each millimeter of its way as seen from above",
      "The channel, in an upright cut square to its way as seen from above: 36 mm wide, from 12 mm below the middle of the groove to 4 mm above it. The groove is 18 mm wide, open at the top and round at the bottom, with a 9 mm radius around its middle",
      "In the bend, this cut turns around the middle of the groove, with its top toward the inside of the bend. The angle grows evenly from 0 at the start of the bend to 18° after 30° of it, stays there for 30°, and goes back to 0 over the last 30°",
      "Both ends are open and cut off upright, square to the way",
      "Four round posts 14 mm across stand under the middle of the groove, 40, 190, 267 and 417 mm along the way as seen from above. They end inside the floor of the channel, and each has a round foot 40 mm across and 4 mm thick",
      "The pieces meet in an upright plane, square to the way in the middle of the bend",
      "Two holes in each piece, 5.2 mm across and 8.2 mm deep, square to that plane and with flat ends. In the leaning cut of the channel, their middles are 13 mm to both sides of the groove's middle and 4 mm below it",
      "A pin, 5 mm across and 16 mm long. It is printed twice",
    ],
    placement: "As built together, standing on z = 0. The pin stands on its end at z = 0 around (0, -60).",
    does: "A marble rolls from the end at (0, 0) to the other end.",
    files: ["upper", "lower", "pin"], supports: { upper: "under the channel", lower: "under the channel" },
    facts: [
      bodies(1, "upper"), bodies(1, "lower"), bodies(1, "pin"), tunnels(0, "upper"), tunnels(0, "lower"), tunnels(0, "pin"),
      volume(trackVolume(0, HALFWAY) + postVolume(POSTS[0]) + postVolume(POSTS[1]) - 2 * disk(2.6) * 8.2, "upper"), volume(trackVolume(HALFWAY, LONG) + postVolume(POSTS[2]) + postVolume(POSTS[3]) - 2 * disk(2.6) * 8.2, "lower"), volume(disk(2.5) * 16, "pin", 0.03, "Flat pieces may cost 0.05 mm all around a thin pin."), bounds([-2.5, -62.5, 0], [2.5, -57.5, 16], "pin", 0.1),
      ...([["upper", [5, 60, 90, 145, 165, 180, 200, 215, 227]], ["lower", [230, 243, 255, 280, 290, 305, 340, 380, 453]]] as const).flatMap(([file, ways]) => ways.map((s) => faces(`channel ${s} mm along`, TRACK_EDGE(s), file))),
      points("ends of the track", [[0.2, 13, 50], [0.2, 0, 49]], [[-0.2, 13, 50], [-0.2, 0, 49]], "The points lie 0.2 mm on either side of the end.", "upper"), points("other end of the track", [[263, 249.8, 25], [250, 249.8, 22.5]], [[263, 250.2, 25], [250, 250.2, 22.5]], "The points lie 0.2 mm on either side of the end.", "lower"),
      faces("cut of the upper piece", cutPlaces(1), "upper"), faces("cut of the lower piece", cutPlaces(-1), "lower"),
      holes("pin holes of the upper piece", 5.2, CUT.way, ([1, -1] as const).flatMap((side) => [-0.5, -4, -8].map((a) => pinHole(side, a))), "upper"), holes("pin holes of the lower piece", 5.2, CUT.way, ([1, -1] as const).flatMap((side) => [0.5, 4, 8].map((a) => pinHole(side, a))), "lower"),
      faces("ends of the pin holes of the upper piece", ([1, -1] as const).map((side): Place => [pinHole(side, -8.2), CUT.way]), "upper"), faces("ends of the pin holes of the lower piece", ([1, -1] as const).map((side): Place => [pinHole(side, 8.2), scale(CUT.way, -1)]), "lower"),
      ...([["upper", POSTS.slice(0, 2)], ["lower", POSTS.slice(2)]] as const).flatMap(([file, ways]) => { const middles = ways.map((s) => onTrack(s).at.slice(0, 2)); return [posts(`posts of the ${file} piece`, 14, "z", at([4.2, 12, 18], middles), file), posts(`feet of the ${file} piece`, 40, "z", at([0.2, 3.8], middles), file), faces(`top of the feet of the ${file} piece`, middles.map(([x, y]): Place => [[x + 13, y, 4], Z]), file), faces(`underside of the feet of the ${file} piece`, middles.map(([x, y]): Place => [[x + 13, y, 0], [0, 0, -1]]), file)]; }),
      gap("pieces in the cut", ["upper", "lower"], [0, 0.03], "Both pieces end in the same plane."),
      points("room for the marble", [], [10, 60, 110, 150, 170, 190, 210, 225].flatMap((s) => ([[0, 0], [7.8, 0], [-7.8, 0], [0, -7.8], [5.5, -5.5], [-5.5, -5.5], [0, 7.8]] as const).map(([w, h]) => inTrack(s, w, h))), "A marble of 16 mm sits in the groove everywhere.", "upper"),
      points("room for the marble in the lower piece", [], [235, 260, 290, 320, 360, 410, 445].flatMap((s) => ([[0, 0], [7.8, 0], [-7.8, 0], [0, -7.8], [5.5, -5.5], [-5.5, -5.5], [0, 7.8]] as const).map(([w, h]) => inTrack(s, w, h))), "A marble of 16 mm sits in the groove everywhere.", "lower"),
      wall(1.9, "The holes for the pins start 2 mm beside the groove, and those of this piece run away from it as the channel rises. The channel is 3 mm thick under the groove.", undefined, "upper"), wall(1.3, "The holes for the pins start 2 mm beside the groove. They are straight and level, so where they end, the channel has turned by 0.3 mm and dropped by 0.5 mm, and 1.4 mm are left.", undefined, "lower"), starts("pin"),
    ],
  },
  {
    id: "meter-case", level: 7, title: "Case for a hand-held meter",
    ask: "A case for a meter that I build myself. It gets a little wider toward the front, sits well in the hand because its back edge is round, and is stiff although it is thin: ribs cross on the inside, and every inside corner is rounded so that nothing cracks. The front is a lid with a window and keys.",
    sizes: [
      "Seen from the front, every cut through the case is a rectangle with round corners: everything within some distance of a flat rectangle of 52 x 112 mm. On the outside, this distance is 14 mm at z = 0 and grows by tan 3° for each millimeter of height, up to the open front at z = 34",
      "The edge between the back at z = 0 and the walls is a round of 6 mm all around, tangent to both",
      "Walls and back are 2.4 mm thick everywhere, measured square to them, so the inside has a round of 3.6 mm there",
      "Ribs 2 mm thick from the back up to z = 12: two across the whole width, with their middles at y = -20 and 20, and one along x = 0 between them",
      "Four posts for screws, 8 mm across, up to z = 30, at x = -33 and 33 and y = -63 and 63. They grow together with the walls. Each has a hole 2.9 mm across from the top to a flat end at z = 8",
      "Inside corners have rounds of 2 mm: where the ribs meet the back, the walls and each other, and where the posts meet the back and the walls. Where such rounds meet, they run into each other. The flat tops of ribs and posts have no round: they go right up to the walls",
      "Five slots 2.5 mm wide in each long side, at y = -12, -6, 0, 6 and 12. They cut everything from 30 mm beside the middle outward and up to z = 16, so they go around the round edge",
      "Lid: from z = 34 to 37 with the outline of the case at z = 34. Its outer edge is a round of 2 mm on the front. A lip 1.6 mm thick goes from z = 34 down to z = 31 all around, 0.25 mm inside the leaning wall, measured level",
      "Window in the lid, 44 x 26 mm with its middle at y = 32. From z = 35.5 to 37 its four sides open at 45°. Twelve round holes for keys, 9 mm across, at x = -16, 0 and 16 and y = 4, -10, -24 and -38",
      "Four posts 8 mm across under the lid, above the posts of the case, from z = 34 down to z = 30.2, cut off at the outer side of the lip. Screw holes 3.4 mm across go through lid and posts, and widen at 45° from z = 35.3 to 6.8 mm at z = 37",
    ],
    placement: "Closed, back at z = 0, middle of the case at x = y = 0, the window toward +y.",
    does: "The lid goes on from above and centers itself with its lip.",
    files: ["case", "lid"], up: { lid: [0, 0, -1] }, supports: { case: "under the round edge and over the slots", lid: "under the round edge" },
    facts: [
      bodies(1, "case"), bodies(1, "lid"), tunnels(10, "case", "Ten slots."), tunnels(17, "lid", "The window, twelve keys and four screws."),
      volume(caseVolume, "case", 0.015, "1.5% covers curves cut into flat pieces and the small rounds between ribs, posts and walls. Every part of the shape has a fact of its own."), volume(lidVolume, "lid", 0.01),
      ...[8, 20, 33].map((z) => faces(`outside at z = ${z}`, caseWall(z, caseOut(z), LEAN), "case")), faces("round edge of the back", [20, 45, 70].flatMap((b) => caseWall(6 - 6 * sin(b * RAD), ROUND_AT + 6 * cos(b * RAD), b * RAD)), "case"), faces("back", [[20, 40, 0], [-20, -40, 0], [0, 0, 0]].map((p) => [p as Vec, [0, 0, -1]] as const), "case"),
      ...[16, 28].map((z) => faces(`inside at z = ${z}`, caseWall(z, caseIn(z), LEAN, true).filter(([[x, y]]) => !BOSSES.some(([a, b]) => hypot(x - a, y - b) < 9)), "case")), faces("round inside edge", [35, 60].flatMap((b) => caseWall(6 - 3.6 * sin(b * RAD), ROUND_AT + 3.6 * cos(b * RAD), b * RAD, true)).filter(([[x, y]]) => abs(x) < 1 || (abs(y) > 30 && abs(y) < 50)), "case"),
      line("ribs across", [12, -80, 10], [12, 80, 10], ribLine(10), 0.1, "case", "The line crosses both end walls, which lean, and both ribs above their rounds."), line("rib along the middle", [-10, 0, 8], [10, 0, 8], [2], 0.05, "case"), line("height of the ribs", [12, 20, -5], [12, 20, 40], [12], 0.05, "case", FLAT, 5), line("height of the middle rib", [0, 5, -5], [0, 5, 40], [12], 0.05, "case", FLAT, 5), line("back between the ribs", [12, 5, -5], [12, 5, 40], [2.4], 0.05, "case", FLAT, 5),
      faces("rounds along the foot of the ribs", ribFeet, "case", 0.15), faces("rounds where the ribs meet each other", [-1, 1].flatMap((i) => [-1, 1].map((j): Place => [[i * (3 - 2 * sin(45 * RAD)), j * (17 + 2 * sin(45 * RAD)), 8], [i * sin(45 * RAD), -j * sin(45 * RAD), 0]])), "case", 0.15),
      faces("rounds where the ribs meet the walls", ribWalls, "case", 0.15), faces("rounds where the posts meet the walls", bossWalls, "case", 0.15), faces("rounds along the foot of the posts", BOSSES.flatMap(([x, y]) => { const a = atan2(-y, -x); return [30, 60].map((b): Place => [[x + (6 - 2 * cos(b * RAD)) * cos(a), y + (6 - 2 * cos(b * RAD)) * sin(a), 4.4 - 2 * sin(b * RAD)], [cos(b * RAD) * cos(a), cos(b * RAD) * sin(a), sin(b * RAD)]]); }), "case", 0.15),
      faces("posts", BOSSES.flatMap(([x, y]) => { const a = atan2(-y, -x); return [-35, 0, 35].map((b): Place => { const c = a + b * RAD; return [[x + 4 * cos(c), y + 4 * sin(c), 20], [cos(c), sin(c), 0]]; }); }), "case"), points("flat tops beside the walls", [], [...[-1, 1].flatMap((i) => [-20, 20].map((y): Vec => [i * (26 + caseIn(12.4) - 0.3), y, 12.4])), ...BOSSES.map(([x, y]): Vec => { const d = (caseIn(30.4) - 0.3) * sin(45 * RAD); return [Math.sign(x) * (26 + d), Math.sign(y) * (56 + d), 30.4]; })], "The points lie 0.4 mm above ribs and posts and 0.3 mm beside the wall, where a round of 2 mm would reach 0.3 mm further.", "case"), faces("tops of the posts", BOSSES.map(([x, y]): Place => [[x - 3 * Math.sign(x), y, 30], Z]), "case"), holes("screw holes of the case", 2.9, "z", at([8.2, 20, 29.8], BOSSES), "case"), ...BOSSES.map(([x, y]) => line(`end of the screw hole at ${x}, ${y}`, [x, y, -5], [x, y, 40], [8 - BEHIND], 0.1, "case", "The back is round below the posts, so the line meets it a little higher than z = 0.", 5 + BEHIND)),
      points("slots", [-1, 1].flatMap((i) => VENTS.flatMap((y): Vec[] => [[i * 38.8, y, 16.2], [i * 29.8, y, 1.2], ...[-1.45, 1.45].flatMap((d): Vec[] => [[i * 34, y + d, 1.2], [i * (26 + caseOut(12) - 1.2), y + d, 12], [i * (26 + ROUND_AT + 4.8 * sin(45 * RAD)), y + d, 6 - 4.8 * sin(45 * RAD)]])])), [-1, 1].flatMap((i) => VENTS.flatMap((y): Vec[] => [[i * (26 + caseOut(15.8) - 1.2), y, 15.8], [i * 30.2, y, 1.2], ...[-1.05, 0, 1.05].flatMap((d): Vec[] => [[i * 34, y + d, 1.2], [i * (26 + caseOut(12) - 1.2), y + d, 12], [i * (26 + ROUND_AT + 4.8 * sin(45 * RAD)), y + d, 6 - 4.8 * sin(45 * RAD)]])])), "The points lie 0.2 mm on either side of the sides and ends of each slot, in the back, in the round edge and in the wall.", "case"),
      faces("open front of the case", [[0, 56 + caseOut(34) - 1.2, 34], [0, -56 - caseOut(34) + 1.2, 34], [26 + caseOut(34) - 1.2, 0, 34], [-26 - caseOut(34) + 1.2, 0, 34]].map((p) => [p as Vec, Z] as const), "case"),
      faces("outside of the lid", caseWall(34.5, caseOut(34), 0), "lid"), faces("round edge of the lid", [30, 60].flatMap((b) => caseWall(35 + 2 * sin(b * RAD), caseOut(34) - 2 + 2 * cos(b * RAD), -b * RAD)), "lid"),
      faces("outside of the lip", caseWall(32.5, lipOut(32.5), LEAN), "lid"), faces("inside of the lip", caseWall(32.5, lipOut(32.5) - 1.6, LEAN, true).filter(([[x, y]]) => !BOSSES.some(([a, b]) => hypot(x - a, y - b) < 6)), "lid"), faces("lower edge of the lip", [[0, 56 + lipOut(31) - 0.8, 31], [26 + lipOut(31) - 0.8, 0, 31], [-26 - lipOut(31) + 0.8, 10, 31]].map((p) => [p as Vec, [0, 0, -1]] as const), "lid"),
      faces("window", [[22, 32, 34.7, 1, 0, 0], [-22, 32, 34.7, -1, 0, 0], [0, 45, 34.7, 0, 1, 0], [0, 19, 34.7, 0, -1, 0], [22.75, 32, 36.25, 1, 0, -1], [-22.75, 32, 36.25, -1, 0, -1], [0, 45.75, 36.25, 0, 1, -1], [0, 18.25, 36.25, 0, -1, -1]].map(([x, y, z, i, j, k]): Place => [[x, y, z], unit([-i, -j, -k])]), "lid"), points("corners of the window", [[22.2, 45.2, 35], [-22.2, 45.2, 35], [22.2, 18.8, 35], [-22.2, 18.8, 35]], [[21.8, 44.8, 35], [-21.8, 44.8, 35], [21.8, 19.2, 35], [-21.8, 19.2, 35]], "The points lie 0.2 mm on either side of each corner.", "lid"), pattern("key holes", 9, "z", [34.4, 36.8], KEYS.map(([x, y]) => [x, y, 0] as Vec), "lid"),
      line("lid", [8, 50, 20], [8, 50, 50], [3], 0.05, "lid", FLAT, 14), faces("posts under the lid", BOSSES.flatMap(([x, y]) => { const a = atan2(-y, -x); return [-35, 0, 35].map((b): Place => { const c = a + b * RAD; return [[x + 4 * cos(c), y + 4 * sin(c), 30.6], [cos(c), sin(c), 0]]; }); }), "lid"), faces("ends of the posts under the lid", BOSSES.map(([x, y]): Place => [[x - 3 * Math.sign(x), y, 30.2], [0, 0, -1]]), "lid"),
      holes("screw holes of the lid", 3.4, "z", at([30.4, 33, 35.2], BOSSES), "lid"), holes("wide part of the screw holes", 6.8 - 2 * 0.7, "z", at([36.3], BOSSES), "lid"),
      gap("lid on the case", ["lid", "case"], [0, 0.03], "The lid lies on the walls of the case."), wall(1.25, "The outer side of the lip runs 1.3 mm beside the screw holes at the lower end of the posts. The lip itself is 1.6 mm thick.", undefined, "lid"), wall(1.8, "Nothing in the case is thinner than its ribs of 2 mm, less flat pieces.", undefined, "case"),
      free("lid goes on", [["lid", "case"]], 0.1, 10, (t) => ({ lid: shift(0, 0, 0.12 + 6 * (1 - t)) }), "The lip keeps 0.25 mm to the wall beside it, and more the higher it is. The last place is 0.12 mm above the walls."),
      starts("lid"),
    ],
  },
  {
    id: "scraper-handle", level: 7, title: "Bent handle with a soft skin",
    ask: "A handle for a scraper, bent so that my knuckles stay clear of the wall. The core is hard plastic: a hexagonal bar that follows the bend, with a plate in front that keeps the hand off the blade, and a slot and two pins for the blade. Around it goes a skin of soft plastic, printed together with it, that swells and narrows for four fingers.",
    sizes: [
      "The spine of the handle is an arc with a 160 mm radius around the line x = 0, z = -160 along y. It starts at the origin, runs along +x and bends down toward -z, for 45°, which is 125.66 mm. Places along it are measured from the origin along the arc",
      "Skin: every cut square to the spine is made of two half ellipses, one above and one below the spine. Both have the same width, and reach 12 mm above the spine. With t from 0 at the front to 1 at the back, half the width is 11 + 3 (2t - 1)² mm, and the lower half reaches 14 - 1.5 cos(4 · 360° · t) mm below the spine",
      "Behind the 125.66 mm the spine goes on along the same arc for 10 mm, and the skin closes there: at a distance d, all three sizes are those of the end times the root of 1 - (d / 10)²",
      "Core: a hexagon 14 mm wide between its upper and its lower side, which are square to the plane of the bend. It follows the spine from the origin to 110 mm, and ends flat, square to the spine",
      "Plate in front of the skin, part of the core, 4 mm thick: it starts at the origin and goes toward -x, away from the skin, along the same arc carried on. Its outline is made of two half ellipses like the skin: 34 mm wide in all, 15 mm above the spine and 15.5 mm below it. Both faces are square to the spine",
      "Slot for the blade, straight along x from the front of the plate to x = 24, 2.2 mm wide with its middle at y = 0, and 8 mm high with its middle at z = 0. Its end is flat",
      "Two holes for pins, 3.2 mm across, straight through along y at x = 8 and x = 18, both at z = 0, through skin and core",
      "The skin fills everything between its outside and the core, with no gap",
    ],
    placement: "As described, with the fingers toward -z.",
    does: "Both materials share their faces without a gap, so that they print as one.",
    files: ["core", "skin"], supports: { core: "as the slicer wants them", skin: "as the slicer wants them" },
    facts: [
      bodies(1, "core"), bodies(1, "skin"), tunnels(4, "core", "Each pin hole crosses the slot, so it counts twice."), tunnels(4, "skin", "The core cuts each of the two pin holes in two."),
      volume(alongHand(0, HAND + 10, inSkin) - alongHand(0, 110, inHexBar) - pinsIn(skinWide) + pinsIn(barWide), "skin"), volume(alongHand(0, 110, inHexBar) + alongHand(-4, 0, inGuard) - SLOT - pinsIn(barWide) + 2 * disk(1.6) * 2.2, "core"),
      ...[4, 16, 31, 47, 63, 79, 94, 110, 122].map((s) => faces(`skin ${s} mm along`, [0, 30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 330].map((a) => onHandle(s, a)), "skin")), faces("round end of the skin", [2.5, 5, 7.5, 9].flatMap((d) => [0, 45, 90, 135, 180, 225, 270, 315].map((a) => onHandle(HAND + d, a))), "skin"), faces("tip of the skin", [[inHand(HAND + 10, 0, 0), alongSpine(HAND + 10)]], "skin"),
      ...[2, 30, 50, 70, 90, 108].map((s) => points(`core and skin ${s} mm along`, hexPlaces(s, -0.2), hexPlaces(s, 0.2), "The points lie 0.2 mm on either side of each side of the hexagon.", "core")), ...[2, 30, 50, 70, 90, 108].map((s) => points(`skin around the core ${s} mm along`, hexPlaces(s, 0.2), hexPlaces(s, -0.2), "The points lie 0.2 mm on either side of each side of the hexagon.", "skin")),
      points("end of the core", [[-5, 0], [5, 0], [0, 5], [0, -5]].map(([y, up]) => inHand(109.8, y, up)), [[-5, 0], [5, 0], [0, 5], [0, -5]].map(([y, up]) => inHand(110.2, y, up)), "The points lie 0.2 mm on either side of the end.", "core"),
      faces("edge of the plate", [0, 45, 90, 135, 180, 225, 270, 315].map((a): Place => { const y = 17 * cos(a * RAD), over = sin(a * RAD) > 0 ? 15 : 15.5, up = over * sin(a * RAD), out: Vec = unit([0, y / 17 ** 2, up / over ** 2]), s = -2, spine = onSpine(s); return [inHand(s, y, up), add([0, out[1], 0], scale(spine.up, out[2]))]; }), "core"),
      faces("front of the plate", [[12, 0], [-12, 0], [0, 12], [0, -12]].map(([y, up]): Place => [inHand(-4, y, up), scale(alongSpine(-4), -1)]), "core"), faces("back of the plate", [[15.5, 0], [-15.5, 0], [0, 13.6], [0, -14]].map(([y, up]): Place => [inHand(0, y, up), alongSpine(0)]), "core"),
      line("width of the slot", [12.5, -9, 0], [12.5, 9, 0], [barWide(12.5) / 2 - 1.1, 2.2, barWide(12.5) / 2 - 1.1], 0.1, "core"), points("slot", [[13, 0, 4.2], [13, 0, -4.2], [24.2, 0, 0], [3, 1.3, 3], [3, -1.3, -3]], [[13, 0, 3.8], [13, 0, -3.8], [23.8, 0, 0], [3, 0.9, 3], [3, -0.9, -3], [-3.8, 0, 0], [0, 0, 3.8]], "The points lie 0.2 mm on either side of the sides and the end.", "core"),
      holes("pin holes of the core", 3.2, "y", PINS.flatMap((x): Vec[] => [[x, -4, 0], [x, 4, 0]]), "core"), holes("pin holes of the skin", 3.2, "y", PINS.flatMap((x): Vec[] => [[x, -9.5, 0], [x, 9.5, 0]]), "skin"),
      seam("core in the skin", ["core", "skin"], CORE_OPEN, "The hexagon lies against the skin on all sides and at its end, and the plate lies against the front of the skin. The front and edge of the plate, its rim behind the skin, the slot and the pin holes are open."),
      wall(2.7, "The skin is 2.9 mm thick beside the corners of the hexagon in the middle of the hand, less flat pieces.", undefined, "skin"),
    ],
  },
];
