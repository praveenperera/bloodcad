import type { Vec } from "../vec.ts";
import { add, scale } from "../vec.ts";
import { belly, BOSSES, caseIn, caseOut, CUT, EARS, FACE_HOLES, FISH, handle, inHand, inTrack, JOINTS, leans, onBelly, onFace, onSpine, onTrack, OPENINGS, POSTS, spiral, TILTED, TUBE } from "../targets/level7.ts";
import { ball, block, brep, common, cone, cut, flip, join, model, plate, prism, prismX, prismY, ridge, ring, rod, round, slide, spin, type Shape } from "./kit.ts";

const { unwrap } = brep;
const { cos, sin, sqrt, tan, hypot, atan2, max, PI } = Math;
const RAD = PI / 180;
type Flat = [x: number, y: number];
const polar = (r: number, degrees: number, [x, y]: readonly [number, number] = [0, 0]): Flat => [x + r * cos(degrees * RAD), y + r * sin(degrees * RAD)];
const steps = (count: number): number[] => Array.from({ length: count + 1 }, (_, i) => i / count);
const wire = (...edges: Shape[]): Shape => unwrap(brep.wire(edges));
const lines = (points: Vec[]): Shape => wire(...points.map((p, i) => brep.line(p, points[(i + 1) % points.length])));
const smooth = (points: Vec[]): Shape => unwrap(brep.interpolateCurve(points));
const loft = (wires: Shape[], ruled = false): Shape => unwrap(brep.loft(wires, { ruled }));
const raise = (outline: Shape, height: number): Shape => unwrap(brep.extrude(unwrap(brep.face(outline)), height));

// ---- the clamp

type Clamp = { taper?: number; bar?: number; gap?: number; stop?: number; open?: number };
const clamp = ({ taper = 1.5, bar: end = 80, gap = 0.4, stop = -4.2, open = 0 }: Clamp) => {
  const { A, B, C, D } = JOINTS;
  const pin = ([x, y]: readonly [number, number], grown: number, over = 0) => {
    if (!taper) return rod(9.5 + grown, 8 + 2 * over, [x, y, -over]);
    const wide = 9.5 - taper + grown, thick = 9.5 + grown, slope = (thick - wide) / 4;
    return join(cone(wide - slope * over, thick, 4 + over, [x, y, -over]), cone(thick, wide - slope * over, 4 + over, [x, y, 4]));
  };
  const bar = (p: readonly [number, number], degrees: number, long: number, wide: number) => slide(spin(block([0, -wide / 2, 0], [long, wide / 2, 8]), degrees), p[0], p[1], 0);
  const socket = (name: keyof typeof JOINTS) => {
    const [x, y] = JOINTS[name], [from, to] = OPENINGS[name], wedge = prism([[x, y], ...steps(6).map((t) => polar(16, from + open + (to - from - 2 * open) * t, [x, y]))], -1, 9);
    return { solid: rod(13, 8, [x, y, 0]), room: [pin(JOINTS[name], gap, 1), common(wedge, rod(13, 10, [x, y, -1]))] };
  };
  const between = (names: readonly (keyof typeof JOINTS)[], ...bars: Shape[]) => { const sockets = names.map(socket); return cut(join(sockets[0].solid, sockets[1].solid, ...bars), ...sockets.flatMap((s) => s.room)); };
  return [
    join(block([-50, -30, 0], [end, -18, 8]), block([-50, -20, 0], [-30, -8, 8]), block([28, -20, 0], [36, stop, 8]), ...[A, D].flatMap((p) => [block([p[0] - 3, -20, 0], [p[0] + 3, 0, 8]), pin(p, 0)])),
    between(["A", "B"], bar(A, 90, 30, 8), bar(A, 156, 50, 10)),
    join(bar(B, 0, 48, 6), pin(B, 0), pin(C, 0)),
    between(["C", "D"], bar(C, atan2(D[1] - C[1], D[0] - C[0]) / RAD, hypot(D[0] - C[0], D[1] - C[1]), 8), bar(D, 0, 60, 10)),
  ];
};

// ---- the blower

