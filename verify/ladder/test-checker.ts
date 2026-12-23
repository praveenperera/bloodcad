// checks the checker on small meshes whose answers are known, without a geometry kernel
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { crc32 } from "node:zlib";
import { check, readDelivery, type Fact, type Outcome, type Target } from "./facts.ts";
import { gapBetween } from "./gap.ts";
import { targets } from "./ladder.ts";
import { corner, joinNear, moved, readStl, sectionOf, sharpLength, solidOf, startsOf, thinnestWall, seamOf, thinShare, writeStl, type Triangles } from "./mesh.ts";
import { requestOf } from "./request.ts";
import { decisive, deliveryOf, scoreOf, versionOf } from "./score.ts";
import { blocked, bodies, bounds, free, gap, holes, line, overhang, points, section, starts, sunk, tunnels, volume } from "./say.ts";
import { add, place, scale, shift, sub, then, turn, type Vec } from "./vec.ts";

const say = (ok: boolean, text: string) => { if (!ok) process.exitCode = 1; console.log(`${ok ? "ok  " : "FAIL"} checker: ${text}`); };
const near = (a: number, b: number) => Math.abs(a - b) < 1e-9;
const all = (...parts: Triangles[]) => Float64Array.from(parts.flatMap((p) => [...p]));

/** A box, or with `inward` a hollow of that shape */
function box(low: Vec, high: Vec, inward = false): Triangles {
  const p = (i: number): Vec => [i & 1 ? high[0] : low[0], i & 2 ? high[1] : low[1], i & 4 ? high[2] : low[2]];
  const sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
  return Float64Array.from(sides.flatMap(([a, b, c, d]) => [[a, b, c], [a, c, d]]).flatMap((t) => (inward ? [...t].reverse() : t).flatMap(p)));
}
/** A square frame: a 10 x 10 x 2 plate with a 4 x 4 hole through it */
function frame(): Triangles {
  const at = (r: number, i: number, z: number): Vec => [i === 1 || i === 2 ? r : -r, i >= 2 ? r : -r, z];
  const quads = [0, 1, 2, 3].flatMap((i) => {
    const j = (i + 1) % 4;
    return [[at(5, i, 0), at(5, j, 0), at(5, j, 2), at(5, i, 2)], [at(2, j, 0), at(2, i, 0), at(2, i, 2), at(2, j, 2)], [at(5, i, 2), at(5, j, 2), at(2, j, 2), at(2, i, 2)], [at(5, j, 0), at(5, i, 0), at(2, i, 0), at(2, j, 0)]];
  });
  return Float64Array.from(quads.flatMap(([a, b, c, d]) => [a, b, c, a, c, d]).flat());
}
const folder = new URL("../../out/ladder/checker/", import.meta.url).pathname;
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const target = (files: string[], facts: Fact[], more: Partial<Target> = {}): Target => ({ id: "test", level: 1, title: "", ask: "", sizes: [], placement: "", does: "", files, facts, ...more });
const failures = (t: Target, path: string) => check(t, readDelivery(t, path)).filter((r) => !r.ok).map((r) => r.id).join(", ");
const refuses = (what: string, words: RegExp, act: () => unknown) => {
  try { act(); say(false, `accepts ${what}`); } catch (error) { say(words.test(String(error)), `refuses ${what}`); }
};

// what a mesh is
const ring = solidOf(frame());
say(ring.openEdges === 0 && ring.bodies.length === 1 && ring.bodies[0].tunnels === 1 && near(ring.bodies[0].volume, 168), "a square frame has one way through and 168 mm³");
const hollow = solidOf(all(box([0, 0, 0], [10, 10, 10]), box([2, 2, 2], [8, 8, 8], true)));
say(hollow.bodies.length === 1 && hollow.bodies[0].cavities === 1 && hollow.bodies[0].tunnels === 0 && near(hollow.bodies[0].volume, 784), "a hollow cube is one body with 784 mm³");
const nested = solidOf(all(box([0, 0, 0], [10, 10, 10]), box([2, 2, 2], [8, 8, 8], true), box([4, 4, 4], [6, 6, 6])));
say(nested.bodies.length === 2 && near(nested.bodies[1].volume, 8), "a cube loose inside a hollow one is a second body");
const cut = sectionOf(frame(), 2, 1);
say(near(cut.area, 84) && cut.outlines === 1 && cut.holes === 1, "a cut through the frame has 84 mm² and one hole");
say(near(sharpLength(box([0, 0, 0], [1, 2, 3]), 45), 24) && sharpLength(box([0, 0, 0], [1, 2, 3]), 91) === 0, "a box has 24 mm of edges, all at 90°");
/** The same surface with a rim of slivers inside every triangle */
function rimmed(mesh: Triangles): Triangles {
  const out: Vec[] = [];
  for (let i = 0; i < mesh.length / 9; i++) {
    const p = [0, 1, 2].map((j) => corner(mesh, i, j)), middle = scale(add(add(p[0], p[1]), p[2]), 1 / 3);
    const inner = p.map((q) => add(q, scale(sub(middle, q), 1e-4)));
    out.push(...inner, ...[0, 1, 2].flatMap((j) => { const k = (j + 1) % 3; return [p[j], p[k], inner[k], p[j], inner[k], inner[j]]; }));
  }
  return Float64Array.from(out.flat());
}
writeStl(`${folder}rimmed.stl`, rimmed(box([0, 0, 0], [1, 2, 3])));
const cutUp = solidOf(readStl(`${folder}rimmed.stl`));
say(cutUp.openEdges === 0 && Math.abs(sharpLength(cutUp.triangles, 45) - 24) < 0.01 && sharpLength(cutUp.triangles, 91) === 0, "slivers along the edges of a box hide none of them");
/** A square bar whose four long edges are rounded by three flats, each cut into narrow strips */
function rounded(size: number, high: number, radius: number, strips: number): Triangles {
  const at = (i: number, angle: number) => { const way = (n: number) => Math.cos(((i * 90 + angle - n) * Math.PI) / 180), side = size / 2 - radius; return [side * (i === 0 || i === 3 ? 1 : -1) + radius * way(0), side * (i < 2 ? 1 : -1) + radius * way(90)]; };
  const rim = [0, 1, 2, 3].flatMap((i) => [0, 1, 2].flatMap((flat) => {
    const a = at(i, flat * 30), b = at(i, flat * 30 + 30);
    return Array.from({ length: strips + (flat === 2 ? 1 : 0) }, (_, k) => a.map((x, n) => x + ((b[n] - x) * k) / strips));
  }));
  return Float64Array.from(rim.flatMap((p, i) => {
    const q = rim[(i + 1) % rim.length];
    return [...p, 0, ...q, 0, ...q, high, ...p, 0, ...q, high, ...p, high, 0, 0, high, ...p, high, ...q, high, 0, 0, 0, ...q, 0, ...p, 0];
  }));
}
for (const strips of [1, 40, 160, 400]) {
  writeStl(`${folder}rounded.stl`, rounded(10, 10, 0.06, strips));
  const bar = solidOf(readStl(`${folder}rounded.stl`)), rims = 8 * (10 - 0.12);
  // the ends of the narrowest strips are too short to count, and are 0.7 mm together
  say(bar.openEdges === 0 && sharpLength(bar.triangles, 45) > rims - 0.01 && sharpLength(bar.triangles, 45) < rims + 0.8, `three bends of 30° are not one sharp edge, with ${strips} strips each`);
}
const thinOf = (height: number, limit: number) => thinShare(solidOf(box([0, 0, 0], [10, 10, height])), limit, 2000);
say([0.0005, 0.01, 1.7].every((height) => thinOf(height, 1.8) > 0.7) && thinOf(1.9, 1.8) === 0 && thinOf(1.7, 1.6) === 0, "a sheet is thin at 0.0005, 0.01 and 1.7 mm, and not at 1.9 mm");

