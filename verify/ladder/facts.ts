// what can be asked of a finished part, and how each question is answered from its meshes alone
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { gapBetween } from "./gap.ts";
import { bedArea, boundsOf, hangingArea, moved, readStl, sectionOf, sharpLength, solidOf, thinShare, volumeOf, type Solid, type Tree, type Triangles } from "./mesh.ts";
import { cross, dot, STILL, then, turn, unit, type Move, type Vec } from "./vec.ts";

export type Axis = "x" | "y" | "z";
export type Range = readonly [least: number, most: number];
/** Where each named piece is moved to. A piece that is not named stays */
export type Pose = Readonly<Record<string, Move>>;
/** A movement as time runs from 0 to 1 */
export type Motion = (time: number) => Pose;

/**
 * `why` gives the reason for the numbers and their tolerance.
 * A `file` is one mesh. A `piece` is a named body, or a whole file.
 */
export type Fact = { id: string; why: string } & (
  /** Separate bodies in a file */
  | { kind: "bodies"; file: string; count: number }
  /** Ways through the material, counted by topology: a plate has one for each hole, a ring has one */
  | { kind: "tunnels"; piece: string; count: number }
  | { kind: "bounds"; file: string; low: Vec; high: Vec; tolerance: number }
  /** An `estimate` stands in for a volume that the request leaves partly open */
  | { kind: "volume"; piece: string; range: Range; estimate?: true }
  /**
   * The cut face where `axis` is `at`, with its area, its separate outlines and the holes in them.
   * `holesInEach` counts the holes of each outline from left to right, and `reach` is how far the cut goes along other axes
   */
  | { kind: "section"; file: string; axis: Axis; at: number; area: Range; outlines?: number; holes?: number; holesInEach?: number[]; reach?: Partial<Record<Axis, readonly [low: number, high: number, tolerance: number]>> }
  /** Lengths of material and air in turn along a line, starting in air at `from` and ending in air at `to` */
  | { kind: "line"; file: string; from: Vec; to: Vec; lengths: number[]; tolerance: number }
  | { kind: "points"; file: string; inside: Vec[]; outside: Vec[] }
  /** The share of the surface that may have less than `limit` of material behind it */
  | { kind: "thin"; file: string; limit: number; share: number }
  /** The length of edges that may bend by more than `degrees`, so that everything else has to be smooth */
  | { kind: "sharp"; file: string; degrees: number; length: number }
  /** The area that may hang more than `degrees` from upright when printed */
  | { kind: "overhang"; file: string; degrees: number; area: number }
  | { kind: "bed"; file: string; area: number }
  /** The smallest distance between two pieces that stand still */
  | { kind: "gap"; between: [string, string]; range: Range; pose?: Pose }
  /** Pieces keep this distance during a whole movement */
  | { kind: "free"; pairs: [string, string][]; atLeast: number; motion: Motion; steps: number }
  /** Pieces run into each other at some point of each movement */
  | { kind: "blocked"; between: [string, string]; motions: Record<string, Motion>; steps: number }
);

export type Target = {
  id: string;
  level: 1 | 2 | 3 | 4 | 5;
  title: string;
  /** The request, in the words of someone who wants the part */
  ask: string;
  /** Every size that the request leaves open */
  sizes: string[];
  /** Where the part has to lie, so that it can be measured */
  placement: string;
  /** What the part has to do */
  does: string;
  /** The meshes to deliver, one name for each */
  files: string[];
  /** The direction that points up in the printer. Without an entry it is +z */
  up?: Record<string, Vec>;
  /** Names for bodies, by a point in their material */
  pieces?: Record<string, { file: string; at: Vec }>;
  /** Pieces that may be delivered at any angle: the checker first looks for the turn with the most room */
  align?: { piece: string; against: string; turn: (time: number) => Move; tries: number; why: string }[];
  facts: Fact[];
};

export type Outcome = { id: string; ok: boolean; wanted: string; measured: string };

/** The meshes of one delivery, in the coordinates of the target */
export type Delivery = { solids: Map<string, Solid>; printed: Map<string, Triangles> };

