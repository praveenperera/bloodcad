import type { Vec } from "../vec.ts";
import { dotted, GROOVES, MARKS, NOZZLE, onElbow, onFender, ringRadius, SCALE } from "../targets/level6.ts";
import { lines, Net, relief, spanOf, type Formula } from "./formula.ts";
import { block, brep, common, cut, join, model, plate, rod, slide, spin, type Shape } from "./kit.ts";

const { unwrap } = brep;
const { cos, sin, sqrt, PI } = Math;
const RAD = PI / 180;

/** Something cut into the outside of the ring: an area in degrees and mm, and how deep it is at a place */
type Cut = { from: number; to: number; low: number; high: number; depth: (degrees: number, z: number) => number };

/** The ring from its formula: once around the axis, and up the outside and down the bore */
const scaleRing = (cuts: Cut[]): Formula => ({
  mesh: (off) => {
    const angles = lines([0, 360, ...cuts.flatMap((c) => [c.from, c.to, (c.from + c.to) / 2]).map((a) => (a + 360) % 360)], spanOf(33, off)).slice(0, -1);
    const heights = lines([0, 30, ...cuts.flatMap((c) => [c.low, c.high])], 39 * RAD * spanOf(39, off));
    const inside: [number, number][] = [[27, 30], [27, 4], [25, 4], [25, 0]], rows = heights.length;
    const within = (a: number, c: Cut) => (((a - c.from) % 360) + 360) % 360 < c.to - c.from;
    return relief(angles.length, rows + inside.length, (i, j) => {
      if (j >= rows - 1) return [0, 0, 0, 0];
      const a = angles[i], b = i + 1 < angles.length ? angles[i + 1] : 360, low = heights[j], high = heights[j + 1];
      const found = cuts.find((c) => within((a + b) / 2, c) && (low + high) / 2 > c.low && (low + high) / 2 < c.high);
      return found ? [found.depth(a, low), found.depth(b, low), found.depth(b, high), found.depth(a, high)] : [0, 0, 0, 0];
    }, (i, j, depth): Vec => {
      const c = cos(angles[i] * RAD), s = sin(angles[i] * RAD);
      if (j >= rows) { const [r, z] = inside[j - rows]; return [r * c, r * s, z]; }
      const z = heights[j], up = (z - 15) / 39, r = ringRadius(z) - depth * sqrt(1 - up * up);
      return [r * c, r * s, z - depth * up];
    });
  },
});

/** A piece of the wall of the mudguard between two angles and two depths */
function wall(from: number, to: number, outer: number, inner: number, radius?: number): Shape {
  const wide = 70;
  const count = Math.max(2, Math.ceil((to - from) / 6)), arc = (a: number, depth: number, way: number) => brep.threePointArc(onFender(a, -wide * way, depth, radius), onFender(a, 0, depth, radius), onFender(a, wide * way, depth, radius));
  return unwrap(brep.loft(Array.from({ length: count + 1 }, (_, i) => {
    const a = from + ((to - from) * i) / count;
    return unwrap(brep.wire([arc(a, outer, 1), brep.line(onFender(a, wide, outer, radius), onFender(a, wide, inner, radius)), arc(a, inner, -1), brep.line(onFender(a, -wide, inner, radius), onFender(a, -wide, outer, radius))]));
  }), { ruled: false }));
}