/** A long wedge that is 0 mm thick at one end and `high` at the other */
const wedge = (high: number): Triangles => {
  const p: Vec[] = [[0, 0, 0], [10, 0, 0], [10, 0, high], [0, 10, 0], [10, 10, 0], [10, 10, high]];
  return Float64Array.from([[0, 1, 2], [3, 5, 4], [0, 3, 4], [0, 4, 1], [1, 4, 5], [1, 5, 2], [0, 2, 5], [0, 5, 3]].flatMap((t) => t.flatMap((i) => p[i])));
};
// two pieces that share faces: a 6 x 6 x 2 plug in the top of a 10 x 10 x 5 block
const plugged = (size: number, deep: number) => { const s = seamOf(solidOf(box([5 - size, 5 - size, 5 - deep], [5 + size, 5 + size, 5])), solidOf(all(box([0, 0, 0], [10, 10, 3]), box([0, 0, 3], [2, 10, 5]), box([8, 0, 3], [10, 10, 5]), box([2, 0, 3], [8, 2, 5]), box([2, 8, 3], [8, 10, 5]))).tree, 0.12, 4000); return `${Math.round(s.open)}${s.overlap ? " overlaps" : ""}`; };
say(plugged(3, 2) === "36" && plugged(3.3, 2) === "44 overlaps", "a plug that fills its room is open at the top only, and one that is too wide overlaps");
say(plugged(2.8, 2) === "76" && plugged(3, 1.8) === "72", "a gap beside or below a plug counts as open");
const wallOf = (mesh: Triangles, low: Vec = [-99, -99, -99], high: Vec = [99, 99, 99], lean?: number) => thinnestWall(solidOf(mesh), 4, 4000, low, high, lean);
say(near(wallOf(box([0, 0, 0], [10, 10, 1.7])), 1.7) && wallOf(box([0, 0, 0], [10, 10, 10])) === 4, "the wall of a sheet is as thick as the sheet, and a block has no thin wall");
say(wallOf(wedge(5.8), undefined, undefined, 20) === 4, "sides that lean by 30° are no wall where only 20° are allowed");
const leaning = (degrees: number) => wallOf(wedge(10 * Math.tan((degrees * Math.PI) / 180)), undefined, undefined, 20);
say(leaning(20) < 0.2 && leaning(20.1) === 4 && near(wallOf(box([0, 0, 0], [10, 10, 1.7]), undefined, undefined, 0), 1.7), "sides that lean by exactly the limit are a wall");
say(wallOf(wedge(17.4), [0, 0, 0], [4, 10, 7]) === 4 && wallOf(wedge(5.8)) < 0.2 && Math.abs(wallOf(wedge(5.8), [5, 0, 0], [10, 10, 9]) - 2.9) < 0.05, "an edge of 60° is no thin wall, one of 30° is, and only the space asked for counts");

// how far apart two meshes are
const cube = solidOf(box([0, 0, 0], [2, 2, 2])).tree;
const apart = (x: number, y: number, z: number) => gapBetween(cube, solidOf(moved(box([0, 0, 0], [2, 2, 2]), shift(x, y, z))).tree, 50);
say(near(apart(5, 0.3, 0.2), 3) && near(apart(5, 6, 0), 5) && near(apart(3, 4, 4), 3), "faces, edges and corners are as far apart as they should be");
say(apart(1, 1, 1) === 0 && apart(2, 0, 0) === 0 && gapBetween(cube, solidOf(box([0.5, 0.5, 0.5], [1, 1, 1])).tree, 50) === 0, "crossing, touching and enclosed boxes have no gap");
const slanted = solidOf(moved(box([0, 0, 0], [2, 2, 2]), then(turn([0, 0, 1], 45), shift(6, -0.5, 0)))).tree;
say(near(gapBetween(cube, slanted, 50), 4 - Math.SQRT2), "a corner that points at a face is measured to its tip");