/** Reads one STL file, a folder of them, or a folder with a parts.json file */
export function readDelivery(target: Target, path: string): Delivery {
  const raw = new Map<string, Triangles>(), printed = new Map<string, Triangles>();
  if (statSync(path).isFile()) {
    if (target.files.length !== 1) throw new Error(`${target.id} needs a folder with ${target.files.map((f) => `${f}.stl`).join(", ")}`);
    raw.set(target.files[0], readStl(path));
  } else if (existsSync(join(path, "parts.json"))) {
    const list = JSON.parse(readFileSync(join(path, "parts.json"), "utf8"));
    if (list?.format !== "printable-parts" || list.version !== 1 || list.unit !== "mm" || !Array.isArray(list.parts)) throw new Error("parts.json is not a list of printable parts, version 1, in mm");
    for (const file of target.files) {
      const part = list.parts.find((p: any) => p?.id === file) ?? (target.files.length === 1 && list.parts.length === 1 ? list.parts[0] : undefined);
      if (typeof part?.mesh !== "string") throw new Error(`parts.json has no part "${file}"`);
      const mesh = readStl(join(path, part.mesh));
      raw.set(file, moved(mesh, rigid(part.assembly_transform, file)));
      // such a mesh lies the way it prints
      printed.set(file, mesh);
    }
  } else {
    for (const file of target.files) raw.set(file, readStl(join(path, `${file}.stl`)));
  }
  for (const [file, mesh] of raw) if (!printed.has(file)) printed.set(file, moved(mesh, upright(target.up?.[file] ?? [0, 0, 1])));
  return { solids: new Map([...raw].map(([file, mesh]) => [file, solidOf(mesh)])), printed };
}

/** Reads the 12 numbers of a 3MF transform: where x, y and z go, then the shift */
function rigid(numbers: unknown, file: string): Move {
  if (!Array.isArray(numbers) || numbers.length !== 12 || !numbers.every(Number.isFinite)) throw new Error(`"${file}" has no assembly_transform of 12 numbers`);
  const n = numbers as number[];
  const rows: [Vec, Vec, Vec] = [[n[0], n[3], n[6]], [n[1], n[4], n[7]], [n[2], n[5], n[8]]];
  const off = Math.max(...rows.flatMap((a, i) => rows.map((b, j) => Math.abs(dot(a, b) - (i === j ? 1 : 0)))));
  if (off > 1e-4 || dot(rows[0], cross(rows[1], rows[2])) < 0) throw new Error(`the assembly_transform of "${file}" does more than turn and move`);
  return [...rows, [n[9], n[10], n[11]]];
}

/** Turns a direction to +z */
function upright(up: Vec): Move {
  const way = unit(up), axis = cross(way, [0, 0, 1]);
  if (dot(axis, axis) < 1e-12) return way[2] > 0 ? STILL : turn([1, 0, 0], 180);
  return turn(axis, (Math.acos(way[2]) * 180) / Math.PI);
}

const some = (count: number, what: string) => `${count} ${what}${count === 1 ? "" : "s"}`;
const n = (x: number) => String(Number(x.toFixed(Math.abs(x) >= 1000 ? 0 : Math.abs(x) >= 100 ? 1 : 3)));
const list = (v: number[]) => v.map(n).join(", ");
const within = (x: number, [least, most]: Range) => x >= least && x <= most;
const range = ([least, most]: Range) => (most === Infinity ? `at least ${n(least)}` : `${n(least)} to ${n(most)}`);
const axisOf = { x: 0, y: 1, z: 2 } as const;

/** The most distance worth measuring, since every clearance in the ladder is smaller */
const FAR = 5;

export type Effort = {
  /** Surface points for each search for thin places */
  points: number;
  /** How much finer than its own count each movement is cut */
  finer: number;
  /** Lines for each direction to look for material counted twice */
  lines: number;
};
export const QUICK: Effort = { points: 3000, finer: 1, lines: 24 };
export const FULL: Effort = { points: 40000, finer: 5, lines: 90 };