type Blower = { grows?: (degrees: number) => number; blades?: "straight" | "other way"; inlet?: "straight"; posts?: number; pipe?: "round" };
const blower = ({ grows = spiral, blades, inlet, posts: wide = 4, pipe }: Blower) => {
  // the last place of the spiral is not the first one again
  const at = (a: number) => (a === 360 ? 2 * grows(359) - grows(358) : grows(a)), slope = (at(359) - at(1)) / 358 / RAD;
  const spiralTo = (off: number): Shape => {
    const places = steps(60).map((t): Vec => { const a = 360 * t, r = at(a), n = hypot(r, slope), c = cos(a * RAD), s = sin(a * RAD); return [r * c + (off * (r * c + slope * s)) / n, r * s + (off * (r * s - slope * c)) / n, 0]; });
    return slope ? wire(smooth(places), brep.line(places[60], places[0])) : wire(brep.circle(at(0) + off));
  };
  const posts = (r: number, from: number, to: number) => EARS.map(([x, y]) => rod(r, to - from, [x, y, from]));
  const outline = (from: number, to: number, end: number, post = 4) => join(slide(raise(spiralTo(2.4), to - from), 0, 0, from), block([20.6, 0, from], [47.4, end, to]), block([20.6, -2, from], [44, 1, to]), rod(2.4, to - from, [45, 0, from]), ...posts(post, from, to));
  const room = join(slide(raise(spiralTo(0), 30), 0, 0, 2.4), block([23, 0, 2.4], [45, 50.01, 33]));
  // a cut across the pipe: a square whose corners have a radius
  const across = (y: number, half: number, r: number) => {
    const flat = half - r, p = (x: number, z: number): Vec => [34 + x, y, 13.4 + z], q = r * sqrt(0.5);
    return wire(...([[1, 1], [-1, 1], [-1, -1], [1, -1]] as const).flatMap(([i, j], k) => {
      const one = p(i * (k % 2 ? flat : half), j * (k % 2 ? half : flat)), two = p(i * (k % 2 ? half : flat), j * (k % 2 ? flat : half)), [m, n] = ([[-1, 1], [-1, -1], [1, -1], [1, 1]] as const)[k];
      return [brep.threePointArc(one, p(i * (flat + q), j * (flat + q)), two), brep.line(two, k % 2 ? p(m * half, n * flat) : p(m * flat, n * half))];
    }));
  };
  const turning = (half: number, from: number, to: number) => join(loft([across(50, half, pipe ? half * 0.999 : 0.004), across(75, half, half * 0.9995)], true), rod(half, to - 75, [34, 75, 13.4], [0, 1, 0]));
  const solid = join(common(outline(0, 24.4, 50), block([-60, -60, -1], [60, 50, 30])), turning(13.4, 50, 95));
  const lipped = (r: number, off: number) => (z: number): number => (inlet ? r : 28 - sqrt((10 - off) ** 2 - (z - 24.4) ** 2));
  const mouth = (r: (z: number) => number, from: number, to: number) => rounded(r, from, to);
  const blade = (i: number) => {
    const all = 24, shape = blades === "straight" ? block([10, -0.8, 5], [32, 0.8, 22.4]) : common(cut(rod(20.8, 17.4, [all, 0, 5]), rod(19.2, 20, [all, 0, 4])), blades === "other way" ? block([0, -30, 0], [40, 0, 30]) : block([0, 0, 0], [40, 30, 30]));
    return spin(common(shape, cut(rod(30, 30), rod(12, 40, [0, 0, -5]))), 40 * i);
  };
  return {
    housing: cut(solid, room, turning(11, 50, 95), ...posts(1.45, 12.4, 25), rod(5, 5, [0, 0, -1]), ...[45, 135, 225, 315].map((a) => rod(1.6, 5, [...polar(12.5, a), -1]))),
    cover: cut(join(common(outline(24.4, 26.8, 50, wide), block([-60, -60, 20], [60, 49.8, 30])), mouth(lipped(20, 2), 24.4, 31)), mouth(lipped(18, 0), 24.4, 31), ...posts(1.7, 24, 27)),
    wheel: cut(join(rod(30, 2, [0, 0, 3.4]), rod(7, 15, [0, 0, 5]), ...Array.from({ length: 9 }, (_, i) => blade(i))), common(rod(2.5, 20, [0, 0, 2]), block([-5, -5, 0], [2, 5, 30]))),
  };
};
/** What turns around z below a curve that gives the distance from the axis by the height */
const rounded = (r: (z: number) => number, from: number, to: number): Shape => {
  const place = (z: number): Vec => [r(z), 0, z], middle = r((from + to) / 2), edge = Math.abs(r(from) + r(to) - 2 * middle) < 1e-9 ? brep.line(place(from), place(to)) : brep.threePointArc(place(from), place((from + to) / 2), place(to));
  return unwrap(brep.revolve(unwrap(brep.face(wire(edge, brep.line(place(to), [0, 0, to]), brep.line([0, 0, to], [0, 0, from]), brep.line([0, 0, from], place(from))))), { axis: [0, 0, 1], at: [0, 0, 0] }));
};