// what gets refused, and by which fact
const plate = target(["part"], [bodies(1), tunnels(1), bounds([-5, -5, 0], [5, 5, 2]), volume(168), section("cut", "z", 1, 84, 1, 1), line("across", [-6, 0.3, 1], [6, 0.3, 1], [3, 4, 3]), points("hole", [[4, 0, 1]], [[0, 0, 1]], ""), overhang(0, "")]);
const file = (name: string, mesh: Triangles) => { writeStl(`${folder}${name}.stl`, mesh); return `${folder}${name}.stl`; };
/** A ridge 1 mm wide that winds around the z axis from z = 0 up to 6, between 4 and 6 mm from it */
const winding = (hand: 1 | -1): Triangles => {
  const rings = Array.from({ length: 145 }, (_, i) => { const a = (hand * i * Math.PI) / 24, z = i / 24; return [[4, z], [6, z], [6, z + 1], [4, z + 1]].map(([r, h]): Vec => [r * Math.cos(a), r * Math.sin(a), h]); });
  const quad = (a: Vec, b: Vec, c: Vec, d: Vec) => (hand < 0 ? [a, b, c, a, c, d] : [a, c, b, a, d, c]);
  const sides = rings.slice(1).flatMap((next, i) => next.flatMap((_, k) => quad(rings[i][k], rings[i][(k + 1) % 4], next[(k + 1) % 4], next[k])));
  const [first, last] = [rings[0], rings[144]];
  return Float64Array.from([...sides, ...quad(first[3], first[2], first[1], first[0]), ...quad(last[0], last[1], last[2], last[3])].flat());
};
// the numbers of each corner move on by one or two places, which keeps a right-hand ridge right-handed
const alongAxis = (mesh: Triangles, places: number, by: Vec): Triangles => mesh.map((_, i) => mesh[i - (i % 3) + (((i % 3) - places + 3) % 3)] + by[i % 3]);
const wrong = (mesh: Triangles, axis: "x" | "y" | "z", at: Vec, climb = 5.9) => failures(target(["part.stl"], [{ kind: "thread", file: "part.stl", axis, at, radius: 5, pitch: 2, width: 1, low: 0, high: 7, climb, tolerance: 0.02, id: "thread", why: "" }]), file("winding", mesh));
const along = [["z", 0], ["x", 1], ["y", 2]] as const;
say(along.every(([axis, places]) => wrong(alongAxis(winding(1), places, [7, -3, 11]), axis, [7, -3, 11]) === ""), "a right-hand ridge is found around a line along each axis");
say(along.every(([axis, places]) => wrong(alongAxis(winding(-1), places, [7, -3, 11]), axis, [7, -3, 11]) === "thread" && wrong(alongAxis(winding(1), places, [7, -3, 11]), axis, [7.5, -2.5, 11.5]) === "thread"), "a left-hand ridge is refused, and so is a line beside the middle");
say(wrong(winding(1), "z", [0, 0, 0], 6.2) === "thread", "a ridge that ends too early is refused");
say(failures(plate, file("frame", frame())) === "", "the frame passes its facts");
say(failures(plate, file("open", frame().slice(9))) === "closed", "a missing triangle is an open mesh");
say(failures(plate, file("aside", moved(frame(), shift(0.5, 0, 0)))) === "bounds: part, line: across", "a part of the right size in the wrong place fails");
const hole = target(["part"], [holes("hole", 4, "z", [[0, 0, 1]])]), tube = (sides: number, x = 0) => {
  const at = (r: number, i: number, z: number): Vec => [r * Math.cos(((i % sides) * 2 * Math.PI) / sides) + (r < 5 ? x : 0), r * Math.sin(((i % sides) * 2 * Math.PI) / sides), z];
  return Float64Array.from(Array.from({ length: sides }, (_, i) => [[at(5, i, 0), at(5, i + 1, 0), at(5, i + 1, 2), at(5, i, 2)], [at(2, i + 1, 0), at(2, i, 0), at(2, i, 2), at(2, i + 1, 2)], [at(5, i, 2), at(5, i + 1, 2), at(2, i + 1, 2), at(2, i, 2)], [at(5, i + 1, 0), at(5, i, 0), at(2, i, 0), at(2, i + 1, 0)]]).flat().flatMap(([a, b, c, d]) => [a, b, c, a, c, d]).flat());
};
say(failures(hole, file("tube", tube(48))) === "" && failures(hole, file("tube-aside", tube(48, 0.3))) === "holes: hole" && failures(hole, file("tube-square", tube(4))) === "holes: hole", "a round hole has to be round and in its place");
say(failures(plate, file("filled", box([-5, -5, 0], [5, 5, 2]))) === "tunnels: part, volume: part, section: cut, line: across, points: hole", "a filled hole fails every fact about it");
say(failures(plate, file("overlapping", all(frame(), box([3, -1, 0.5], [4.5, 1, 1.5])))).startsWith("clean, bodies"), "material counted twice is not clean");
say(failures(plate, file("raised", moved(frame(), shift(0, 0, 0.5)))) === "bounds: part", "a part in the wrong place fails");