/** Checks every fact of a target against a delivery */
export function check(target: Target, delivery: Delivery, effort: Effort = QUICK): Outcome[] {
  const { solids, printed } = delivery;
  const out: Outcome[] = [];
  const open = [...solids].filter(([, solid]) => solid.openEdges > 0);
  out.push({ id: "closed", ok: open.length === 0, wanted: "every edge joins two triangles", measured: open.length ? open.map(([file, solid]) => `${solid.openEdges} open edges in ${file}`).join(", ") : "closed" });
  // nothing else can be measured on a surface with holes
  if (open.length) return out;
  const twice = [...solids].map(([file, solid]) => ({ file, most: doubled(solid, effort.lines) }));
  out.push({ id: "clean", ok: twice.every((t) => t.most <= 0.02), wanted: "no overlapping or inside-out surfaces", measured: twice.map((t) => `${t.file}: ${n(t.most)} mm covered twice or inside out`).join(", ") });
  const widest = [...printed].map(([file, mesh]) => { const b = boundsOf(mesh); return { file, size: Math.max(...b.high.map((h, k) => h - b.low[k])) }; });
  out.push({ id: "fits the printer", ok: widest.every((w) => w.size <= 256), wanted: "at most 256 mm each way", measured: widest.map((w) => `${w.file}: ${n(w.size)}`).join(", ") });

  const pieces = new Map<string, { tree: Tree; volume: number; tunnels: number; body: string }>();
  const missing = new Map<string, string>();
  for (const [file, solid] of solids) pieces.set(file, { tree: solid.tree, volume: volumeOf(solid.triangles), tunnels: solid.bodies.reduce((sum, body) => sum + body.tunnels, 0), body: file });
  for (const [name, { file, at }] of Object.entries(target.pieces ?? {})) {
    const { bodies } = solids.get(file)!;
    const index = bodies.findIndex((body) => body.tree.depth(at) > 0);
    if (index < 0) missing.set(name, `no material of "${name}" at ${list(at)}`);
    else pieces.set(name, { ...bodies[index], body: `${file} ${index}` });
  }
  const piece = (name: string) => {
    const found = pieces.get(name);
    if (!found) throw new Problem(missing.get(name) ?? `no piece "${name}"`);
    return found;
  };
  const turned = new Map<string, Move>();
  const treeAt = (name: string, pose: Pose): Tree => {
    const move = then(turned.get(name) ?? STILL, pose[name] ?? STILL);
    return move.every((row, i) => row.every((x, k) => x === STILL[i][k])) ? piece(name).tree : piece(name).tree.moved(move);
  };
  const gap = ([a, b]: [string, string], pose: Pose, most: number) => {
    if (piece(a).body === piece(b).body) throw new Problem(`"${a}" and "${b}" are one piece`);
    return gapBetween(treeAt(a, pose), treeAt(b, pose), most);
  };
  for (const { piece: name, against, turn: way, tries } of target.align ?? []) {
    if (!pieces.has(name) || !pieces.has(against)) continue;
    let best = { room: -1, time: 0 };
    const attempt = (time: number) => {
      const room = gapBetween(piece(name).tree.moved(way(time)), treeAt(against, {}), 1, Math.max(0, best.room));
      if (room > best.room + 1e-9) best = { room, time };
    };
    for (let i = 0; i < tries; i++) attempt(i / tries);
    for (let step = 1 / tries; best.room > 0 && step > 0.02 / tries; ) { step /= 2; const { time } = best; attempt(time - step); attempt(time + step); }
    turned.set(name, way(best.time));
  }

  for (const fact of target.facts) {
    try {
      out.push({ id: fact.id, ...answer(fact) });
    } catch (problem) {
      if (!(problem instanceof Problem)) throw problem;
      out.push({ id: fact.id, ok: false, wanted: wanted(fact), measured: problem.message });
    }
  }
  return out;

  function answer(fact: Fact): Omit<Outcome, "id"> {
    const say = (ok: boolean, measured: string) => ({ ok, wanted: wanted(fact), measured });
    switch (fact.kind) {
      case "bodies": { const count = solids.get(fact.file)!.bodies.length; return say(count === fact.count, String(count)); }
      case "tunnels": { const count = piece(fact.piece).tunnels; return say(count === fact.count, String(count)); }
      case "bounds": {
        const { low, high } = boundsOf(solids.get(fact.file)!.triangles);
        const off = Math.max(...low.map((x, k) => Math.abs(x - fact.low[k])), ...high.map((x, k) => Math.abs(x - fact.high[k])));
        return say(off <= fact.tolerance, `${list(low)} to ${list(high)}`);
      }
      case "volume": { const { volume } = piece(fact.piece); return say(within(volume, fact.range), n(volume)); }
      case "section": {
        const cut = sectionOf(solids.get(fact.file)!.triangles, axisOf[fact.axis], fact.at);
        const reach = Object.entries(fact.reach ?? {}).map(([axis, [low, high, tolerance]]) => {
          const k = axisOf[axis as Axis];
          return { ok: Math.abs(cut.low[k] - low) <= tolerance && Math.abs(cut.high[k] - high) <= tolerance, text: `, ${axis} from ${n(cut.low[k])} to ${n(cut.high[k])}` };
        });
        const ok = within(cut.area, fact.area) && (fact.outlines ?? cut.outlines) === cut.outlines && (fact.holes ?? cut.holes) === cut.holes
          && (fact.holesInEach ?? cut.holesInEach).join() === cut.holesInEach.join() && reach.every((r) => r.ok);
        return say(ok, `${n(cut.area)} mm² in ${some(cut.outlines, "outline")} with ${some(cut.holes, "hole")}${fact.holesInEach ? ` (${cut.holesInEach.join(", ")})` : ""}${reach.map((r) => r.text).join("")}`);
      }
      case "line": {
        const parts = solids.get(fact.file)!.tree.stretches(fact.from, fact.to).map((s) => ({ size: s.to - s.from, solid: s.depth > 0 }));
        const clean = !parts[0].solid && !parts[parts.length - 1].solid;
        const got = parts.slice(1, -1).map((s) => s.size);
        const ok = clean && got.length === fact.lengths.length && got.every((x, i) => Math.abs(x - fact.lengths[i]) <= fact.tolerance);
        return say(ok, clean ? got.length ? list(got) : "only air" : "an end of the line is in material");
      }
      case "points": {
        const { tree } = solids.get(fact.file)!;
        const wrong = [...fact.inside.filter((p) => tree.depth(p) <= 0).map((p) => `air at ${list(p)}`), ...fact.outside.filter((p) => tree.depth(p) > 0).map((p) => `material at ${list(p)}`)];
        return say(wrong.length === 0, wrong.length ? wrong.join("; ") : "all as wanted");
      }
      case "thin": { const share = thinShare(solids.get(fact.file)!, fact.limit, effort.points); return say(share <= fact.share, `${n(share * 100)}%`); }
      case "sharp": { const long = sharpLength(solids.get(fact.file)!.triangles, fact.degrees); return say(long <= fact.length, `${n(long)} mm`); }
      case "overhang": { const area = hangingArea(printed.get(fact.file)!, fact.degrees); return say(area <= fact.area, `${n(area)} mm²`); }
      case "bed": { const area = bedArea(printed.get(fact.file)!); return say(area >= fact.area, `${n(area)} mm²`); }
      case "gap": { const room = gap(fact.between, fact.pose ?? {}, FAR); return say(within(room, fact.range), room === FAR ? `${FAR} or more` : n(room)); }
      case "free": {
        let least = { room: FAR, time: 0, pair: fact.pairs[0] };
        const steps = fact.steps * effort.finer;
        for (let i = 0; i <= steps; i++) for (const pair of fact.pairs) {
          const room = gap(pair, fact.motion(i / steps), least.room);
          if (room < least.room) least = { room, time: i / steps, pair };
        }
        return say(least.room >= fact.atLeast, `${n(least.room)} between ${least.pair.join(" and ")} at ${n(least.time * 100)}% of the way`);
      }
      case "blocked": {
        const steps = fact.steps * effort.finer;
        const met = Object.entries(fact.motions).map(([name, motion]) => {
          for (let i = 1; i <= steps; i++) if (gap(fact.between, motion(i / steps), 1e-3) === 0) return { name, at: i / steps };
          return { name, at: undefined };
        });
        return say(met.every((m) => m.at !== undefined), met.map((m) => `${m.name}: ${m.at === undefined ? "nothing in the way" : `stops by ${n(m.at * 100)}% of the way`}`).join(", "));
      }
    }
  }
}