// ---- the jar

type Jar = { fish?: "mirrored" | "flat"; starts?: number; dome?: "flat"; grooves?: number; straight?: boolean };
const jar = ({ fish, starts = 2, dome, grooves = 70, straight }: Jar) => {
  /** The bulge of an arc of 10 mm between two places of the drawing */
  const arc = ([a, b]: readonly [number, number], [c, d]: readonly [number, number], count: number): Flat[] => {
    const half = hypot(c - a, d - b) / 2, off = sqrt(100 - half * half), n: Flat = [-(d - b) / (2 * half), (c - a) / (2 * half)], middle: Flat = [(a + c) / 2 + off * n[0], (b + d) / 2 + off * n[1]], first = atan2(b - middle[1], a - middle[0]);
    let turn = atan2(d - middle[1], c - middle[0]) - first;
    turn -= 2 * PI * Math.round(turn / (2 * PI));
    return steps(count).slice(0, -1).map((t) => [middle[0] + 10 * cos(first + turn * t), middle[1] + 10 * sin(first + turn * t)]);
  };
  const outline: Flat[] = [...arc(FISH[0], FISH[1], 16), ...[1, 2, 3, 4].map((i): Flat => [...FISH[i]]), ...arc(FISH[5], FISH[0], 16)], eye = steps(24).slice(1).map((t) => polar(1.1, 360 * t, [5.5, 7]));
  /** Everything that lies straight above or below an outline on the belly. Its walls are straight along the way out, so two cuts give them all */
  const rays = (list: Flat[]): Shape => loft([32, 41].map((x) => lines(list.map(([a, b]): Vec => {
    const u = (fish === "mirrored" ? -1 : 1) * (a - 12), v = 8 - b;
    const p = onBelly(u, v, 0), q = onBelly(u, v, 1), t = (x - p[0]) / (q[0] - p[0]);
    return add(p, scale(add(q, scale(p, -1)), t));
  }))), true);
  const threads = (o: { radius: number; from: number; inward?: boolean }) => Array.from({ length: starts }, (_, i) => spin(ridge({ pitch: 8, height: 8, depth: 1.2, root: 3.2, crest: 0.8, ...o }), 180 * i));
  const side = (z: number, off: number) => (straight ? 28 + off + (10 * Math.min(z, 70 - z)) / 35 : belly(z, off));
  const around = (off: number, from: number, to: number) => (straight ? join(cone(side(from, off), side(35, off), 35 - from, [0, 0, from]), cone(side(35, off), side(to, off), to - 35, [0, 0, 35])) : rounded((z) => belly(z, off), from, to));
  // the inside narrows at 45° from where it leaves the belly
  let meets = 60;
  for (let i = 0; i < 60; i++) meets -= side(meets, -3) - (85 - meets);
  const inside = join(around(-3, 4, meets), cone(85 - meets, 19, 66 - meets, [0, 0, meets]), rod(19, 25, [0, 0, 66]));
  const shape = cut(rays(outline), rays(eye)), above = common(shape, fish === "flat" ? block([30, -20, 20], [39, 20, 50]) : straight ? rounded((z) => side(35, 1), 20, 50) : rounded((z) => belly(z, 1), 20, 50));
  const cap = (r: number, from: number, to: number) => common(ball(r, [0, 0, 69]), rod(60, to - from, [0, 0, from]));
  const body = join(rod(28, 19.6, [0, 0, 70.4]), dome ? rod(28, 13, [0, 0, 90]) : cap(35, 90, 110), ball(7, [0, 0, 108]));
  return {
    jar: cut(join(around(0, 0, 70), above, rod(22, 18.5, [0, 0, 69.5]), ...threads({ radius: 22, from: 75.6 })), inside),
    lid: join(cut(body, common(rod(23.5, 40, [0, 0, 70]), cap(31, 60, 110)), ...ring(18, () => rod(2.5, 86 - grooves, [29.5, 0, grooves]))), ...threads({ radius: 23.5, from: 73.6, inward: true })),
  };
};

// ---- the holder