// layers that start in the air. Each shape stands on a post of 2 x 2 mm, whose top is 10 mm above the bed
/** A solid under a flat top, 5 mm above its lowest corners. `foot` has the lower corner for each corner of the top */
function hanging(top: [number, number][], foot: [number, number][], low: number): Triangles {
  const up = top.map(([x, y]): Vec => [x, y, low + 5]), down = foot.map(([x, y]): Vec => [x, y, low]), last = top.length - 1;
  const fan = (p: Vec[]) => Array.from({ length: last - 1 }, (_, i) => [p[0], p[i + 1], p[i + 2]]).flat();
  const sides = up.flatMap((_, i) => { const j = (i + 1) % up.length; return [down[i], down[j], up[j], down[i], up[j], up[i]]; });
  return Float64Array.from([...fan(up), ...fan([...down].reverse()), ...sides].flat());
}
const square: [number, number][] = [[2, 0], [10, 0], [10, 8], [2, 8]], post = box([0, 0, 0], [2, 2, 10]);
const airless = target(["part"], [starts()]), alone = (at: string, mesh: Triangles) => {
  const [first] = check(airless, readDelivery(airless, file(at, mesh))).filter((r) => r.id === "starts: part");
  return first.measured;
};
/** Whether this is the only place, with a length that is right within 0.02 mm */
const only = (at: string, mesh: Triangles, what: string, height: number, length: number) => {
  const found = startsOf(readStl(file(at, mesh)));
  return found.length === 1 && found[0].what === what && Math.abs(found[0].height - height) < 1e-4 && Math.abs(found[0].length - length) < 0.02;
};
say(alone("patch", all(post, hanging(square, square, 4))) === "a patch 4 mm above the bed, 11.314 mm long", "a flat patch that starts in the air is found");
say(alone("edge", all(post, hanging(square, [[6, 0], [6, 0], [6, 8], [6, 8]], 4))) === "an edge 4 mm above the bed, 8 mm long", "an edge that starts in the air is found");
say(alone("point", all(post, hanging(square, [[6, 4], [6, 4], [6, 4], [6, 4]], 4))) === "a point 4 mm above the bed", "a single point that starts in the air is found");
const spike = (x: number) => hanging(square, [[x, 4], [x, 4], [x, 4], [x, 4]], 4);
say(alone("spike", all(post, spike(14))) === "a point 4 mm above the bed", "a point beside the material above it is found too");
const turnedIn = (mesh: Triangles) => Float64Array.from(Array.from({ length: mesh.length / 9 }, (_, i) => [2, 1, 0].flatMap((j) => corner(mesh, i, j))).flat());
say(only("pit", all(box([0, -2, 0], [12, 10, 12]), turnedIn(spike(6))), "patch", 9, 8 * Math.SQRT2), "the bottom of a hollow rests on what is below it, and its ceiling does not");
/** Two walls, 6 mm apart along x, that hold a beam between them. Its underside is a ridge at a height of 4 mm, with a slope of `rise` */
function ridge(rise: number): Triangles {
  const side = 4 + 4 * rise, top = side + 2, beam = [[4, 4], [8, side], [8, top], [0, top], [0, side]], end = [[0, 0], [8, 0], [8, side], [8, top], [0, top], [0, side]];
  const open = [[[0, 0], [8, 0], [4, 4]], [[8, 0], [8, side], [4, 4]], [[0, 0], [4, 4], [0, side]]];
  const at = (x: number, [y, z]: number[]): Vec => [x, y, z];
  const tube = (p: number[][], from: number, to: number) => p.flatMap((a, i) => { const b = p[(i + 1) % p.length]; return [at(from, a), at(to, b), at(from, b), at(from, a), at(to, a), at(to, b)]; }).reverse();
  const cap = (x: number, triangles: number[][][], back: boolean) => triangles.flatMap((t) => (back ? [...t].reverse() : t).map((p) => at(x, p)));
  const whole = [1, 2, 3, 4].map((i) => [end[0], end[i], end[i + 1]]);
  return Float64Array.from([...tube(end, 0, 2), ...tube(beam, 2, 8), ...tube(end, 8, 10), ...cap(0, whole, true), ...cap(2, open, false), ...cap(8, open, true), ...cap(10, whole, false)].flat());
}
const kinds = (mesh: Triangles) => startsOf(readStl(file("kinds", mesh))).map((s) => `${s.what} ${s.height.toFixed(1)} ${s.length.toFixed(1)}`).join(", ");
const small = (mesh: Triangles) => mesh.map((x) => x / 2);
say(alone("blunt", small(ridge(0.5))) === "an edge 2 mm above the bed, 3 mm long", "a blunt edge between two walls is found");
say(only("bridge", small(ridge(0)), "patch", 2, 5), "a flat bridge between two walls is found");
const upright = ridge(1).map((x, i, all) => (i % 3 === 1 ? x - all[i + 1] + 4 : x));
say(only("upright", upright, "edge", 4, 6), "an edge with one upright side is found");
/** A beam between two posts that begins and ends with a flat underside, each a triangle 3 mm long, and is a ridge of 10 mm between them */
const pads = (() => {
  const places = [[2, 2, 6], [5, 4, 4], [15, 4, 4], [18, 2, 6]], across = ([x, a, b]: number[]): Vec[] => [[x, a, 4], [x, b, 4], [x, 8, 8], [x, 8, 12], [x, 0, 12], [x, 0, 8]];
  const beam = places.slice(1).flatMap((place, k) => { const p = across(places[k]), q = across(place); return p.flatMap((a, i) => { const j = (i + 1) % 6; return [a, q[i], q[j], a, q[j], p[j]]; }).reverse(); });
  const post = (from: number, out: number, turned: boolean) => {
    const [a, b, c, d, e, f] = across(places[from]), low: Vec[] = [[a[0], 0, 0], [a[0], 8, 0]], away = ([, y, z]: Vec): Vec => [out, y, z], rim = [low[0], low[1], c, d, e, f];
    const inner = [low[0], low[1], b, low[1], c, b, low[0], b, a, low[0], a, f], far = [1, 2, 3, 4].flatMap((i) => [rim[0], rim[i + 1], rim[i]].map(away));
    const all = [...inner, ...far, ...rim.flatMap((p, i) => { const q = rim[(i + 1) % 6]; return [p, away(p), away(q), p, away(q), q]; })];
    return turned ? all : all.reverse();
  };
  return Float64Array.from([...beam, ...post(0, 0, true), ...post(3, 20, false)].flat());
})();
say(solidOf(pads).openEdges === 0 && solidOf(pads).bodies[0].volume > 0 && kinds(pads) === "patch 4.0 4.0, patch 4.0 4.0, edge 4.0 10.0", "flat undersides at both ends of an edge do not hide it");
/** A post with a flat ledge on one side that reaches out by so much. `dip` is how far the middle of its underside hangs down */
function ledge(reach: number, dip = 0): Triangles {
  const outline = [[2, 4], ...(dip ? [[2 + reach / 2, 4 - dip]] : []), [2 + reach, 4], [2 + reach, 8], [0, 8], [0, 0], [2, 0]], count = outline.length;
  const at = (i: number, y: number): Vec => [outline[i % count][0], y, outline[i % count][1]];
  const ends = Array.from({ length: count - 2 }, (_, i) => i + 1).flatMap((i) => [at(0, 0), at(i, 0), at(i + 1, 0), at(0, 6), at(i + 1, 6), at(i, 6)]);
  return Float64Array.from([...ends, ...outline.flatMap((_, i) => [at(i, 0), at(i, 6), at(i + 1, 6), at(i, 0), at(i + 1, 6), at(i + 1, 0)])].flat());
}
say(alone("narrow", ledge(1)) === "none" && only("wide", ledge(1.5), "patch", 4, Math.hypot(1.5, 6)), "a ledge may reach out 1 mm");
say(kinds(ledge(6, 0.2)) === "edge 3.8 6.0, patch 3.9 6.7, patch 3.9 6.7", "a low edge does not hide the flat undersides on both sides of it");
say(kinds(ledge(2, 0.1)) === "edge 3.9 6.0", "a low edge holds what is within 1 mm of it");
const wedges = file("wedges", all(post, hanging(square, [[6, 0], [6, 0], [6, 8], [6, 8]], 4), hanging([[2, 20], [10, 20], [10, 23], [2, 23]], [[6, 20], [6, 20], [6, 23], [6, 23]], 4)));
const shared = (...lengths: number[]) => failures(target(["part"], [starts("part", lengths.map((length) => ({ what: "edge", count: 1, height: [3.9, 4.1], length })), "")]), wedges);
say(shared(8.1, 3.1) === "" && shared(3.1, 8.1) === "" && shared(3.1, 3.1) === "starts: part" && shared(8.1) === "starts: part", "the order of the allowed places does not matter");
/** A ring with a sharp lower edge of 48 straight pieces, 6 mm from the middle and 4 mm above the bed */
const hoop = Float64Array.from(Array.from({ length: 48 }, (_, i) => {
  const [a, b] = [i, (i + 1) % 48].map((k) => ([[6, 4], [8, 9], [4, 9]] as const).map(([r, z]): Vec => [20 + r * Math.cos((k * Math.PI) / 24), r * Math.sin((k * Math.PI) / 24), z]));
  return [0, 1, 2].flatMap((k) => { const l = (k + 1) % 3; return [a[k], b[l], a[l], a[k], b[k], b[l]]; });
}).flat(2));
say(solidOf(hoop).openEdges === 0 && only("hoop", all(post, hoop), "edge", 4, 96 * 6 * Math.sin(Math.PI / 48)), "a bent edge counts with its whole length");
say(solidOf(ridge(1)).openEdges === 0 && alone("ridge", ridge(1)) === "an edge 4 mm above the bed, 6 mm long", "an edge that hangs between two walls is found");
const tip = target(["part"], [starts("part", [{ what: "point", count: 1, height: [3.9, 4.1] }], "")]);
say(failures(tip, file("tip", all(post, hanging(square, [[5.9, 4], [6.1, 4], [6.1, 4], [5.9, 4]], 4)))) === "", "a tip that is not quite sharp is still an allowed point");
const allows = (count: number, length: number) => failures(target(["part"], [starts("part", [{ what: "edge", count, height: [3.9, 4.1], length }], "")]), `${folder}ridge.stl`);
const named = target(["part"], [starts("part", [{ what: "edge", count: 1, height: [3.9, 4.1], length: 7 }], "")]);
say(check(named, readDelivery(named, `${folder}ridge.stl`)).find((r) => r.id === "starts: part")!.measured === "allowed: an edge 4 mm above the bed, 6 mm long", "an allowed place is still told with its height and length");
say(allows(1, 6.1) === "" && allows(1, 5.9) === "starts: part" && allows(0, 6.1) === "starts: part", "only as many edges as are allowed may start in the air, and none that is longer");
writeStl(`${folder}ridge.stl`, rimmed(ridge(1)));
say(allows(1, 6.1) === "" && allows(0, 6.1) === "starts: part", "slivers beside an edge do not hide it");
const text = (mesh: Triangles) => `solid x\n${Array.from({ length: mesh.length / 9 }, (_, i) => `facet normal 0 0 0\nouter loop\n${[0, 1, 2].map((j) => `vertex ${mesh.slice(i * 9 + j * 3, i * 9 + j * 3 + 3).join(" ")}`).join("\n")}\nendloop\nendfacet`).join("\n")}\nendsolid x\n`;
writeFileSync(`${folder}text.stl`, text(frame()));
say(failures(plate, `${folder}text.stl`) === "", "a text STL file reads the same");
writeFileSync(`${folder}cut-off.stl`, readFileSync(`${folder}frame.stl`).subarray(0, 700));
refuses("a file that is cut off", /not an STL or 3MF file/, () => readDelivery(plate, `${folder}cut-off.stl`));

