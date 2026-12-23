// short ways to write facts, with the reasons for the tolerances that most of them share
import type { Axis, Fact, Motion, Pose, Range } from "./facts.ts";
import type { Vec } from "./vec.ts";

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
export const line = (name: string, from: Vec, to: Vec, lengths: number[], tolerance = 0.05, file = "part", why = tolerance <= 0.05 ? FLAT : ROUND): Fact =>
  ({ kind: "line", id: id("line", name), file, from, to, lengths, tolerance, why });
export const points = (name: string, inside: Vec[], outside: Vec[], why: string, file = "part"): Fact => ({ kind: "points", id: id("points", name), file, inside, outside, why });
export const thin = (limit: number, share: number, why: string, file = "part"): Fact => ({ kind: "thin", id: id("thin", file), file, limit, share, why });
export const sharp = (length: number, why: string, file = "part", degrees = 45): Fact => ({ kind: "sharp", id: id("sharp", file), file, degrees, length, why });
export const overhang = (area: number, why: string, file = "part", degrees = 50): Fact => ({ kind: "overhang", id: id("overhang", file), file, degrees, area, why });
export const bed = (area: number, why: string, file = "part"): Fact => ({ kind: "bed", id: id("bed", file), file, area, why });
export const gap = (name: string, between: [string, string], range: Range, why: string, pose?: Pose): Fact => ({ kind: "gap", id: id("gap", name), between, range, why, pose });
export const free = (name: string, pairs: [string, string][], atLeast: number, steps: number, motion: Motion, why: string): Fact => ({ kind: "free", id: id("free", name), pairs, atLeast, motion, steps, why });
export const blocked = (name: string, between: [string, string], steps: number, motions: Record<string, Motion>, why: string): Fact => ({ kind: "blocked", id: id("blocked", name), between, motions, steps, why });