type Holder = { rounded?: boolean; upright?: boolean; turned?: number; nut?: number; seat?: number };
const holder = ({ rounded: soft = true, upright = false, turned = 0, nut = 0, seat = 11 }: Holder) => {
  const { middle, n, u } = TILTED, lean = Math.acos(n[2]) / RAD, tilt = (s: Shape) => brep.translate(spin(s, lean, u), middle), [x, y, z] = TUBE;
  const screws = [-22, 22].map((side): Flat => [x, y + side]), around = (r: number, half: number) => rod(r, 2 * half, [x - half, y, z], [1, 0, 0]);
  const saddle = join(around(16, 15), block([x - 7, y - 28, z - 8.5], [x + 7, y + 28, z + 8.5])), half = (up: boolean) => common(saddle, up ? block([x - 30, y - 30, z + 0.5], [x + 30, y + 30, z + 30]) : block([x - 30, y - 30, z - 30], [x + 30, y + 30, z - 0.5]));
  const collar = cut(rod(15, 5, [0, 0, 6]), brep.torus(15, 5, { at: [0, 0, 11] }), cut(rod(20, 6, [0, 0, 6]), rod(15, 8, [0, 0, 5])));
  const stem = upright ? rod(10, z - middle[2], [middle[0], middle[1], middle[2]]) : tilt(rod(10, 38));
  const foot = tilt(join(rod(32, 6), rod(5.9, 5, [0, 0, -4]), ...(soft ? [collar] : [])));
  const down = (r: number, from: number, to: number) => FACE_HOLES.map((a) => rod(r, to - from, onFace(26, a + turned, from), n));
  const hexagon = ([a, b]: Flat) => prism([0, 1, 2, 3, 4, 5].map((i) => polar(7.2 / sqrt(3), 60 * i + 30 + nut, [a, b])), z - 20, z - 5.1);
  const above = block([x - 40, y - 40, z - 0.5], [x + 40, y + 40, z + 40]);
  return {
    holder: cut(join(cut(stem, above), foot, half(false)), around(seat, 40), ...down(2.2, -1, 7), ...down(4, 3, 7), ...screws.map(([a, b]) => rod(2.2, 9, [a, b, z - 8.6])), ...screws.map(hexagon).map((s) => common(s, block([-100, -100, z - 8.5], [100, 100, z])))),
    cap: cut(half(true), around(seat, 40), ...screws.map(([a, b]) => rod(2.2, 12, [a, b, z]))),
  };
};

// ---- the track

type Track = { lean?: number; holes?: "level"; posts?: "long" };
const track = ({ lean = 1, holes, posts }: Track) => {
  const LONG = 300 + 50 * PI, HALF = LONG / 2, at = (s: number, w: number, h: number): Vec => {
    const { at: middle, left } = onTrack(s), a = leans(s) * lean * RAD;
    return add(middle, add(scale(left, w * cos(a) + h * sin(a)), [0, 0, h * cos(a) - w * sin(a)]));
  };
  const cross = (s: number) => {
    const p = (w: number, h: number) => at(s, w, h), corners = [p(9, 0), p(9, 4), p(18, 4), p(18, -12), p(-18, -12), p(-18, 4), p(-9, 4), p(-9, 0)];
    return wire(brep.threePointArc(corners[7], p(0, -9), corners[0]), ...corners.slice(1).map((c, i) => brep.line(corners[i], c)));
  };
  const piece = (from: number, to: number) => (onTrack(from).way[0] === onTrack(to).way[0] ? loft([cross(from), cross(to)], true) : loft(steps(Math.round((to - from) / 5)).map((t) => cross(from + (to - from) * t))));
  const third = 100 * 30 * RAD, post = (s: number) => { const [x, y, z] = onTrack(s).at; return [rod(20, 4, [x, y, 0]), rod(7, z - (posts ? 4 : 10), [x, y, 0])]; };
  const drill = (back: number) => [1, -1].map((side) => rod(2.6, 8.2, add(holes ? add(onTrack(HALF).at, add(scale(CUT.left, 13 * side), [0, 0, -4])) : inTrack(HALF, 13 * side, -4), scale(CUT.way, -8.2 * back)), CUT.way));
  return {
    upper: cut(join(piece(0, 150), piece(150, 150 + third), piece(150 + third, HALF), ...post(POSTS[0]), ...post(POSTS[1])), ...drill(1)),
    lower: cut(join(piece(HALF, LONG - 150 - third), piece(LONG - 150 - third, LONG - 150), piece(LONG - 150, LONG), ...post(POSTS[2]), ...post(POSTS[3])), ...drill(0)),
    pin: rod(2.5, 16, [0, -60, 0]),
  };
};

// ---- the case