// parts that move
const pair = target(["base", "peg"], [
  gap("peg", ["base", "peg"], [0.9, 1.1], ""), free("peg slides", [["base", "peg"]], 0.9, 4, (t) => ({ peg: shift(0, 0, 5 * t) }), ""),
  blocked("peg is held", ["base", "peg"], 4, { "2 mm along x": (t) => ({ peg: shift(2 * t, 0, 0) }) }, ""),
]);
const peg = box([-1, -1, -1], [1, 1, 3]);
// a block that hangs 0.3 mm above a plate slides 6 mm along it, toward a step that reaches as high as `step`
const slides = (at: string, step: number, long = 20, climb?: number) =>
  slid(at, all(box([0, 0, 0], [long, 4, 2]), box([14, 5, 0], [16, 9, step])), box([5, 0, 2.3], [9, 9, 4]), climb);
const slid = (at: string, base: Triangles, peg: Triangles, climb?: number) => {
  const sliding = target(["base", "peg"], [sunk("slide", [["peg", ["base"]]], 12, (t) => ({ peg: shift(6 * t, 0, 0) }), "", undefined, climb)]), path = `${folder}${at}/`;
  mkdirSync(path, { recursive: true });
  writeStl(`${path}base.stl`, base);
  writeStl(`${path}peg.stl`, peg);
  const { ok, measured } = check(sliding, readDelivery(sliding, path)).find((r) => r.id === "sunk: slide")!;
  return `${ok ? "moves" : "jams"}: ${measured}`;
};
say(slides("level", 1.9) === "moves: peg sinks 0.28 onto base", "a block that drops onto a level plate still slides");
say(slides("step", 2.2) === "jams: peg sinks 0.28 onto base, but only 0.08 onto base at 83.333% of the way", "a step that only the dropped block meets is found");
say(slides("step", 2.2, 20, 0.21).startsWith("moves"), "a block may climb as far as it is allowed");
say(slides("tall", 2.5).startsWith("jams: peg touches base at"), "a step that the block meets before it drops is found too");
// a plate slides along a wall that keeps it from ever having much room, and a thin ledge beside the wall comes under it
const shelf = all(box([0, 0, 0], [20, 4, 1]), box([0, -1, 0], [20, -0.12, 4]), box([14, 5, 2.15], [16, 9, 2.2]));
say(slid("ledge", shelf, box([5, 0, 2.4], [9, 9, 2.5])).startsWith("jams: peg sinks 1.38 onto base, but only 0.18 onto base at"), "a thin plate does not sink through a thin ledge");
say(slides("short", 0.5, 8).startsWith("jams: peg sinks by 5 mm or more at"), "a block that falls off the end is found");
const pack = (name: string, parts: Record<string, Triangles>, json?: unknown) => {
  mkdirSync(`${folder}${name}`, { recursive: true });
  for (const [part, mesh] of Object.entries(parts)) writeStl(`${folder}${name}/${part}.stl`, mesh);
  if (json) writeFileSync(`${folder}${name}/parts.json`, JSON.stringify(json));
  return `${folder}${name}`;
};
say(failures(pair, pack("pair", { base: frame(), peg })) === "", "a peg in the frame slides along it and is held across it");
say(failures(pair, pack("wide", { base: frame(), peg: box([-2, -2, -1], [2, 2, 3]) })) === "gap: peg, free: peg slides", "a peg that fills the hole does not slide");
say(failures(pair, pack("short", { base: frame(), peg: box([-1, -1, 5], [1, 1, 6]) })) === "gap: peg, blocked: peg is held", "a peg beside the hole is not held");