type Elbow = { outside?: (bend: number, around: number) => Vec; bend?: (bend: number) => number; deep?: number; hand?: 1 | -1 };
/** The elbow from its formula. Every ring has its places at the same shares of the way around, so that the rings join */
const elbow = ({ outside, bend = (x) => x, deep = 1.6, hand = 1 }: Elbow): Formula => ({
  mesh: (off) => {
    // the flange is the largest oval, 36 mm from its middle to its end
    const count = 4 * Math.ceil((PI * sqrt(36 / (8 * off))) / 2), turns = Math.ceil(90 / spanOf(55, off)), net = new Net();
    // the shape that belongs to one angle, in the cut at another
    const shaped = (at: number, t: number, grown: number): Vec => { const [x, y, z] = onElbow(bend(at), t, grown), a = bend(at) * RAD, u = (45 - x) * cos(a) + z * sin(a); return [45 - u * cos(at * RAD), y, u * sin(at * RAD)]; };
    const around = (place: (t: number) => Vec): Vec[] => Array.from({ length: count }, (_, i) => place(i / count));
    const inner = Array.from({ length: turns + 1 }, (_, i) => around((t) => shaped((90 * i) / turns, t, 0))), outer = Array.from({ length: turns + 1 }, (_, i) => around((t) => (outside ?? ((at, t) => shaped(at, t, 2.4)))((90 * i) / turns, t)));
    const neck = (r: number, z: number) => around((t) => [-r * sin(2 * PI * t), r * cos(2 * PI * t), z]), end = (x: number, grown: number) => around((t) => { const [, y, z] = onElbow(90, t, grown); return [x, y, z]; });
    // the outside of the neck up to the collar. Seen on upright lines, the ridge is a row of bumps that climb by 3 mm per turn
    const lines = Array.from({ length: count }, (_, i): Vec[] => {
      const degrees = (360 * i) / count, bumps = [0, 1, 2, 3, 4].flatMap((turn) => {
        const way = 360 * turn + (hand > 0 ? degrees : 360 - degrees), tall = 1.2 * Math.max(0, Math.min(1, way / 10, (1440 - way) / 10));
        return tall ? [[-1, 0], [-0.4, tall], [0.4, tall], [1, 0]].map(([z, up]) => [14.4 + up, -19 + way / 120 + z]) : [];
      });
      const c = -sin(degrees * RAD), s = cos(degrees * RAD);
      return [[14.4, -22], ...bumps, [14.4, -3]].map(([r, z]): Vec => [r * c, r * s, z]);
    });
    lines.forEach((left, i) => net.strip(left, lines[(i + 1) % count], (p) => p[2]));
    net.tube([neck(14.4, -3), neck(18, -3), neck(18, 0), outer[0]]);
    net.tube(outer);
    const spokes = NOZZLE.map(([, y, z]) => (x: number) => { const n = Math.ceil(360 / spanOf(2.2, off)); return Array.from({ length: n }, (_, i): Vec => [x, y + 2.2 * cos((2 * PI * i) / n), z + 2.2 * sin((2 * PI * i) / n)]); });
    net.face([...end(45, 14)].reverse(), [outer[turns], ...spokes.map((hole) => hole(45))], ([, y, z]) => [-y, z]);
    net.wall(end(45, 14), end(49, 14));
    net.face(end(49, 14), [end(49, 5.4), ...spokes.map((hole) => hole(49))], ([, y, z]) => [y, z]);
    for (const hole of spokes) net.wall(hole(49), hole(45));
    net.tube([end(49, 5.4), end(49 - deep, 5.4), end(49 - deep, 3), end(49, 3), end(49, 0), ...[...inner].reverse(), neck(12, -22), neck(14.4, -22)]);
    return net.done();
  },
});