type Case = { lean?: number; soft?: boolean; beside?: "bare"; edge?: "sharp"; vents?: number; lip?: number };
const meterCase = ({ lean = 3, soft = true, beside, edge, vents = 0, lip = 0.25 }: Case) => {
  /** Everything within some distance of the flat rectangle, from one height to another */
  const around = (off: (z: number) => number, from: number, to: number) => {
    return loft([from, to].map((z) => wire(...edgesOf(off(z), z))), true);
  };
  const edgesOf = (r: number, z: number) => ([[26, 56, 0], [-26, 56, 90], [-26, -56, 180], [26, -56, 270]] as const).flatMap(([x, y, a]) => {
    const p = (b: number, [i, j]: readonly number[] = [x, y]): Vec => [...polar(r, b, [i, j] as Flat), z], next = ([[-26, 56], [-26, -56], [26, -56], [26, 56]] as const)[a / 90];
    return [brep.threePointArc(p(a), p(a + 45), p(a + 90)), brep.line(p(a + 90), p(a + 90, next))];
  });
  const slope = tan(lean * RAD), out = (z: number) => 14 + z * slope, within = (z: number) => out(z) - 2.4 / cos(lean * RAD);
  const outer = round(around(out, 0, 34), 6, ([, , z]) => z < 0.01), hollow = around(within, 2.4, 34), inner = edge ? hollow : round(hollow, 3.6, ([, , z]) => z < 2.41);
  const ribs = [block([-50, -21, 1.2], [50, -19, 12]), block([-50, 19, 1.2], [50, 21, 12]), block([-1, -20, 1.2], [1, 20, 12])], bosses = (r: number, from: number, to: number) => BOSSES.map(([x, y]) => rod(r, to - from, [x, y, from]));
  // the room without its ribs and posts, so that its edges are those that get a round
  const room = cut(inner, ...ribs, ...bosses(4, 1.2, 30)), slots = [-12, -6, 0, 6, 12].slice(vents).flatMap((y) => [-60, 30].map((x) => block([x, y - 1.25, -1], [x + 30, y + 1.25, 16])));
  const lipOut = (z: number) => within(z) - lip, top = around(() => out(34), 34, 37);
  const all = (e: Shape, is: (p: Vec) => boolean) => [0.02, 0.3, 0.5, 0.7, 0.98].every((t) => is(brep.curvePointAt(e, t) as Vec)), near = (a: number, b: number) => Math.abs(a - b) < 0.02;
  const rib = (_: Vec, e: Shape) => all(e, ([x, y]) => near(Math.abs(Math.abs(y) - 20), 1) || (near(Math.abs(x), 1) && Math.abs(y) < 19.02)) && !all(e, ([, , z]) => z > 11.98);
  const post = (_: Vec, e: Shape) => BOSSES.some(([a, b]) => a < 0 && all(e, ([x, y]) => near(hypot(x - a, y - b), 4))) && !all(e, ([, , z]) => z > 29.98);
  // the kernel can round the posts on the left only, so that half gives the other one too
  const eased = () => { const half = common(round(round(room, 2, rib), 2, post), block([-60, -90, 0], [0, 90, 40])); return join(half, flip(half, [1, 0, 0])); };
  // takes the round between a post and the end wall away, without cutting into either
  const bare = () => BOSSES.map(([x, y]) => { const [i, j] = [Math.sign(x), Math.sign(y)], one = [i * 29, j * 66.1], two = [i * 30.4, j * 67.4]; return block([Math.min(one[0], two[0]), Math.min(one[1], two[1]), 14], [Math.max(one[0], two[0]), Math.max(one[1], two[1]), 28]); });
  return {
    case: cut(outer, soft ? eased() : room, ...(beside ? bare() : []), ...bosses(1.45, 8, 31), ...slots),
    lid: cut(join(round(top, 2, ([, , z]) => z > 36.99), cut(around(lipOut, 31, 34), around((z) => lipOut(z) - 1.6, 30, 35)), ...bosses(4, 30.2, 34).map((s) => common(s, around(lipOut, 30, 34)))),
    block([-22, 19, 33], [22, 45, 38]), loft([35.5, 37].map((z) => { const w = z - 35.5; return lines([[-22 - w, 19 - w, z], [22 + w, 19 - w, z], [22 + w, 45 + w, z], [-22 - w, 45 + w, z]]); }), true),
    ...[-16, 0, 16].flatMap((x) => [4, -10, -24, -38].map((y) => rod(4.5, 5, [x, y, 33]))), ...bosses(1.7, 30, 38), ...BOSSES.map(([x, y]) => cone(1.7, 3.4, 1.7, [x, y, 35.3]))),
  };
};

// ---- the handle

