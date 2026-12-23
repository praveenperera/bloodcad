import type { Vec } from "../vec.ts";
import { toothAngle } from "../hand.ts";
import { dotted, endOfGrip, GROOVES, MARKS, NOZZLE, onElbow, onFender, onGrip, onSide, onSpring, PICTURE, pictureDepth, ringRadius, SCALE, SIDE, SPRING, threadWidth, underGrip, underSide } from "../targets/level6.ts";
import { lines, Net, relief, spanOf, type Formula } from "./formula.ts";
import { ball, block, brep, common, cone, cut, join, model, plate, prism, prismX, rod, round, slide, spin, type Shape } from "./kit.ts";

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

type Elbow = { outside?: (bend: number, around: number) => Vec; bend?: (bend: number) => number; deep?: number; hand?: 1 | -1; turns?: number; tall?: number; crest?: number; gap?: [from: number, to: number] };
/** The elbow from its formula. Every ring has its places at the same shares of the way around, so that the rings join */
const elbow = ({ outside, bend = (x) => x, deep = 1.6, hand = 1, turns: wound = 4, tall: height = 1.2, crest = 0.8, gap = [0, 0] }: Elbow): Formula => ({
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
        const way = 360 * turn + (hand > 0 ? degrees : 360 - degrees), tall = height * Math.max(0, Math.min(1, way / 10, (360 * wound - way) / 10));
        return tall && !(way > gap[0] && way < gap[1]) ? [[-1, 0], [-crest / 2, tall], [crest / 2, tall], [1, 0]].map(([z, up]) => [14.4 + up, -13 - 1.5 * wound + way / 120 + z]) : [];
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

/** The spring from its formula. Its wire is a square in every upright plane through the axis, less what the flat cuts take */
const spring = (way: (turns: number) => [out: number, up: number]): Formula => ({
  mesh: (off) => {
    const net = new Net(), flat = sqrt(0.6 / 4), rings = lines([0, flat, 1.5, 2.5, 4 - flat, 4], spanOf(15, off / 2) / 360).map((t) => {
      const [r, z] = way(t), a = 2 * PI * t;
      return ([[1, -1], [1, 1], [-1, 1], [-1, -1]] as const).map(([out, up]): Vec => [(r + out) * cos(a), (r + out) * sin(a), Math.min(SPRING.high, Math.max(SPRING.low, SPRING.start + z + up))]);
    });
    const [first, last] = [rings[0], rings[rings.length - 1]];
    net.quad(first[0], first[1], first[2], first[3]);
    net.tube(rings.map((ring) => [...ring].reverse()));
    net.quad(last[3], last[2], last[1], last[0]);
    return net.done();
  },
});

/** Rings around the line that a part turns around, one for each radius and height. From `flat` on, the side toward `way` is cut off 3 mm from the middle */
const TWICE = 72;
type Turned = [radius: number, height: number, flat?: boolean];
const turned = (angles: number[], list: Turned[], way: number): Vec[][] => list.map(([r, h, flat]) => angles.map((a): Vec => {
  // where the flat begins, the ring moves onto it straight inward
  const near = Math.cos((a - way) * RAD), out = flat && near > 0 && r * near > 3 ? 3 / near : r;
  return [out * cos(a * RAD), out * sin(a * RAD), h];
}));
/** The worm around z, with the middle of its thread at height 0 where it looks along x */
const worm = (wide: number, hand: 1 | -1): Formula => ({
  mesh: (off) => {
    const net = new Net(), count = Math.max(TWICE, 72 * Math.ceil(360 / spanOf(12, off / 2) / 72)), angles = Array.from({ length: count }, (_, i) => (360 * i) / count), pitch = 2 * PI, lean = Math.tan(20 * RAD);
    const half = (r: number) => (threadWidth(r) + wide) / 2, rows = angles.map((a): Vec[] => {
      const middle = (hand * pitch * a) / 360, radius = (z: number) => { const near = Math.abs(z - middle - pitch * Math.round((z - middle) / pitch)); return Math.max(7.5, Math.min(12, 10 + (half(10) - near) / lean)); };
      const corners = Array.from({ length: 13 }, (_, i) => middle + pitch * (i - 6)).flatMap((m): [number, number][] => [[7.5, m - half(7.5)], [12, m - half(12)], [12, m + half(12)], [7.5, m + half(7.5)]]).filter(([, z]) => Math.abs(z) < 18 - 1e-6);
      return [[radius(-18), -18], ...corners, [radius(18), 18]].map(([r, z]): Vec => [r * cos(a * RAD), r * sin(a * RAD), z]);
    });
    rows.forEach((row, i) => net.strip(row, rows[(i + 1) % count], (p) => p[2]));
    const low = turned(angles, [[3.95, -29], [3.95, -22], [5.5, -22], [5.5, -18]], 180), high = turned(angles, [[5.5, 18], [5.5, 22], [3.95, 22], [3.95, 36], [3.95, 36, true], [3.95, 50, true]], 180);
    net.tube([...low, rows.map((row) => row[0])]); net.tube([rows.map((row) => row[row.length - 1]), ...high]);
    net.fan([low[0][0], ...low[0].slice(1).reverse()]); net.fan(high[high.length - 1]);
    return net.done();
  },
});
/** The wheel around z, with a space between two teeth toward -y at the height of the worm */
const wormWheel = (twist: number): Formula => ({
  mesh: (off) => {
    const net = new Net(), width = (r: number) => toothAngle(24, 2, 0.2, r) / 2, base = 24 * cos(20 * RAD), side = [21.5, ...Array.from({ length: 7 }, (_, i) => base + ((26 - base) * i) / 6)];
    const shape = Array.from({ length: 24 }, (_, i) => 15 * i - 90 + 7.5).flatMap((middle): [number, number][] => [...side.map((r): [number, number] => [r, middle - width(r)]), [26, middle], ...[...side].reverse().map((r): [number, number] => [r, middle + width(r)]), [21.5, middle + 7.5]]);
    const steps = Math.max(2, Math.ceil(0.4 / off / 5)), rings = Array.from({ length: steps + 1 }, (_, i) => { const z = 11 + (10 * i) / steps; return shape.map(([r, a]): Vec => { const at = (a + twist * (z - 16)) * RAD; return [r * cos(at), r * sin(at), z]; }); });
    // the ends of the teeth join rings that have a place for each of theirs
    const angles = shape.map(([, a]) => a), low = turned(angles.map((a) => a - 5 * twist), [[3.95, 3.5], [3.95, 10.2], [5.5, 10.2], [5.5, 11]], 90), high = turned(angles.map((a) => a + 5 * twist), [[5.5, 21], [5.5, 21.8], [3.95, 21.8], [3.95, 33], [3.95, 33, true], [3.95, 45, true]], 90);
    net.tube([...low, ...rings, ...high]);
    net.fan([low[0][0], ...low[0].slice(1).reverse()]); net.fan(high[high.length - 1]);
    return net.done();
  },
});
/** Moves a mesh by a rule that keeps its shape and does not mirror it */
const placed = (shape: Formula, to: (p: Vec) => Vec): Formula => ({ mesh: (off) => { const from = shape.mesh(off), out = from.slice(); for (let i = 0; i < from.length; i += 3) out.set(to([from[i], from[i + 1], from[i + 2]]).map(Math.fround), i); return out; } });

type Grip = { gap?: number; lip?: number; under?: (x: number, z: number, depth: number) => Vec; hole?: number };
/** The two pieces of the grip. Both get the places of their shared faces from the same rule, so that these are the same */
function grip({ gap = 0, lip = 1, under = underGrip, hole = 70 }: Grip): Record<"body" | "pad", Formula> {
  /** The rim of the pad, seen from the front, and grown by some mm. All rims have the same number of places */
  const rim = (off: number, grown: number): [number, number][] => {
    const corner = 90 / Math.ceil(90 / spanOf(7, off / 2)), r = 6 + grown, long = Math.sqrt(8 * 330 * off), wide = Math.sqrt(8 * 18 * off);
    const side = (from: [number, number], to: [number, number], most: number) => { const n = Math.ceil(Math.hypot(to[0] - from[0], to[1] - from[1]) / most); return Array.from({ length: n }, (_, i): [number, number] => [from[0] + ((to[0] - from[0]) * i) / n, from[1] + ((to[1] - from[1]) * i) / n]); };
    const round = (x: number, z: number, from: number) => Array.from({ length: Math.round(90 / corner) }, (_, i): [number, number] => [x + r * cos((from + corner * i) * RAD), z + r * sin((from + corner * i) * RAD)]);
    return [...side([4 + r, 60], [4 + r, 94], long), ...round(4, 94, 0), ...side([4, 94 + r], [-4, 94 + r], wide), ...round(-4, 94, 90), ...side([-4 - r, 94], [-4 - r, 26], long), ...round(-4, 26, 180), ...side([-4, 26 - r], [4, 26 - r], wide), ...round(4, 26, 270), ...side([4 + r, 26], [4 + r, 60], long)];
  };
  /** Rings of places at a depth, from the rim in to a line up the middle, which is where the inside of the pad ends */
  const sheet = (edge: [number, number][], depth: number, off: number): Vec[][] => { const n = Math.ceil(11 / Math.sqrt(8 * 18 * off)); return Array.from({ length: n + 1 }, (_, i) => { const share = 1 - i / n; return edge.map(([x, z]) => under(x * share, 60 + (z - 60) * (1 - ((1 - share) * 10) / 40), depth)); }); };
  /** The faces under the rim of the pad: down the edge, out to the wider part, down again and over the back. They face away from the body */
  const inside = (off: number, wider: number) => {
    const walls = [under0(off, wider, 0), under0(off, wider, 1.8), ...(lip ? [under0(off, wider + lip, 1.8)] : []), ...sheet(rim(off, wider + lip), 3 + wider, off)];
    const net = new Net();
    net.tube(walls);
    return net;
  };
  const under0 = (off: number, grown: number, depth: number) => rim(off, grown).map(([x, z]) => under(x, z, depth));
  return {
    pad: { mesh: (off) => { const net = new Net(); net.tube(sheet(rim(off, 0), 0, off).reverse().map((ring) => ring.reverse())); net.take(inside(off, 0), true); return net.done(); } },
    body: { mesh: (off) => {
      const net = new Net(), step = 360 / (4 * Math.ceil(90 / spanOf(17, off / 2))), count = Math.round(360 / step), rows = 2 * Math.ceil(120 / Math.sqrt(8 * 330 * off) / 2), arc = Math.ceil(90 / spanOf(3, off));
      const columns = Array.from({ length: count }, (_, i) => { const a = i * step, low = endOfGrip(a, false), high = endOfGrip(a, true); return { a, low, high, z: (j: number) => low.z + ((high.z - low.z) * j) / rows }; });
      const node = (i: number, j: number) => { const c = columns[(i + count) % count]; return onGrip(c.a, c.z(j)).at; };
      /** The round of an end, from the flat to the side */
      const round = (top: boolean) => Array.from({ length: arc }, (_, k) => columns.map(({ low, high }): Vec => {
        const { middle, out } = top ? high : low, flat = top ? 1 : -1, whole = Math.acos(out[2] * flat), at = (whole * k) / arc;
        // the way out turns from straight up or down to that of the side
        const u = Math.sin(whole - at) / Math.sin(whole), v = Math.sin(at) / Math.sin(whole);
        return [middle[0] + 3 * v * out[0], middle[1] + 3 * v * out[1], middle[2] + 3 * (u * flat + v * out[2])];
      }));
      const ring = (j: number) => columns.map((_, i) => node(i, j)), low = round(false), high = round(true);
      net.tube([...low, ring(0)]); net.tube([ring(rows), ...high.reverse()]);
      net.fan(high[high.length - 1]);
      const file = (z: number) => { const n = Math.ceil(360 / spanOf(4, off)); return Array.from({ length: n }, (_, i): Vec => [4 * cos((2 * PI * i) / n), 2 + 4 * sin((2 * PI * i) / n), z]); };
      net.face([...low[0]].reverse(), [file(0)], ([x, y]) => [x, -y]); net.wall([...file(0)].reverse(), [...file(hole)].reverse()); net.fan([...file(hole)].reverse());
      // the grid of the side leaves out a window around the pad, and a strip joins that to the rim
      const beside = Array.from({ length: count / 4 }, (_, i) => i).find((i) => [20, 60, 100].every((z) => onGrip(i * step, z).at[0] > 10.6))!, below = Array.from({ length: rows }, (_, j) => j).filter((j) => node(0, j)[2] < 19 && node(beside, j)[2] < 19).pop()!, above = rows - below;
      for (let i = 0; i < count; i++) for (let j = 0; j < rows; j++) { const front = i < beside || i >= count - beside; if (!front || j < below || j >= above) net.quad(node(i, j), node(i + 1, j), node(i + 1, j + 1), node(i, j + 1)); }
      const window = [...Array.from({ length: rows / 2 - below }, (_, k) => node(beside, below + (rows / 2 - below) + k)), ...Array.from({ length: 2 * beside }, (_, k) => node(beside - k, above)), ...Array.from({ length: above - below }, (_, k) => node(-beside, above - k)), ...Array.from({ length: 2 * beside }, (_, k) => node(-beside + k, below)), ...Array.from({ length: rows / 2 - below }, (_, k) => node(beside, below + k))];
      const edge = under0(off, gap, 0), way = ([x, , z]: Vec) => (Math.atan2((z - 60) / 40, x / 10) + 2 * PI) % (2 * PI);
      const mark = (list: Vec[]) => { const ways = list.map(way); return new Map([...list.map((p, i): [Vec, number] => [p, i === 0 ? 0 : ways[i]])]); }, marks = new Map([...mark(window), ...mark(edge)]), end = (p: Vec): Vec => { const copy: Vec = [...p]; marks.set(copy, 2 * PI); return copy; };
      net.strip([...edge, end(edge[0])], [...window, end(window[0])], (p) => marks.get(p)!);
      // quads that bend are split in two, so the pad has to get the same triangles
      net.take(inside(off, gap));
      return net.done();
    } },
  };
}

type Vase = { depth?: (degrees: number, way: number) => number; inside?: (way: number) => [radius: number, height: number] };
/** The vase from its formula: up the outside with the picture, over the rim, down the inside, and both faces of the floor */
const vase = ({ depth = pictureDepth, inside }: Vase): Formula => ({
  mesh: (off) => {
    // a wave of the picture bends more than the vase itself, so it sets how far places may lie apart
    const net = new Net(), step = sqrt(8 * off * 8), count = 8 * Math.ceil((2 * PI * 30) / step / 8), angles = Array.from({ length: count }, (_, i) => (360 * i) / count);
    const ways = lines([0, SIDE, ...PICTURE, PICTURE[0] + 10, PICTURE[1] - 10], step), round = (r: number, z: number) => angles.map((a): Vec => [r * cos(a * RAD), r * sin(a * RAD), z]);
    const parallel = (way: number): [number, number] => { const { r, z, up } = onSide(way); return [r - 3 * cos(up), z - 3 * sin(up)]; }, hollow = inside ?? parallel;
    // the inside starts on the floor at z = 3 and ends in the rim at z = 100, wherever its line crosses these
    const line = ways.map(hollow), cross = (z: number): [number, number] => {
      let [low, high] = [-5, SIDE + 5];
      for (let i = 0; i < 60; i++) { const middle = (low + high) / 2; if (hollow(middle)[1] < z) low = middle; else high = middle; }
      return [hollow(low)[0], z];
    };
    const up = [cross(3), ...line.filter(([, z]) => z > 3.2 && z < 99.8), cross(100)].map(([r, z]) => round(r, z));
    const outside = ways.map((way) => angles.map((a) => underSide(a, way, depth(a, way))));
    net.fan([outside[0][0], ...outside[0].slice(1).reverse()]);
    net.tube([...outside, ...up.reverse()]);
    net.fan(up[up.length - 1]);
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
      backward: { what: "the numbers grow the other way around", caughtBy: ["points: digits", "points: sides of the strokes"] },
      "wrong digit": { what: "one digit lacks a stroke", caughtBy: ["points: digits", "points: sides of the strokes"] },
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
  "hose-elbow": model<"plain ellipse" | "shallow groove" | "left-hand thread" | "short thread" | "low thread" | "gap in the thread" | "late change">({
    build: (flaw) => {
      // an ellipse whose width and height are 4.8 mm larger lies closer than that beside its ends
      const larger = (bend: number, around: number): Vec => { const t = 2 * PI * around, u = 45 + (14.4 - bend / 18) * sin(t); return [45 - u * cos(bend * RAD), (14.4 + bend / 9) * cos(t), u * sin(bend * RAD)]; };
      return { part: elbow(flaw === "plain ellipse" ? { outside: larger } : flaw === "late change" ? { bend: (at) => (at * at) / 90 } : flaw === "shallow groove" ? { deep: 1.2 } : flaw === "left-hand thread" ? { hand: -1 } : flaw === "short thread" ? { turns: 3 } : flaw === "low thread" ? { tall: 0.7, crest: 1.3 } : flaw === "gap in the thread" ? { gap: [422, 466] } : {}) };
    },
    flaws: {
      "plain ellipse": { what: "the outside is an ellipse too, so the wall gets thin beside the ends of the oval", caughtBy: ["points: wall of the bend", "wall: part"] },
      "shallow groove": { what: "the groove is 0.4 mm too shallow", caughtBy: ["points: groove for the seal"] },
      "left-hand thread": { what: "the thread turns the other way", caughtBy: ["thread: part *"] },
      "short thread": { what: "the thread has three turns instead of four, in the middle of its place", caughtBy: ["thread: part *"] },
      "gap in the thread": { what: "the ridge of the thread is missing for an eighth of a turn", caughtBy: ["thread: part *"] },
      "low thread": { what: "the ridge of the thread is too low and too wide at its crest", caughtBy: ["thread: part near its crest"] },
      "late change": { what: "the channel changes its shape late in the bend instead of evenly", caughtBy: ["volume: part", "points: wall of the bend"] },
    },
  }),
  "step-drive": model<"short slots" | "round disk" | "small disk" | "dots the other way" | "sharp cover">({
    build: (flaw) => {
      const outline = (from: number, to: number, r = 8) => slide(plate(136, 100, r, from, to), 32, 0, 0), corners = ([[-29, -43], [-29, 43], [93, -43], [93, 43]] as const);
      const base = cut(join(outline(0, 4), rod(4, 10.6, [0, 0, 3]), rod(4, 10, [50, 0, 3]), ...corners.map(([x, y]) => rod(4.5, 13, [x, y, 3]))), ...corners.map(([x, y]) => rod(1.45, 11, [x, y, 6])));
      const cover = cut(outline(16, 19, flaw === "sharp cover" ? 1 : 8), ...corners.map(([x, y]) => rod(1.7, 5, [x, y, 15])), rod(7.4, 5, [0, 0, 15]), block([68, -7, 15], [79, 7, 20]));
      const end = flaw === "short slots" ? 26 : 24.6;
      const slot = join(rod(3.2, 8, [end, 0, 3]), block([end, -3.2, 3], [50, 3.2, 11])), around = (s: Shape, a: number) => slide(spin(s, a), 50, 0, 0);
      const wheel = cut(rod(43.3, 6, [50, 0, 4.4]), rod(4.2, 8, [50, 0, 3]), ...[0, 1, 2, 3, 4, 5].flatMap((i) => [around(slot, 30 + 60 * i), around(rod(19.4, 8, [50, 0, 3]), 60 * i)]), ...dotted(9.6, true).map(([x, y, z]) => rod(1.2, 2, flaw === "dots the other way" ? [x, -y, z] : [x, y, z])));
      const disk = rod(flaw === "small disk" ? 17.5 : 19, 6.4, [0, 0, 4.4]), hub = common(rod(7, 15.2, [0, 0, 10.8]), join(block([-8, -8, 10], [8, 8, 20]), block([-5, -8, 14], [5, 8, 26])));
      const crank = cut(join(flaw === "round disk" ? disk : cut(disk, rod(44, 8, [-50, 0, 3])), rod(5, 4, [0, 0, 10.8]), block([-25, -5, 10.8], [0, 5, 14.8]), rod(5, 4, [-25, 0, 10.8]), rod(3, 7, [-25, 0, 4.8]), hub), rod(4.2, 11, [0, 0, 3]));
      return { base, crank, wheel, cover };
    },
    flaws: {
      "short slots": { what: "the slots are too short for the pin", caughtBy: ["volume: wheel", "section: wheel", "points: slots", "free: one turn of the crank", "sunk: one turn after everything has dropped"] },
      "round disk": { what: "the disk of the crank has no room for the wheel to turn", caughtBy: ["volume: crank", "points: disk of the crank", "free: one turn of the crank", "sunk: one turn after everything has dropped"] },
      "small disk": { what: "the disk of the crank is too small to hold the wheel", caughtBy: ["bounds: crank", "volume: crank", "points: disk of the crank", "gap: disk in a hollow", "blocked: wheel is held just after its step", "blocked: wheel is held just before its step", "blocked: wheel is held as the pin leaves", "blocked: wheel is held as the pin comes"] },
      "sharp cover": { what: "the corners of the cover have a 1 mm radius, so they stand out over the base", caughtBy: ["points: corners of the cover"] },
      "dots the other way": { what: "the dots grow clockwise", caughtBy: ["points: dots", "holes: edges of the dots"] },
    },
  }),
  "spring-button": model<"even climb" | "even width" | "no flange" | "low post">({
    build: (flaw) => {
      const screws = (make: (at: Vec) => Shape, z: number) => [45, 135, 225, 315].map((a) => make([22.75 * cos(a * RAD), 22.75 * sin(a * RAD), z]));
      const post = flaw === "low post" ? 12 : 14, flange = flaw === "no flange" ? 13 : 18;
      return {
        base: cut(join(rod(27, 4), cut(rod(17.5, 3, [0, 0, 3]), rod(15.6, 5, [0, 0, 2])), rod(5, post - 3, [0, 0, 3])), ...screws((p) => rod(1.7, 6, p), -1), ...screws((p) => cone(4.4, 1.7, 2.7, p), -1)),
        spring: spring((t) => { const [r, z] = onSpring(t); return [flaw === "even width" ? 11 : r, flaw === "even climb" ? 5 * t : z]; }),
        button: join(round(rod(13, 13.2, [0, 0, 28.4]), 3, (m) => m[2] > 41), rod(flange, 3, [0, 0, 25.4]), rod(6.5, 3.4, [0, 0, 22])),
        housing: cut(rod(27, 27.6, [0, 0, 4]), rod(18.5, 25.6, [0, 0, 3]), rod(13.3, 6, [0, 0, 27]), ...screws((p) => rod(1.45, 11, p), 3)),
      };
    },
    flaws: {
      "even climb": { what: "the spring climbs evenly, so that it does not stand flat", caughtBy: ["volume: spring", "points: wire of the spring"] },
      "even width": { what: "all turns of the spring are equally wide", caughtBy: ["bounds: spring", "points: ends of the wire", "points: wire of the spring"] },
      "no flange": { what: "nothing keeps the button in the housing", caughtBy: ["bounds: button", "volume: button", "posts: flange", "line: flange under its rim", "blocked: button stays in"] },
      "low post": { what: "the post is too low, so the button goes down too far", caughtBy: ["bounds: base", "volume: base", "posts: post", "blocked: post stops the button"] },
    },
  }),
  "worm-box": model<"left-hand worm" | "straight teeth" | "no slack" | "closed top">({
    build: (flaw) => {
      const axis = (r: number, from: number, to: number) => rod(r, to - from, [from, -34, 16], [1, 0, 0]), bolts = [[-26, -51.5], [26, -51.5], [-26, 26], [26, 26]] as const;
      const half = (from: number, seat: number) => {
        const room = cut(rod(27.5, 13.01, [0, 0, from === 0 ? 3 : 15.99]), cut(rod(14, 7, [0, 0, seat]), rod(11.1, 7, [0, 0, seat])));
        return cut(slide(plate(64, 90, 6, from, from + 16), 0, -13, 0), room, axis(13, -19, 19), axis(6.5, -22, 22), axis(11.1, -29.1, -21.9), axis(11.1, 21.9, 29.1), axis(4.5, 29, 33), ...bolts.map(([x, y]) => rod(2.2, 40, [x, y, -4])));
      };
      const nut = (x: number, y: number) => prism([0, 1, 2, 3, 4, 5].map((i): [number, number] => [x + (7.2 / sqrt(3)) * cos((60 * i + 30) * RAD), y + (7.2 / sqrt(3)) * sin((60 * i + 30) * RAD)]), -1, 5.4), top = half(16, 22);
      return {
        bottom: cut(half(0, 3), ...bolts.map(([x, y]) => nut(x, y))),
        top: cut(top, ...bolts.map(([x, y]) => rod(4, 6, [x, y, 26.6])), ...(flaw === "closed top" ? [] : [rod(4.5, 5, [0, 0, 28])])),
        // the axis of the worm runs along x, and what looked along x now looks at the wheel
        worm: placed(worm(flaw === "no slack" ? 0.5 : 0, flaw === "left-hand worm" ? -1 : 1), ([x, y, z]) => [z, x - 34, y + 16]),
        wheel: wormWheel(flaw === "straight teeth" ? 0 : 0.1 / 24 / RAD),
      };
    },
    flaws: {
      "left-hand worm": { what: "the thread turns the other way", caughtBy: ["thread: worm at *", "gap: teeth of worm and wheel", "free: one turn of the worm"] },
      "straight teeth": { what: "the teeth of the wheel do not lean", caughtBy: ["teeth: wheel", "gap: teeth of worm and wheel", "free: one turn of the worm"] },
      "no slack": { what: "the thread fills the spaces of the wheel", caughtBy: ["volume: worm", "thread: worm at *", "gap: teeth of worm and wheel", "free: one turn of the worm"] },
      "closed top": { what: "the shaft of the wheel has no way out", caughtBy: ["tunnels: top", "holes: way of the wheel's shaft", "free: one turn of the worm"] },
    },
  }),
  "tool-grip": model<"gap around the pad" | "no lip" | "thick straight back" | "short hole">({
    build: (flaw) => grip(flaw === "gap around the pad" ? { gap: 0.2 } : flaw === "no lip" ? { lip: 0 } : flaw === "thick straight back" ? { under: (x, z, depth) => { const [, y] = underGrip(x, z, 0); return [x, y + depth, z]; } } : flaw === "short hole" ? { hole: 60 } : {}),
    flaws: {
      "gap around the pad": { what: "the room for the pad is 0.2 mm too large on all sides", caughtBy: ["seam: pad in the body"] },
      "no lip": { what: "nothing holds the pad in the handle", caughtBy: ["volume: pad", "points: wider part of the pad"] },
      "thick straight back": { what: "the thickness of the pad is measured along y", caughtBy: ["volume: pad", "points: pad", "points: edge of the pad", "points: wider part of the pad"] },
      "short hole": { what: "the hole for the file is too short", caughtBy: ["holes: hole for the file", "line: depth of the hole"] },
    },
  }),
  "sensor-housing": model<"sharp inside" | "short posts" | "slot missing" | "small hooks">({
    build: (flaw) => {
      const domed = (grown: number, rounding: number, from: number) => { const s = common(plate(90 - 2 * grown, 60 - 2 * grown, 12 - grown, from, 60), ball(150 - grown, [0, 0, -110])); return rounding ? round(s, rounding, ([, , z]) => z > 28) : s; };
      const inner = domed(2, flaw === "sharp inside" ? 0 : 4, -1), low = flaw === "short posts" ? 8 : 6;
      const stands = [[-32, -18], [-32, 18], [32, -18], [32, 18]] as const, vents = [-15, -10, -5, 0, 5, 10, 15].slice(flaw === "slot missing" ? 1 : 0), out = flaw === "small hooks" ? 0.2 : 1.5;
      const vent = (x: number) => slide(plate(2.5, 30, 1.249, 30, 45), x, 0, 0), hook = (x: number, side: number) => prismX([[27.7, 14], [27.7 + out, 14], [27.7 + out, 15], [27.7, 17.5], [26.3, 17.5], [26.3, -1], [27.7, -1]].map(([y, z]): [number, number] => [y * side, z]), x - 4, x + 4);
      const room = cut(inner, ...stands.map(([x, y]) => rod(3.5, 40, [x, y, low])));
      return {
        housing: cut(domed(0, 6, 0), room, ...stands.map(([x, y]) => rod(1.25, 11, [x, y, 5])), ...vents.map(vent), ...[-20, 20].flatMap((x) => [-1, 1].map((side) => block([x - 4.3, Math.min(side * 27.5, side * 31), 13.8], [x + 4.3, Math.max(side * 27.5, side * 31), 18])))),
        plate: join(plate(90, 60, 12, -2.6, -0.2), plate(85.4, 55.4, 9.7, -1, 1.4), ...[-20, 20].flatMap((x) => [-1, 1].map((side) => hook(x, side)))),
      };
    },
    flaws: {
      "sharp inside": { what: "the edge is rounded on the outside only, so its wall is thin", caughtBy: ["volume: housing", "points: rounded edge"] },
      "short posts": { what: "the posts are 2 mm too short", caughtBy: ["posts: posts", "holes: screw holes", "points: ends of the posts and of their holes"] },
      "slot missing": { what: "one slot is missing", caughtBy: ["tunnels: housing", "points: slots", "points: round ends of the slots"] },
      "small hooks": { what: "the hooks are too small to hold the plate", caughtBy: ["line: hooks at *", "line: slant of the hooks at *", "line: width of the hooks at *", "line: height of the hook at *", "blocked: plate holds"] },
    },
  }),
  "picture-vase": model<"mirrored" | "raised" | "straight inside" | "open at the back" | "faded too far" | "measured level">({
    build: (flaw) => ({ part: vase(
      flaw === "mirrored" ? { depth: (a, way) => pictureDepth(-a, way) }
      : flaw === "raised" ? { depth: (a, way) => -pictureDepth(a, way) }
      : flaw === "straight inside" ? { inside: (way) => [14.5, (100 * way) / SIDE] }
      : flaw === "open at the back" ? { depth: (a, way) => pictureDepth(a, way) * Math.min(1, Math.abs(a - 180) / 12) }
      : flaw === "faded too far" ? { depth: (a, way) => pictureDepth(a, way) * Math.min(1, (way - PICTURE[0]) / 20, (PICTURE[1] - way) / 20) }
      : flaw === "measured level" ? { depth: (a, way) => pictureDepth(a, way) * cos(onSide(way).up) }
      : {}) }),
    flaws: {
      mirrored: { what: "the picture is mirrored", caughtBy: ["points: picture"] },
      raised: { what: "the picture stands out of the wall", caughtBy: ["bounds: part", "volume: part", "points: picture", "line: through the belly *"] },
      "straight inside": { what: "the inside is a straight hole, so the wall is thick at the belly", caughtBy: ["volume: part", "points: inside of the wall", "line: through the belly *"] },
      "open at the back": { what: "the picture does not close: it fades out before it meets itself", caughtBy: ["bounds: part", "volume: part", "points: picture", "line: through the belly at 0°"] },
      "faded too far": { what: "the picture fades over 20 mm at its edges", caughtBy: ["volume: part", "points: picture"] },
      "measured level": { what: "the depth is measured level, so the picture is too shallow where the side leans", caughtBy: ["volume: part", "points: picture"] },
    },
  }),
};