// a folder in the format printable-parts: the peg lies on its side to print
const lying = turn([0, 1, 0], 90), parts = { base: frame(), peg: moved(peg, lying) }, back = turn([0, 1, 0], -90);
const numbers = (m: readonly Vec[]) => [0, 1, 2].flatMap((k) => [m[0][k], m[1][k], m[2][k]]).concat(m[3]);
const entry = (id: string, transform: number[]) => ({ id, mesh: `${id}.stl`, sha256: createHash("sha256").update(readFileSync(`${folder}packed/${id}.stl`)).digest("hex"), print_transform: numbers(shift(0, 0, 0)), assembly_transform: transform });
pack("packed", parts);
const listed = (transform: number[]) => ({ format: "printable-parts", version: 1, unit: "mm", parts: [entry("base", numbers(shift(0, 0, 0))), entry("peg", transform)], plates: [] });
const probe: Vec = [1, 2, 3], again = place(back, place(lying, probe));
say(again.every((x, i) => near(x, probe[i])) && failures(pair, pack("packed", parts, listed(numbers(back)))) === "", "a parts.json folder is put together with its transforms");
refuses("a transform that stretches", /more than turn and move/, () => readDelivery(pair, pack("packed", parts, listed(numbers(back).map((x, i) => (i < 9 ? x * 2 : x))))));
const other = listed(numbers(back));
other.parts[1].sha256 = "0".repeat(64);
refuses("a mesh that is not the one in parts.json", /not the file that parts.json lists/, () => readDelivery(pair, pack("packed", parts, other)));
// both pieces as bodies of one part, which lies on its side to print
const bodiesOf = (id: string, names: string[]) => { const { mesh: _mesh, sha256: _sum, ...part } = entry("base", numbers(back)); return { ...part, id, bodies: names.map((name) => { const { mesh, sha256 } = entry(name, []); return { id: name, mesh, sha256 }; }) }; };
const grouped = (...list: unknown[]) => ({ ...listed([]), parts: list }), tipped = { base: moved(frame(), lying), peg: moved(peg, lying) };
pack("packed", tipped);
say(failures(pair, pack("packed", tipped, grouped(bodiesOf("pair", ["base", "peg"])))) === "", "the bodies of one part are found by their names and moved with the part");
const lone = target(["part"], [bounds([-5, -5, 0], [5, 5, 2], "part", 1e-3)]);
say(failures(lone, pack("packed", tipped, grouped(bodiesOf("frame", ["base"])))) === "", "the only body of the only part may have any name");
refuses("a name that fits a part and a body", /more than one mesh "peg", in part "peg" and part "pair"/, () => readDelivery(pair, pack("packed", tipped, grouped(entry("peg", numbers(back)), bodiesOf("pair", ["base", "peg"])))));
refuses("a body that is missing", /no part or body "peg", only "base"/, () => readDelivery(pair, pack("packed", tipped, grouped(bodiesOf("pair", ["base"])))));
refuses("a parts.json folder with a part that nobody asked for", /more than the pieces that were asked for: "spare"/, () => readDelivery(pair, pack("packed", tipped, grouped(bodiesOf("pair", ["base", "peg"]), { ...entry("peg", numbers(back)), id: "spare" }))));
const swapped = bodiesOf("pair", ["base", "peg"]);
swapped.bodies[1].sha256 = swapped.bodies[0].sha256;
refuses("a body that is not the one in parts.json", /peg.stl is not the file that parts.json lists/, () => readDelivery(pair, pack("packed", tipped, grouped(swapped))));