type Hand = { fingers?: number; end?: "flat"; gap?: number; bar?: number };
const hand = ({ fingers = 1.5, end, gap = 0, bar: along = 110 }: Hand) => {
  const SPINE = 160, LONG = 40 * PI, turned = (outline: Shape, from: number, to: number) => spin(unwrap(brep.revolve(unwrap(brep.face(outline)), { axis: [0, 1, 0], at: [0, 0, -SPINE], angle: (to - from) / SPINE })), from / SPINE / RAD, [0, 1, 0], [0, 0, -SPINE]);
  const cross = (s: number) => {
    const { side, over, under } = handle(s), extra = ((fingers - 1.5) * -cos(8 * PI * Math.min(1, s / LONG))) * (side / (11 + 3 * (2 * Math.min(1, s / LONG) - 1) ** 2));
    return wire(unwrap(brep.interpolateCurve(steps(48).slice(1).map((t) => { const a = 2 * PI * t; return inHand(s, side * cos(a), sin(a) * (sin(a) > 0 ? over : under + extra)); }), { periodic: true })));
  };
  const hexagon = (r: number) => lines([0, 1, 2, 3, 4, 5].map((i): Vec => [0, ...polar(r / cos(30 * RAD), 60 * i)] as Vec));
  const half = (side: number, over: number, under: number) => wire(smooth(steps(24).map((t) => [0, side * cos(PI * t), over * sin(PI * t)])), smooth(steps(24).map((t) => [0, -side * cos(PI * t), -under * sin(PI * t)])));
  const { at: tip } = onSpine(LONG + 10), body = loft(steps(32).map((t) => cross(LONG * t)));
  const cap = unwrap(brep.loft([0, 15, 30, 45, 60, 70, 78, 84].map((a) => cross(LONG + 10 * sin(a * RAD))), { ruled: false, endPoint: tip } as any));
  const bar = (r: number) => turned(hexagon(r), 0, along), pins = [8, 18].map((x) => rod(1.6, 60, [x, -30, 0], [0, 1, 0]));
  return {
    core: cut(join(bar(7), turned(half(17, 15, 15.5), -4, 0)), block([-6, -1.1, -4], [24, 1.1, 4]), ...pins),
    skin: cut(end ? body : join(body, cap), bar(7 + gap), ...pins),
  };
};