class Problem extends Error {}

/** The longest stretch along sample lines that is covered twice or turned inside out */
function doubled(solid: Solid, lines: number): number {
  const { low, high } = boundsOf(solid.triangles);
  let most = 0;
  for (const axis of [0, 1, 2]) for (let i = 0; i < lines; i++) for (let j = 0; j < lines; j++) {
    const from: Vec = [low[0] - 1, low[1] - 1, low[2] - 1];
    const [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
    from[u] = low[u] + ((i + 0.4142) / lines) * (high[u] - low[u]);
    from[v] = low[v] + ((j + 0.5257) / lines) * (high[v] - low[v]);
    const to: Vec = [...from];
    to[axis] = high[axis] + 1;
    for (const s of solid.tree.stretches(from, to)) if (s.depth < 0 || s.depth > 1) most = Math.max(most, s.to - s.from);
  }
  return most;
}

/** What a fact asks for, in words */
export function wanted(fact: Fact): string {
  switch (fact.kind) {
    case "bodies": return `${fact.count} separate ${fact.count === 1 ? "body" : "bodies"} in ${fact.file}`;
    case "tunnels": return `${fact.count} ${fact.count === 1 ? "way" : "ways"} through ${fact.piece}`;
    case "bounds": return `${fact.file} from ${list(fact.low)} to ${list(fact.high)} within ${fact.tolerance}`;
    case "volume": return `${fact.piece} of ${range(fact.range)} mm³`;
    case "section": return `${fact.file} cut at ${fact.axis} = ${n(fact.at)}: ${range(fact.area)} mm²${fact.outlines === undefined ? "" : `, ${some(fact.outlines, "outline")}`}${fact.holes === undefined ? "" : `, ${some(fact.holes, "hole")}`}${fact.holesInEach ? `, with ${fact.holesInEach.join(", ")} holes from left to right` : ""}${Object.entries(fact.reach ?? {}).map(([axis, [low, high, tolerance]]) => `, ${axis} from ${n(low)} to ${n(high)} within ${tolerance}`).join("")}`;
    case "line": return `${fact.file} from ${list(fact.from)} to ${list(fact.to)}: ${fact.lengths.map((x, i) => `${n(x)} ${i % 2 ? "air" : "material"}`).join(", ")} within ${fact.tolerance}`;
    case "points": return `${fact.file}: ${[fact.inside.length ? `material at ${fact.inside.map((p) => `(${list(p)})`).join(" ")}` : "", fact.outside.length ? `air at ${fact.outside.map((p) => `(${list(p)})`).join(" ")}` : ""].filter(Boolean).join(", ")}`;
    case "thin": return `at most ${n(fact.share * 100)}% of the surface of ${fact.file} has less than ${fact.limit} mm behind it`;
    case "sharp": return `at most ${n(fact.length)} mm of edges on ${fact.file} that bend by more than ${fact.degrees}°`;
    case "overhang": return `at most ${n(fact.area)} mm² of ${fact.file} hangs more than ${fact.degrees}° from upright`;
    case "bed": return `at least ${n(fact.area)} mm² of ${fact.file} on the bed`;
    case "gap": return `${range(fact.range)} mm between ${fact.between.join(" and ")}${fact.pose ? " in this position" : ""}`;
    case "free": return `at least ${n(fact.atLeast)} mm between ${fact.pairs.map((p) => p.join(" and ")).join(", ")} all the way`;
    case "blocked": return `${fact.between.join(" and ")} stop each other: ${Object.keys(fact.motions).join(", ")}`;
  }
}