// files of other tools
/** The number that comes after `x` in 32 bits */
const after = (x: number) => { const f = Float32Array.of(x), i = new Int32Array(f.buffer); i[0]++; return f[0]; };
/** Moves one corner of the first triangle, which its neighbors do not follow */
const split = (mesh: Triangles, x: (x: number) => number): Triangles => { const out = mesh.slice(); out[0] = x(out[0]); return out; };
const far = box([100, 100, 0], [110, 110, 10]), farther = target(["part"], [bounds([100, 100, 0], [110, 110, 10], "part", 1e-3), volume(1000)]);
writeStl(`${folder}split.stl`, split(far, after));
const mended = readDelivery(farther, `${folder}split.stl`), joining = mended.joined.get("part");
say(check(farther, mended).every((r) => r.ok) && joining?.corners === 1 && near(joining.most, 2 ** -17), "a corner that rounding split is joined, and the report says so");
writeStl(`${folder}split.stl`, split(far, (x) => x + 1e-4));
say(failures(farther, `${folder}split.stl`) === "closed" && !readDelivery(farther, `${folder}split.stl`).joined.size, "a real gap of 0.0001 mm stays open");
say(joinNear(far).triangles === far, "a closed mesh stays as it is");

/** A 3MF file, packed without compression */
function pack3mf(path: string, model: string) {
  const files = { "[Content_Types].xml": '<Types><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>', "_rels/.rels": '<Relationships><Relationship Id="a" Target="/3D/3dmodel.model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>', "3D/3dmodel.model": model };
  const heads: Buffer[] = [], list: Buffer[] = [];
  let at = 0;
  for (const [file, text] of Object.entries(files)) {
    const name = Buffer.from(file), data = Buffer.from(text), sizes = Buffer.alloc(16), start = at;
    sizes.writeUInt32LE(crc32(data), 0);
    sizes.writeUInt32LE(data.length, 4);
    sizes.writeUInt32LE(data.length, 8);
    sizes.writeUInt16LE(name.length, 12);
    const local = Buffer.concat([Buffer.from("504b03041400000000000000" + "0000", "hex"), sizes, name, data]), offset = Buffer.alloc(4);
    offset.writeUInt32LE(start);
    list.push(Buffer.concat([Buffer.from("504b0102140014000000000000000000", "hex"), sizes, Buffer.alloc(10), offset, name]));
    heads.push(local);
    at += local.length;
  }
  const central = Buffer.concat(list), end = Buffer.from("504b0506000000000300030000000000000000000000", "hex");
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(at, 16);
  writeFileSync(path, Buffer.concat([...heads, central, end]));
}
const objectText = (id: number, name: string, mesh: Triangles, size = 1) => `<object id="${id}" name="${name}" type="model"><mesh><vertices>${Array.from({ length: mesh.length / 3 }, (_, i) => `<vertex x="${mesh[3 * i] / size}" y="${mesh[3 * i + 1] / size}" z="${mesh[3 * i + 2] / size}"/>`).join("")}</vertices><triangles>${Array.from({ length: mesh.length / 9 }, (_, i) => `<triangle v1="${3 * i}" v2="${3 * i + 1}" v3="${3 * i + 2}"/>`).join("")}</triangles></mesh></object>`;
const modelText = (objects: string, items: string, unit = "millimeter") => `<?xml version="1.0"?><model unit="${unit}" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>${objects}</resources><build>${items}</build></model>`;
const as3mf = (name: string, ...model: Parameters<typeof modelText>) => { pack3mf(`${folder}${name}.3mf`, modelText(...model)); return `${folder}${name}.3mf`; };
const corner3 = target(["part"], [bounds([1, 2, 3], [3, 5, 7], "part", 1e-3), volume(24)]);
const brick = box([0, 0, 0], [2, 3, 4]);
say(failures(corner3, as3mf("inch", objectText(1, "any", brick, 25.4), `<item objectid="1" transform="1 0 0 0 1 0 0 0 1 ${[1, 2, 3].map((x) => x / 25.4).join(" ")}"/>`, "inch")) === "", "a 3MF file in inches is read in its own unit, where it puts the part");
const group = `<object id="2" type="model"><components><component objectid="1" transform="-1 0 0 0 1 0 0 0 1 3 0 0"/></components></object>`;
say(failures(corner3, as3mf("mirror", objectText(1, "any", brick) + group, `<item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 2 3"/>`)) === "", "a 3MF part inside a group keeps its outside when it is mirrored");
const both = objectText(1, "base", frame()) + objectText(2, "peg", peg);
say(failures(pair, as3mf("pair", both, `<item objectid="1"/><item objectid="2"/>`)) === "", "one 3MF file holds all pieces by their names");
refuses("a 3MF file without one of the pieces", /pair-short.3mf has no object "peg", only "base"/, () => readDelivery(pair, as3mf("pair-short", both, `<item objectid="1"/>`)));
const held = objectText(1, "Body001", frame()) + `<object id="3" name="base" type="model"><components><component objectid="1"/></components></object>` + objectText(2, "peg", peg);
const whole = `<item objectid="3"/><item objectid="2"/>`;
say(failures(pair, as3mf("grouped", held, whole)) === "", "a piece may be a group whose mesh has a name of its own");
const together = `<object id="4" name="base" type="model"><components><component objectid="3"/><component objectid="2"/></components></object>`;
say(failures(pair, as3mf("together", held + together, `<item objectid="4"/>`)) === "", "a piece inside a group that is named after another piece keeps its name");
mkdirSync(`${folder}alone`, { recursive: true });
as3mf("alone/base", both, `<item objectid="1"/><item objectid="2"/>`);
say(failures(pair, `${folder}alone`) === "", "an only 3MF file holds all pieces, even if it is named after one of them");
refuses("a 3MF file with an object that nobody asked for", /extra.3mf has more than the pieces that were asked for: "block"/, () => readDelivery(pair, as3mf("extra", both + objectText(3, "block", brick), `<item objectid="1"/><item objectid="2"/><item objectid="3"/>`)));
const prefixed = modelText(objectText(1, "any", brick), `<item objectid="1" transform="1 0 0 0 1 0 0 0 1 1 2 3"/>`).replace(/<(\/?)(?!\?)/g, "<$1m:").replace("xmlns=", "xmlns:m=");
pack3mf(`${folder}prefixed.3mf`, prefixed);
say(prefixed.includes("<m:vertex ") && failures(corner3, `${folder}prefixed.3mf`) === "", "a 3MF file may give its tags a prefix");
refuses("a 3MF file that takes a piece from another model", /takes object 1 from another model/, () => readDelivery(pair, as3mf("linked", both, `<item objectid="1" p:path="/3D/other.model"/><item objectid="2"/>`)));
refuses("a 3MF file with beams", /has a beamlattice, which is not read/, () => readDelivery(corner3, as3mf("beams", objectText(1, "any", brick).replace("</triangles>", `</triangles><b:beamlattice radius="1"/>`), `<item objectid="1"/>`)));
refuses("a 3MF file with nothing on the bed", /puts nothing on the bed/, () => readDelivery(corner3, as3mf("empty", both, "")));
refuses("one STL file for two pieces", /needs a folder with base.stl, peg.stl/, () => readDelivery(pair, `${folder}pair/base.stl`));

