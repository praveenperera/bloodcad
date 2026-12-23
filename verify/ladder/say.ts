// short ways to write facts, with the reasons for the tolerances that most of them share
import type { Axis, Fact, Motion, Pose, Range } from "./facts.ts";
import { add, length, scale, sub, type Vec } from "./vec.ts";

/** The reasons behind the usual tolerances */
export const FLAT = "Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show.";
export const ROUND = "The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides.";
export const COUNT = "A count has no tolerance.";
const CUT = "1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more.";
const HEFT = "1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature.";

const id = (kind: string, name: string) => `${kind}: ${name}`;
const about = (value: number, share: number): Range => [value * (1 - share), value * (1 + share)];

export const bodies = (count: number, file = "part", why = COUNT): Fact => ({ kind: "bodies", id: id("bodies", file), file, count, why });
export const tunnels = (count: number, piece = "part", why = COUNT): Fact => ({ kind: "tunnels", id: id("tunnels", piece), piece, count, why });
export const bounds = (low: Vec, high: Vec, file = "part", tolerance = 0.05, why = tolerance === 0.05 ? FLAT : ROUND): Fact => ({ kind: "bounds", id: id("bounds", file), file, low, high, tolerance, why });
export const volume = (value: number, piece = "part", share = 0.01, why = HEFT): Fact => ({ kind: "volume", id: id("volume", piece), piece, range: about(value, share), why });
export const section = (name: string, axis: Axis, at: number, area: number, outlines?: number, holes?: number, file = "part", share = 0.01, why = CUT): Fact =>
  ({ kind: "section", id: id("section", name), file, axis, at, area: about(area, share), outlines, holes, why });
/** The material lies in the middle of the line, unless `start` says how much air comes before it */
export const line = (name: string, from: Vec, to: Vec, lengths: number[], tolerance = 0.05, file = "part", why = tolerance <= 0.05 ? FLAT : ROUND, start = (length(sub(to, from)) - lengths.reduce((a, b) => a + b, 0)) / 2): Fact =>
  ({ kind: "line", id: id("line", name), file, from, to, start, lengths, tolerance, why });
const WAYS = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] } satisfies Record<Axis, Vec>;
const SLACK = "The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around.";
/** Round holes, by their diameter and middles */
export const holes = (name: string, across: number, axis: Axis | Vec, at: Vec[], file = "part", why = SLACK): Fact & { kind: "round" } => ({ kind: "round", id: id("holes", name), file, what: "hole", along: typeof axis === "string" ? WAYS[axis] : axis, at, air: across / 2 - 0.15, material: across / 2 + 0.15, why });
/** Many round holes, by their diameter and middles, looked at in a cut at each height */
export const pattern = (name: string, across: number, axis: Axis, heights: number[], at: Vec[], file = "part", why = SLACK): Fact => ({ kind: "pattern", id: id("pattern", name), file, axis, heights, at, air: across / 2 - 0.15, material: across / 2 + 0.15, why });
/** The same places at several heights */
export const at = (heights: number[], places: readonly (readonly number[])[]): Vec[] => heights.flatMap((z) => places.map(([x, y]): Vec => [x, y, z]));
/** Round posts, by their diameter and middles */
export const posts = (name: string, across: number, axis: Axis | Vec, at: Vec[], file = "part", why = SLACK): Fact & { kind: "round" } => ({ kind: "round", id: id("posts", name), file, what: "post", along: typeof axis === "string" ? WAYS[axis] : axis, at, air: across / 2 + 0.15, material: across / 2 - 0.15, why });
/** A right-hand screw ridge, measured on a cylinder around its axis. All of it lies between `low` and `high`, and its middle climbs by `climb` or more without a break */
export const thread = (file: string, radius: number, pitch: number, width: number, low: number, high: number, climb: number, name = file, line: { axis: Axis; at: Vec } | {} = {}): Fact =>
  ({ kind: "thread", id: id("thread", name), file, ...line, radius, pitch, width, low, high, climb, tolerance: 0.2, why: "Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out." });