export const level6 = {
  "scale-ring": model<"even bottom" | "shallow grooves" | "backward" | "wrong digit">({
    build: (flaw) => {
      const depth = flaw === "even bottom" ? (_: number, z: number) => Math.max(0, (ringRadius(z) - 32.4) / sqrt(1 - ((z - 15) / 39) ** 2)) : () => 0.6;
      const area = (angle: number, x: number, w: number, low: number, high: number): Cut => { const mm = 1 / (RAD * ringRadius((low + high) / 2)); return { from: angle + (x - w) * mm, to: angle + (x + w) * mm, low, high, depth }; };
      const digits = SCALE.flatMap(({ angle, across, strokes }, i) => (flaw === "wrong digit" && i === 7 ? strokes.slice(1) : strokes).map(([x, z, w, h]) => area(flaw === "backward" ? -angle : angle, across + x, w, 12 + z - h, 12 + z + h)));
      const deep = flaw === "shallow grooves" ? 0.6 : 0.8, wide = deep / (RAD * ringRadius(6));
      const grooves = GROOVES.map((a): Cut => ({ from: a - wide, to: a + wide, low: 3, high: 9, depth: (at) => Math.max(0, deep * (1 - Math.abs(((at - a + 540) % 360) - 180) / wide)) }));
      return { part: scaleRing([...grooves, ...digits, ...MARKS.map(({ angle, from }) => area(angle, 0, 0.4, from, 25))]) };
    },
    flaws: {
      "even bottom": { what: "the bottom of the scale has an even distance from the axis, so the scale gets shallow away from the middle", caughtBy: ["points: marks"] },
      "shallow grooves": { what: "the grooves are 0.2 mm too shallow", caughtBy: ["points: grooves"] },
      backward: { what: "the numbers grow the other way around", caughtBy: ["points: digits"] },
      "wrong digit": { what: "one digit lacks a stroke", caughtBy: ["points: digits"] },
    },
  }),
  "bike-fender": model<"even width" | "tight joints" | "no tongue" | "hole missing">({
    build: (flaw) => {
      const tight = flaw === "tight joints" ? 0.17 : 0, even = flaw === "even width" ? 30 : undefined;
      const piece = (from: number, to: number, first: boolean, last: boolean) => join(wall(first ? from : from + 2.05, to, 0, 2.4, even), ...(first ? [] : [wall(from, from + 2.05, 0, 1.1, even)]), ...(last || flaw === "no tongue" ? [] : [wall(to, to + 2, 1.3 - tight, 2.4, even)]));
      const lug = (y: number) => cut(join(block([-8, y, 334], [8, y + 5, 342]), rod(8, 5, [0, y, 334], [0, 1, 0])), ...(flaw === "hole missing" && y < 0 ? [] : [rod(2.1, 7, [0, y - 1, 334], [0, 1, 0])]));
      return { front: piece(42, 74, true, false), middle: join(piece(74.05, 106, false, false), lug(22), lug(-27)), rear: piece(106.05, 138, false, true) };
    },
    flaws: {
      "even width": { what: "it is as wide at the front as at the rear", caughtBy: ["volume: front", "volume: rear", "points: wall of *", "points: tongue of *", "points: room for *", "points: side edges of the front piece", "points: side edges of the rear piece", "points: ends of *"] },
      "tight joints": { what: "the tongues leave almost no room for glue", caughtBy: ["gap: front to middle", "gap: middle to rear", "free: pieces slide together"] },
      "no tongue": { what: "the pieces only stand against each other", caughtBy: ["volume: front", "volume: middle", "points: tongue of the front piece", "points: tongue of the middle piece", "blocked: front piece is held sideways", "blocked: rear piece is held sideways"] },
      "hole missing": { what: "one lug has no hole", caughtBy: ["tunnels: middle", "holes: holes for the stays"] },
    },
  }),
  "hose-elbow": model<"plain ellipse" | "shallow groove" | "left-hand thread" | "late change">({
    build: (flaw) => {
      // an ellipse whose width and height are 4.8 mm larger lies closer than that beside its ends
      const larger = (bend: number, around: number): Vec => { const t = 2 * PI * around, u = 45 + (14.4 - bend / 18) * sin(t); return [45 - u * cos(bend * RAD), (14.4 + bend / 9) * cos(t), u * sin(bend * RAD)]; };
      return { part: elbow(flaw === "plain ellipse" ? { outside: larger } : flaw === "late change" ? { bend: (at) => (at * at) / 90 } : flaw === "shallow groove" ? { deep: 1.2 } : flaw === "left-hand thread" ? { hand: -1 } : {}) };
    },
    flaws: {
      "plain ellipse": { what: "the outside is an ellipse too, so the wall gets thin beside the ends of the oval", caughtBy: ["points: wall of the bend", "wall: part"] },
      "shallow groove": { what: "the groove is 0.4 mm too shallow", caughtBy: ["points: groove for the seal"] },
      "left-hand thread": { what: "the thread turns the other way", caughtBy: ["thread: part"] },
      "late change": { what: "the channel changes its shape late in the bend instead of evenly", caughtBy: ["volume: part", "points: wall of the bend"] },
    },
  }),
  "step-drive": model<"short slots" | "round disk" | "small disk" | "dots the other way">({
    build: (flaw) => {
      const outline = (from: number, to: number) => slide(plate(136, 100, 8, from, to), 32, 0, 0), corners = ([[-29, -43], [-29, 43], [93, -43], [93, 43]] as const);
      const base = cut(join(outline(0, 4), rod(4, 10.6, [0, 0, 3]), rod(4, 10, [50, 0, 3]), ...corners.map(([x, y]) => rod(4.5, 13, [x, y, 3]))), ...corners.map(([x, y]) => rod(1.45, 11, [x, y, 6])));
      const cover = cut(outline(16, 19), ...corners.map(([x, y]) => rod(1.7, 5, [x, y, 15])), rod(7.4, 5, [0, 0, 15]), block([68, -7, 15], [79, 7, 20]));
      const end = flaw === "short slots" ? 26 : 24.6;
      const slot = join(rod(3.2, 8, [end, 0, 3]), block([end, -3.2, 3], [50, 3.2, 11])), around = (s: Shape, a: number) => slide(spin(s, a), 50, 0, 0);
      const wheel = cut(rod(43.3, 6, [50, 0, 4.4]), rod(4.2, 8, [50, 0, 3]), ...[0, 1, 2, 3, 4, 5].flatMap((i) => [around(slot, 30 + 60 * i), around(rod(19.4, 8, [50, 0, 3]), 60 * i)]), ...dotted(9.6, true).map(([x, y, z]) => rod(1.2, 2, flaw === "dots the other way" ? [x, -y, z] : [x, y, z])));
      const disk = rod(flaw === "small disk" ? 17.5 : 19, 6.4, [0, 0, 4.4]), hub = common(rod(7, 11.2, [0, 0, 14.8]), join(block([-8, -8, 14], [8, 8, 20]), block([-5, -8, 14], [5, 8, 26])));
      const crank = cut(join(flaw === "round disk" ? disk : cut(disk, rod(44, 8, [-50, 0, 3])), rod(5, 4, [0, 0, 10.8]), block([-25, -5, 10.8], [0, 5, 14.8]), rod(5, 4, [-25, 0, 10.8]), rod(3, 7, [-25, 0, 4.8]), hub), rod(4.2, 11, [0, 0, 3]));
      return { base, crank, wheel, cover };
    },
    flaws: {
      "short slots": { what: "the slots are too short for the pin", caughtBy: ["volume: wheel", "section: wheel", "points: slots", "free: one turn of the crank", "sunk: one turn after everything has dropped"] },
      "round disk": { what: "the disk of the crank has no room for the wheel to turn", caughtBy: ["volume: crank", "points: disk of the crank", "free: one turn of the crank", "sunk: one turn after everything has dropped"] },
      "small disk": { what: "the disk of the crank is too small to hold the wheel", caughtBy: ["bounds: crank", "volume: crank", "points: disk of the crank", "gap: disk in a hollow", "blocked: wheel is held just after its step", "blocked: wheel is held just before its step"] },
      "dots the other way": { what: "the dots grow clockwise", caughtBy: ["points: dots", "holes: edges of the dots"] },
    },
  }),
};