// what a delivery scores
const scored = (t: Target, path: string) => { const delivery = readDelivery(t, path); return scoreOf(t, { part: t.id, facts: check(t, delivery), joined: Object.fromEntries(delivery.joined) }); };
const facts: Outcome[] = check(plate, readDelivery(plate, `${folder}frame.stl`));
const right = scored(plate, `${folder}frame.stl`);
say(right.is === "right" && right.held === facts.length && right.facts === facts.length, "a part whose facts all hold is right");
const failing = scored(farther, `${folder}text.stl`);
say(failing.is === "wrong" && failing.held === failing.facts - 2, "a part with wrong facts is wrong, and the others count");
const open = scored(farther, `${folder}split.stl`);
say(open.is === "wrong" && open.held === 0 && open.facts === 5, "no fact holds for an open surface, as none could be measured");
const unread = scoreOf(plate, { part: "test", unreadable: "it is no mesh" });
say(unread.is === "unreadable" && unread.held === 0, "a file that is no mesh scores nothing");
const holder = targets.find((t) => t.given?.some((g) => g.file.endsWith(".stl")))!, given = holder.given![0].file, tried = `${folder}tried/`;
mkdirSync(`${tried}${holder.id}`, { recursive: true });
writeStl(`${tried}${holder.id}/${given}`, frame());
say(deliveryOf(tried, holder) === undefined, "a file that came with the request is no delivery");
writeStl(`${tried}${holder.id}/part.stl`, frame());
say(deliveryOf(tried, holder) === `${tried}${holder.id}`, "a mesh beside it is one");
writeStl(`${tried}${holder.id}.stl`, frame());
say(typeof deliveryOf(tried, holder) === "object", "two deliveries of one part are not guessed between");
const unclear = targets.filter((t) => { const text = requestOf(t); return /`|undefined|docs\/|\.ts\b|BloodCAD/.test(text) || ![...t.files.filter(() => t.files.length > 1), ...(t.given ?? []).map((g) => g.file), ...t.sizes.map((x) => x.replaceAll("`", ""))].every((name) => text.includes(name)); });
say(targets.length > 0 && unclear.length === 0, `every request is plain text that names its files and sizes${unclear.map((t) => `, but not ${t.id}`).join("")}`);
const page = readFileSync(new URL("../../docs/open-test.md", import.meta.url), "utf8");
say(page.includes(`\n${targets.length} parts, from`), "the page of the open test says how many parts there are");
writeStl(`${folder}hollow.stl`, all(box([0, 0, 0], [10, 10, 10]), box([4, 4, 4], [5, 5, 5], true)));
const lump = target(["part"], [volume(999)]);
say(failures(lump, `${folder}hollow.stl`) === "clean" && /1 mm³/.test(check(lump, readDelivery(lump, `${folder}hollow.stl`))[1].measured), "a hollow that is sealed inside is found");
writeStl(`${folder}inches.stl`, box([0, 0, 0], [80 * 25.4, 10, 10]));
refuses("a mesh that is far too large", /reaches 2.03e\+3 mm from the origin/, () => readDelivery(lump, `${folder}inches.stl`));
mkdirSync(`${folder}twice`, { recursive: true });
for (const name of ["part", "other"]) writeStl(`${folder}twice/${name}.stl`, far);
refuses("two meshes for one piece", /the part has one piece, but there are/, () => readDelivery(farther, `${folder}twice`));
mkdirSync(`${folder}notes`, { recursive: true });
writeStl(`${folder}notes/part.stl`, far);
writeFileSync(`${folder}notes/parts.json`, '{"parts": ["block"]}');
say(failures(farther, `${folder}notes`) === "", "a parts.json file that somebody else means is passed over");
pack3mf(`${folder}sliced.3mf`, modelText(objectText(1, "any", brick), `<item objectid="1"/>`).replace("<model ", `<model xmlns:s="http://schemas.microsoft.com/3dmanufacturing/slice/2015/07" requiredextensions="s" `));
refuses("a 3MF file that needs an extension", /requires the extension http:.*slice/, () => readDelivery(corner3, `${folder}sliced.3mf`));

const files = decisive();
say(["ladder/score.ts", "ladder/ladder.ts", "ladder/hand.ts", "ladder/main.ts", "ladder/targets/level7.ts", "ladder/gap.ts", "ladder/given/fish.svg", "threemf.ts"].every((name) => files.includes(name)) && !files.some((name) => /models|test/.test(name)), "the version of the test covers every file that decides a score");
// only these files, in a folder whose name has a space, give the same score
const copy = `${folder}another place/verify/`, tests = `${folder}some tests/`;
for (const file of files) cpSync(new URL(`../${file}`, import.meta.url), `${copy}${file}`, { recursive: true });
mkdirSync(`${tests}wall-plate`, { recursive: true });
mkdirSync(`${tests}shelf-bracket`, { recursive: true });
writeStl(`${tests}wall-plate/plate.stl`, frame());
writeFileSync(`${tests}shelf-bracket/bracket.stl`, "no mesh");
const run = spawnSync(process.execPath, [`${copy}ladder/score.ts`, tests, "--json"], { encoding: "utf8" }), result = run.status === 1 ? JSON.parse(run.stdout) : {};
say(result.version === versionOf() && result.parts === targets.length && result.right === 0 && result.results.map((r: { is: string }) => r.is).filter((is: string) => is !== "missing").sort().join() === "unreadable,wrong", "the files that decide a score are enough to make one");