export const level7 = {
  "lock-clamp": model<"straight pins" | "short bar" | "short stop" | "tight joints" | "small openings">({
    build: (flaw) => ({ part: clamp(flaw === "straight pins" ? { taper: 0 } : flaw === "short bar" ? { bar: 78.5 } : flaw === "short stop" ? { stop: -6 } : flaw === "tight joints" ? { gap: 0.2 } : flaw === "small openings" ? { open: 14 } : {}) }),
    flaws: {
      "straight pins": { what: "the pins are as wide at their ends as halfway up, so everything falls apart", caughtBy: ["volume: base", "volume: link", "volume: arm", "volume: lever", "points: pins of the base", "points: pins of the link", "points: holes of the sockets", "gap: joint of *", "blocked: arm cannot leave the base", "blocked: lever cannot leave the base", "blocked: link cannot leave the arm", "blocked: link cannot leave the lever", "sunk: closing with loose joints"] },
      "short bar": { what: "the bar of the base ends 1.5 mm early", caughtBy: ["points: ends of the bar of the base"] },
      "short stop": { what: "the stop ends too low, so the lever goes on too far", caughtBy: ["line: stop", "blocked: stop holds the lever"] },
      "tight joints": { what: "the joints have half of the gap, so they print as one piece", caughtBy: ["volume: arm", "volume: lever", "points: pins of the base", "points: pins of the link", "points: holes of the sockets", "gap: joint of *", "free: closing"] },
      "small openings": { what: "the sockets reach farther around their pins, so the necks hit them", caughtBy: ["clean", "volume: arm", "volume: lever", "section: all parts at z = *", "points: openings of the sockets", "gap: joint of *", "free: closing", "sunk: closing with loose joints", "wall: part"] },
    },
  }),
  blower: model<"round room" | "straight blades" | "blades the other way" | "plain inlet" | "thin posts" | "round pipe">({
    build: (flaw) => blower(flaw === "round room" ? { grows: () => 39 } : flaw === "straight blades" ? { blades: "straight" } : flaw === "blades the other way" ? { blades: "other way" } : flaw === "plain inlet" ? { inlet: "straight" } : flaw === "thin posts" ? { posts: 3.4 } : flaw === "round pipe" ? { pipe: "round" } : {}),
    flaws: {
      "round room": { what: "the room is a circle around the wheel", caughtBy: ["bodies: housing", "bodies: cover", "volume: housing", "volume: cover", "section: housing", "section: floor", "points: spiral wall", "points: outside of the spiral wall", "line: way out", "points: tongue between room and way out"] },
      "straight blades": { what: "the blades stand straight away from the axis", caughtBy: ["volume: wheel", "section: wheel", "points: blades"] },
      "blades the other way": { what: "the blades bend the other way", caughtBy: ["points: blades"] },
      "plain inlet": { what: "the inlet is a straight pipe", caughtBy: ["volume: cover", "points: inlet", "points: outside of the lip", "line: height of the lip"] },
      "thin posts": { what: "the cover is narrower around its screws than the posts of the housing", caughtBy: ["points: posts for screws of the cover"] },
      "round pipe": { what: "the pipe is round right from its start", caughtBy: ["tunnels: housing", "volume: housing", "section: floor", "points: pipe inside at y = 50.5", "points: pipe outside at y = 55", "points: pipe inside at y = 55", "points: pipe outside at y = 62.5", "points: pipe inside at y = 62.5", "points: pipe outside at y = 70", "points: pipe inside at y = 70", "points: pipe outside at y = 74"] },
    },
  }),
  "fish-jar": model<"mirrored fish" | "flat fish" | "single thread" | "straight belly" | "flat top" | "short grooves">({
    build: (flaw) => jar(flaw === "mirrored fish" ? { fish: "mirrored" } : flaw === "flat fish" ? { fish: "flat" } : flaw === "single thread" ? { starts: 1 } : flaw === "straight belly" ? { straight: true } : flaw === "flat top" ? { dome: "flat" } : flaw === "short grooves" ? { grooves: 75 } : {}),
    flaws: {
      "mirrored fish": { what: "the fish reads backward", caughtBy: ["points: fish stands out", "points: edge of the fish"] },
      "flat fish": { what: "the face of the fish is flat instead of following the belly", caughtBy: ["points: fish stands out", "starts: jar"] },
      "single thread": { what: "both threads have one ridge only", caughtBy: ["volume: lid", "points: both ridges of the jar", "points: both ridges of the lid", "blocked: lid cannot turn without rising", "sunk: unscrewing a lid that lies on its thread"] },
      "straight belly": { what: "the belly is made of two cones", caughtBy: ["volume: jar", "posts: belly at z = *", "holes: inside at z = 5", "holes: inside at z = 20", "holes: inside at z = 50", "starts: jar"] },
      "flat top": { what: "the lid is flat on top instead of a dome", caughtBy: ["volume: lid", "line: dome"] },
      "short grooves": { what: "the grooves begin above the underside of the lid", caughtBy: ["points: grooves of the lid"] },
    },
  }),
  "tube-holder": model<"no round" | "upright stem" | "turned holes" | "turned nuts" | "small seat">({
    build: (flaw) => holder(flaw === "no round" ? { rounded: false } : flaw === "upright stem" ? { upright: true } : flaw === "turned holes" ? { turned: 15 } : flaw === "turned nuts" ? { nut: 30 } : flaw === "small seat" ? { seat: 10.7 } : {}),
    flaws: {
      "no round": { what: "the stem meets the foot in a sharp corner", caughtBy: ["points: round at the foot of the stem"] },
      "upright stem": { what: "the stem stands upright instead of square to the face", caughtBy: ["volume: holder", "points: underside of the foot", "points: pin in the recess", "posts: stem", "points: round at the foot of the stem", "points: outside of the ring", "points: ends of the ring"] },
      "turned holes": { what: "the holes of the foot are 15° beside those of the machine", caughtBy: ["holes: screw holes of the foot", "holes: room for the screw heads"] },
      "turned nuts": { what: "the rooms for the nuts are turned by 30°", caughtBy: ["points: room for the nuts"] },
      "small seat": { what: "the seat is 0.6 mm narrower than the tube", caughtBy: ["volume: cap", "points: seat of the tube", "points: bore of the cap"] },
    },
  }),
  "marble-track": model<"no lean" | "outward lean" | "level holes" | "posts in the groove">({
    build: (flaw) => track(flaw === "no lean" ? { lean: 0 } : flaw === "outward lean" ? { lean: -1 } : flaw === "level holes" ? { holes: "level" } : flaw === "posts in the groove" ? { posts: "long" } : {}),
    flaws: {
      "no lean": { what: "the channel does not lean in the bend", caughtBy: ["points: channel 165 mm along", "points: channel 180 mm along", "points: channel 200 mm along", "points: channel 215 mm along", "points: channel 227 mm along", "points: channel 230 mm along", "points: channel 243 mm along", "points: channel 255 mm along", "points: channel 280 mm along", "points: channel 290 mm along", "points: cut of the upper piece", "points: cut of the lower piece", "wall: upper", "wall: lower"] },
      "outward lean": { what: "the channel leans toward the outside of the bend", caughtBy: ["points: channel 165 mm along", "points: channel 180 mm along", "points: channel 200 mm along", "points: channel 215 mm along", "points: channel 227 mm along", "points: channel 230 mm along", "points: channel 243 mm along", "points: channel 255 mm along", "points: channel 280 mm along", "points: channel 290 mm along", "points: channel 305 mm along", "points: cut of the upper piece", "points: cut of the lower piece", "holes: pin holes of the upper piece", "holes: pin holes of the lower piece", "points: ends of the pin holes of the upper piece", "points: ends of the pin holes of the lower piece", "wall: upper"] },
      "level holes": { what: "the holes for the pins do not follow the lean", caughtBy: ["holes: pin holes of the upper piece", "holes: pin holes of the lower piece", "points: ends of the pin holes of the upper piece", "points: ends of the pin holes of the lower piece", "wall: upper", "wall: lower"] },
      "posts in the groove": { what: "the posts go through the floor of the groove", caughtBy: ["volume: upper", "volume: lower", "points: room for the marble"] },
    },
  }),
  "meter-case": model<"sharp corners" | "no round beside the posts" | "sharp inside edge" | "straight walls" | "slots missing" | "wide lip">({
    build: (flaw) => meterCase(flaw === "sharp corners" ? { soft: false } : flaw === "no round beside the posts" ? { beside: "bare" } : flaw === "sharp inside edge" ? { edge: "sharp" } : flaw === "straight walls" ? { lean: 0 } : flaw === "slots missing" ? { vents: 1 } : flaw === "wide lip" ? { lip: 0 } : {}),
    flaws: {
      "sharp corners": { what: "the ribs and posts meet the case in sharp corners", caughtBy: ["volume: case", "points: rounds *"] },
      "no round beside the posts": { what: "the rounds between the posts and the end walls are missing", caughtBy: ["points: rounds where the posts meet the walls"] },
      "sharp inside edge": { what: "the edge of the back is round on the outside only", caughtBy: ["volume: case", "points: round inside edge", "points: slots", "wall: case"] },
      "straight walls": { what: "the case is as wide at the back as at the front", caughtBy: ["volume: case", "volume: lid", "points: outside at z = *", "points: round edge of the back", "points: inside at z = 16", "points: inside at z = 28", "points: round inside edge", "points: flat tops beside the walls", "line: ribs across", "points: rounds where the ribs meet the walls", "points: rounds where the posts meet the walls", "points: open front of the case", "points: outside of the lid", "points: round edge of the lid", "points: outside of the lip", "points: inside of the lip", "points: lower edge of the lip", "holes: screw holes of the lid", "wall: lid", "starts: lid"] },
      "slots missing": { what: "one slot on each side is missing", caughtBy: ["tunnels: case", "points: slots"] },
      "wide lip": { what: "the lip has no gap to the walls", caughtBy: ["points: outside of the lip", "points: inside of the lip", "free: lid goes on"] },
    },
  }),
  "scraper-handle": model<"no fingers" | "open end" | "gap around the core" | "short core">({
    build: (flaw) => hand(flaw === "no fingers" ? { fingers: 0 } : flaw === "open end" ? { end: "flat" } : flaw === "gap around the core" ? { gap: 0.2 } : flaw === "short core" ? { bar: 90 } : {}),
    flaws: {
      "no fingers": { what: "the underside is even, without places for the fingers", caughtBy: ["points: skin 4 mm along", "points: skin 16 mm along", "points: skin 31 mm along", "points: skin 47 mm along", "points: skin 63 mm along", "points: skin 79 mm along", "points: skin 94 mm along", "points: skin 110 mm along", "points: skin 122 mm along", "points: round end of the skin"] },
      "open end": { what: "the skin ends flat behind the hand", caughtBy: ["volume: skin", "points: round end of the skin", "points: tip of the skin"] },
      "gap around the core": { what: "the room in the skin is 0.2 mm too large on all sides", caughtBy: ["volume: skin", "points: skin around the core *", "seam: core in the skin", "wall: skin"] },
      "short core": { what: "the core ends 20 mm early, and the skin fills its place", caughtBy: ["volume: skin", "volume: core", "points: core and skin 90 mm along", "points: core and skin 108 mm along", "points: skin around the core 90 mm along", "points: skin around the core 108 mm along", "points: end of the core"] },
    },
  }),
};