/** A ridge with straight sides, measured near its foot, halfway up and near its crest. `foot` and `crest` are its widths, and `tall` is negative if it points inward. Each end may run out over a sixth of a turn */
export const ridge = (file: string, r: { radius: number; pitch: number; turns: number; tall: number; foot: number; crest: number }, low: number, high: number): Fact[] =>
  ([["near its foot", 0.2], ["halfway up", 0.5], ["near its crest", 0.8]] as const).map(([where, share]) => thread(file, r.radius + share * r.tall, r.pitch, r.foot + share * (r.crest - r.foot), low, high, (r.turns - 1 / 3) * r.pitch, `${file} ${where}`));
/** Teeth of a gear, straight or turning on their way up. `width` gives the angle that one takes at a radius, and `floor` is a radius just above the roots */
export const teeth = (piece: string, count: number, floor: number, radii: number[], width: (radius: number) => number, heights: number[], turned = heights.map(() => 0), at: Vec = [0, 0, 0]): Fact =>
  ({ kind: "teeth", id: id("teeth", piece), piece, at, count, radii: [floor, ...radii], widths: [undefined, ...radii.map(width)], heights, turned, tolerance: 0.08, why: "Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count." });
export const points = (name: string, inside: Vec[], outside: Vec[], why: string, file = "part"): Fact => ({ kind: "points", id: id("points", name), file, inside, outside, why });
/** A place on a surface and the way out of the material there */
export type Place = readonly [at: Vec, out: Vec];
/** Surfaces, by places on them: there is material just below each one and air just above it */
export const faces = (name: string, places: Place[], file = "part", off = 0.2, why = `The points lie ${off} mm on either side of the surface. Flat pieces cost up to 0.05 mm.`): Fact =>
  points(name, places.map(([at, out]) => add(at, scale(out, -off))), places.map(([at, out]) => add(at, scale(out, off))), why, file);
export const thin = (limit: number, share: number, why: string, file = "part"): Fact => ({ kind: "thin", id: id("thin", file), file, limit, share, why });
export const wall = (atLeast: number, why: string, between?: [low: Vec, high: Vec], file = "part"): Fact => ({ kind: "wall", id: id("wall", file), file, atLeast, between, why });
export const sharp = (length: number, why: string, file = "part", degrees = 45): Fact => ({ kind: "sharp", id: id("sharp", file), file, degrees, length, why });
export const overhang = (area: number, why: string, file = "part", degrees = 50): Fact => ({ kind: "overhang", id: id("overhang", file), file, degrees, area, why });
const BELOW = "Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below.";
/** Where layers may start in the air, by default nowhere. It looks at a file in the way that it prints */
export const starts = (file = "part", allowed: (Fact & { kind: "starts" })["allowed"] = [], why = BELOW): Fact => ({ kind: "starts", id: id("starts", file), file, allowed, why });
export const bed = (area: number, why: string, file = "part"): Fact => ({ kind: "bed", id: id("bed", file), file, area, why });
/** Two files that share their faces. `open` is the area of the first that does not lie against the other */
export const seam = (name: string, between: [string, string], open: number, why: string, off = 0.12): Fact => ({ kind: "seam", id: id("seam", name), between, off, open: about(open, 0.04), why });
export const gap = (name: string, between: [string, string], range: Range, why: string, pose?: Pose): Fact => ({ kind: "gap", id: id("gap", name), between, range, why, pose });
export const free = (name: string, pairs: [string, string][], atLeast: number, steps: number, motion: Motion, why: string): Fact => ({ kind: "free", id: id("free", name), pairs, atLeast, motion, steps, why });
const CLIMB = "A loose piece lies on the next one, so gravity closes the gaps between them. It must not have to climb while the parts move. 0.05 mm covers flat pieces.";
/** Movements that still work after each loose piece has sunk onto the next one. By default, down is where the parts stand */
export const sunk = (name: string, order: [string, string[]][], steps: number, motion: Motion, why = CLIMB, down: Vec = [0, 0, -1], climb = 0.05): Fact => ({ kind: "sunk", id: id("sunk", name), order, down, climb, motion, steps, why });
export const blocked = (name: string, between: [string, string], steps: number, motions: Record<string, Motion>, why: string): Fact => ({ kind: "blocked", id: id("blocked", name), between, motions, steps, why });
