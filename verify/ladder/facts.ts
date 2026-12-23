// what can be asked of a finished part, and how each question is answered from its meshes alone
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { gapBetween } from "./gap.ts";
import { bedArea, boundsOf, hangingArea, isRound, joinNear, moved, read3mf, readMesh, seamOf, sectionOf, sharpLength, solidOf, startsOf, thinnestWall, thinShare, volumeOf, type Joining, type Solid, type Start, type Tree, type Triangles } from "./mesh.ts";
import { add, cross, dot, scale, shift, STILL, then, turn, unit, type Move, type Vec } from "./vec.ts";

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
  /** Lengths of material and air in turn along a line. It starts in air, meets material after `start` and ends in air */
  | { kind: "line"; file: string; from: Vec; to: Vec; start: number; lengths: number[]; tolerance: number }
  | { kind: "points"; file: string; inside: Vec[]; outside: Vec[] }
  /** Round holes or posts along a direction. A circle of each radius around each middle lies wholly in air or in material */
  | { kind: "round"; file: string; what: "hole" | "post"; along: Vec; at: Vec[]; air: number; material: number }
  /**
   * Many round holes in each cut where `axis` is one of `heights`. The whole outline of each one lies between two circles
   * around its middle. It says the same as `round`, but a cut is much faster than looking at thousands of places
   */
  | { kind: "pattern"; file: string; axis: Axis; heights: number[]; at: Vec[]; air: number; material: number }
  /**
   * Evenly spaced teeth around z, seen on circles that cut them. `widths` has the angle that a tooth takes on each circle,
   * and nothing where only the gaps between the teeth have to be open.
   * `turned` is how far the teeth have turned at each height since the first, either to the left or to the right.
   * The tolerance is a length along the circle
   */
  | { kind: "teeth"; piece: string; at: Vec; count: number; radii: number[]; widths: (number | undefined)[]; heights: number[]; turned: number[]; tolerance: number }
  /** A right-hand screw ridge around z, or around a line through `at` along another axis, seen on lines along it at one radius, away from its ends. It may start at any angle */
  | { kind: "thread"; file: string; axis?: Axis; at?: Vec; radius: number; pitch: number; width: number; low: number; high: number; climb: number; tolerance: number }
  /** Raised letters from left to right. Places are shares of the width and height of each one, from its lower left corner */
  | { kind: "letters"; file: string; at: number; letters: { name: string; inside: [number, number][]; outside: [number, number][] }[] }
  /** The share of the surface that may have less than `limit` of material behind it */
  | { kind: "thin"; file: string; limit: number; share: number }
  /**
   * No wall is thinner than this, measured straight through. A wall lies between two surfaces that face away
   * from each other and lean by at most `lean` degrees, 45 if left out, so sharp edges do not count. `between`
   * holds two corners of the space to look in
   */
  | { kind: "wall"; file: string; atLeast: number; between?: [low: Vec, high: Vec]; lean?: number }
  /** The length of edges that may bend by more than `degrees`, so that everything else has to be smooth */
  | { kind: "sharp"; file: string; degrees: number; length: number }
  /** The area that may hang more than `degrees` from upright when printed */
  | { kind: "overhang"; file: string; degrees: number; area: number }
  /** No layer starts in the air when printed, except at these places. Heights count from the bed, and a length is the most allowed */
  | { kind: "starts"; file: string; allowed: ({ count: number; height: Range } & ({ what: "point" } | { what: "edge" | "patch"; length: number }))[] }
  | { kind: "bed"; file: string; area: number }
  /**
   * Two files that share their faces, as for two materials. Everywhere on the surface of the first, the other one begins
   * within `off` mm, but for an open area in mm², and nowhere do they overlap by more
   */
  | { kind: "seam"; between: [string, string]; off: number; open: Range }
  /** The smallest distance between two pieces that stand still */
  | { kind: "gap"; between: [string, string]; range: Range; pose?: Pose }
  /** Pieces keep this distance during a whole movement */
  | { kind: "free"; pairs: [string, string][]; atLeast: number; motion: Motion; steps: number }
  /**
   * Still moves after gravity has closed the gaps. At each point of the movement, every loose piece in turn sinks along
   * `down` until it lies on one of the pieces named with it. A piece that lies higher at one point than at another
   * would have to climb there, and more than `climb` jams
   */
  | { kind: "sunk"; order: [piece: string, onto: string[]][]; down: Vec; climb: number; motion: Motion; steps: number }
  /** Pieces run into each other at some point of each movement */
  | { kind: "blocked"; between: [string, string]; motions: Record<string, Motion>; steps: number }
);

export type Target = {
  id: string;
  level: 1 | 2 | 3 | 4 | 5 | 6 | 7;
  title: string;
  /** The request, in the words of someone who wants the part */
  ask: string;
  /** Every size that the request leaves open */
  sizes: string[];
  /** Files that the request comes with, in `given/` */
  given?: { file: string; what: string }[];
  /** Where the part has to lie, so that it can be measured */
  placement: string;
  /** What the part has to do */
  does: string;
  /** The meshes to deliver, one name for each */
  files: string[];
  /** The direction that points up in the printer. Without an entry it is +z */
  up?: Record<string, Vec>;
  /** Where a file needs supports in the printer. `overhang` and `starts` say what the others may do without */
  supports?: Record<string, string>;
  /** Names for bodies, by a point in their material */
  pieces?: Record<string, { file: string; at: Vec }>;
  /** Pieces that may be delivered at any angle: the checker first looks for the turn with the most room */
  align?: { piece: string; against: string; turn: (time: number) => Move; tries: number; why: string }[];
  facts: Fact[];
};

export type Outcome = { id: string; ok: boolean; wanted: string; measured: string };

/** The meshes of one delivery, in the coordinates of the target */
export type Delivery = {
  solids: Map<string, Solid>;
  printed: Map<string, Triangles>;
  /** Files with corners that were joined, because rounding had split them */
  joined: Map<string, Joining>;
};

/**
 * What was found out about the meshes of one target so far. The versions of a part often differ in one file only, and what
 * depends on the others alone need not be measured again
 */
export class Known {
  private readonly answers = new Map<string, unknown>();
  private readonly numbers = new Map<object, number>();
  /** The answer for these meshes. `question` has to name everything else that it depends on */
  about<T>(question: string, meshes: Iterable<object>, find: () => T): T {
    const key = [question, ...[...meshes].map((mesh) => this.numbers.get(mesh) ?? this.numbers.set(mesh, this.numbers.size).get(mesh))].join("|");
    if (!this.answers.has(key)) this.answers.set(key, find());
    return this.answers.get(key) as T;
  }
  /** The first mesh with these triangles */
  same(mesh: Triangles): Triangles {
    return this.about(`mesh ${createHash("sha256").update(new Uint8Array(mesh.buffer, mesh.byteOffset, mesh.byteLength)).digest("hex")}`, [], () => mesh);
  }
}

/** Reads one mesh file, a folder of them, or a folder with a parts.json file */
export function readDelivery(target: Target, path: string, known = new Known()): Delivery {
  const raw = new Map<string, Triangles>(), printed = new Map<string, Triangles>(), joined = new Map<string, Joining>();
  const closed = (file: string, mesh: Triangles): Triangles => {
    const { triangles, joining } = known.about("joined", [known.same(mesh)], () => joinNear(mesh));
    if (joining) joined.set(file, joining);
    return triangles;
  };
  const list = listIn(path);
  if (list) {
    if (list.version !== 1 || list.unit !== "mm" || !Array.isArray(list.parts)) throw new Error("parts.json is not a list of printable parts, version 1, in mm");
    const meshes = listedMeshes(list.parts);
    const strange = meshes.length > target.files.length ? meshes.filter((m) => !target.files.includes(m.id)) : [];
    if (strange.length) throw new Error(`parts.json has more than the pieces that were asked for: ${strange.map((m) => `"${m.id}"`).join(", ")}`);
    for (const file of target.files) {
      // the name of an only mesh does not matter if only one is wanted
      const named = meshes.filter((m) => m.id === file), found = named.length || target.files.length > 1 || meshes.length > 1 ? named : meshes;
      if (found.length > 1) throw new Error(`parts.json has more than one mesh "${file}", in ${found.map((m) => `part "${m.part}"`).join(" and ")}`);
      if (!found.length) throw new Error(`parts.json has no part or body "${file}", only ${meshes.map((m) => `"${m.id}"`).join(", ") || "parts without a mesh"}`);
      const [{ mesh: name, sha256, transform }] = found, mesh = closed(file, readMesh(join(path, name)));
      const hash = createHash("sha256").update(readFileSync(join(path, name))).digest("hex");
      if (sha256 !== hash) throw new Error(`${name} is not the file that parts.json lists, its sha256 is ${hash}`);
      raw.set(file, moved(mesh, rigid(transform, file)));
      // such a mesh lies the way it prints
      printed.set(file, mesh);
    }
  } else for (const [file, mesh] of statSync(path).isFile() ? inOneFile(target, path) : inFolder(target, path)) raw.set(file, closed(file, mesh));
  for (const [file, mesh] of raw) raw.set(file, known.same(mesh));
  for (const [file, mesh] of raw) if (!printed.has(file)) printed.set(file, known.about(`printed ${file}`, [mesh], () => moved(mesh, upright(target.up?.[file] ?? [0, 0, 1]))));
  return { solids: new Map([...raw].map(([file, mesh]) => [file, known.about("solid", [mesh], () => solidOf(mesh))])), printed, joined };
}

/** The parts.json file in a folder. A file of that name with other contents says nothing about the part */
export function listIn(path: string): any {
  const listed = join(path, "parts.json");
  if (statSync(path).isFile() || !existsSync(listed)) return undefined;
  try {
    const list = JSON.parse(readFileSync(listed, "utf8"));
    return list?.format === "printable-parts" ? list : undefined;
  } catch { return undefined; }
}

/** The mesh files in a folder. Those that came with the request are no answer to it */
export const meshesIn = (target: Target, path: string): string[] => readdirSync(path).filter((name) => /^[^.].*\.(stl|3mf)$/i.test(name) && !target.given?.some((g) => g.file === name));
const stem = (name: string) => name.replace(/\.[^.]*$/, "");

/** Every piece from one file. Only a 3MF file has names for several */
function inOneFile(target: Target, path: string): Map<string, Triangles> {
  if (target.files.length === 1) return new Map([[target.files[0], readMesh(path)]]);
  if (!/\.3mf$/i.test(path)) throw new Error(`${target.id} needs a folder with ${target.files.map((f) => `${f}.stl`).join(", ")}, or one 3MF file with objects of these names`);
  return read3mf(path, target.files);
}

/** Every piece from a file of its own, or all from an only 3MF file */
function inFolder(target: Target, path: string): Map<string, Triangles> {
  const names = meshesIn(target, path);
  // the name of an only file does not matter if it can hold everything
  if (names.length === 1 && (target.files.length === 1 || /\.3mf$/i.test(names[0]))) return inOneFile(target, join(path, names[0]));
  if (names.length > 1 && target.files.length === 1) throw new Error(`the part has one piece, but there are ${names.join(", ")}`);
  return new Map(target.files.map((file) => {
    const own = names.filter((name) => stem(name) === file);
    if (own.length !== 1) throw new Error(own.length ? `both ${own.join(" and ")} could be "${file}"` : `there is no ${file}.stl or ${file}.3mf, only ${names.join(", ") || "no mesh at all"}`);
    return [file, readMesh(join(path, own[0]))];
  }));
}

type ListedMesh = { id: string; part: string; mesh: string; sha256: unknown; transform: unknown };

/** Every mesh of a parts.json file. A part of several materials has one for each of its bodies, which all lie in the part as it prints */
function listedMeshes(parts: any[]): ListedMesh[] {
  return parts.flatMap((part) => [part, ...(Array.isArray(part?.bodies) ? part.bodies : [])].flatMap((m: any): ListedMesh[] =>
    typeof m?.id === "string" && typeof m.mesh === "string" ? [{ id: m.id, part: String(part.id), mesh: m.mesh, sha256: m.sha256, transform: part.assembly_transform }] : []));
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

const some = (count: number, what: string) => `${count} ${what}${count === 1 ? "" : what.endsWith("ch") ? "es" : "s"}`;
const n = (x: number) => String(Number(x.toFixed(Math.abs(x) >= 1000 ? 0 : Math.abs(x) >= 100 ? 1 : 3)));
const list = (v: number[]) => v.map(n).join(", ");
const within = (x: number, [least, most]: Range) => x >= least && x <= most;
const range = ([least, most]: Range) => (most === Infinity ? `at least ${n(least)}` : `${n(least)} to ${n(most)}`);
const axisOf = { x: 0, y: 1, z: 2 } as const;

/** Further away than any part reaches */
const FAR_OUT = 1000;

/** The most distance worth measuring, since every clearance in the ladder is smaller */
const FAR = 5;

/** Pieces that lie on each other stay this far apart, because the measure cannot tell touching from overlapping */
const FILM = 0.02;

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
export function check(target: Target, delivery: Delivery, effort: Effort = QUICK, known = new Known()): Outcome[] {
  const { solids, printed } = delivery;
  const out: Outcome[] = [];
  const open = [...solids].filter(([, solid]) => solid.openEdges > 0);
  out.push({ id: "closed", ok: open.length === 0, wanted: "every edge joins two triangles", measured: open.length ? open.map(([file, solid]) => `${solid.openEdges} open edges in ${file}`).join(", ") : "closed" });
  // nothing else can be measured on a surface with holes
  if (open.length) return out;
  const twice = [...solids].map(([file, solid]) => ({ file, most: known.about(`doubled ${effort.lines}`, [solid], () => doubled(solid, effort.lines)) }));
  // rounding can leave a crumb of air in a wall, but nobody asked for a hollow that cannot be seen
  const sealed = [...solids].map(([file, { bodies }]) => ({ file, most: bodies.reduce((most, body) => Math.max(most, body.hollow), 0) })).filter((s) => s.most > 0.01);
  out.push({ id: "clean", ok: twice.every((t) => t.most <= 0.02) && !sealed.length, wanted: "no overlapping or inside-out surfaces, and no hollow sealed inside", measured: [...twice.map((t) => `${t.file}: ${n(t.most)} mm covered twice or inside out`), ...sealed.map((s) => `${s.file}: a sealed hollow of ${n(s.most)} mm³`)].join(", ") });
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
  for (const [number, { piece: name, against, turn: way, tries }] of (target.align ?? []).entries()) {
    if (!pieces.has(name) || !pieces.has(against)) continue;
    const time = known.about(`align ${number}`, solids.values(), () => {
      let best = { room: -1, time: 0 };
      const attempt = (time: number) => {
        const room = gapBetween(piece(name).tree.moved(way(time)), treeAt(against, {}), 1, Math.max(0, best.room));
        if (room > best.room + 1e-9) best = { room, time };
      };
      for (let i = 0; i < tries; i++) attempt(i / tries);
      for (let step = 1 / tries; best.room > 0 && step > 0.02 / tries; ) { step /= 2; const { time } = best; attempt(time - step); attempt(time + step); }
      return best.time;
    });
    turned.set(name, way(time));
  }

  for (const fact of target.facts) {
    // where a piece is turned until it fits another one, its place depends on that one too
    const files = target.align ? solids.keys() : new Set(namesIn(fact).map((name) => target.pieces?.[name]?.file ?? name));
    out.push(known.about(`fact ${fact.id}, ${effort.points}`, [...files].flatMap((file) => [solids.get(file)!, printed.get(file)!]), () => {
      try {
        return { id: fact.id, ...answer(fact) };
      } catch (problem) {
        if (!(problem instanceof Problem)) throw problem;
        return { id: fact.id, ok: false, wanted: wanted(fact), measured: problem.message };
      }
    }));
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
        const got = parts.slice(1, -1).map((s) => s.size), start = parts[0].size;
        // the tolerances are what flat pieces may cost, and rounding in the file comes on top
        const near = (x: number, wish: number) => Math.abs(x - wish) <= fact.tolerance + 1e-4;
        const ok = clean && got.length === fact.lengths.length && got.every((x, i) => near(x, fact.lengths[i])) && near(start, fact.start);
        return say(ok, clean ? got.length ? `${list(got)} after ${n(start)}` : "only air" : "an end of the line is in material");
      }
      case "points": {
        const { tree } = solids.get(fact.file)!;
        const wrong = [...fact.inside.filter((p) => tree.depth(p) <= 0).map((p) => `air at ${list(p)}`), ...fact.outside.filter((p) => tree.depth(p) > 0).map((p) => `material at ${list(p)}`)];
        return say(wrong.length === 0, wrong.length ? wrong.join("; ") : "all as wanted");
      }
      case "round": {
        const { tree } = solids.get(fact.file)!, way = unit(fact.along);
        const u = unit(cross(way, Math.abs(way[0]) < 0.6 ? [1, 0, 0] : [0, 1, 0])), v = cross(way, u);
        const wrong = fact.at.flatMap((middle) => {
          const off = Array.from({ length: 48 }, (_, i) => {
            const a = ((i >> 1) + 0.5) * (Math.PI / 12), solid = i % 2 === 1, r = solid ? fact.material : fact.air;
            const p = add(middle, add(scale(u, r * Math.cos(a)), scale(v, r * Math.sin(a))));
            return tree.depth(p) > 0 === solid ? [] : [p];
          }).flat();
          return off.length ? [`(${list(middle)}) is off at ${off.length} of 48 points, such as ${list(off[0])}`] : [];
        });
        return say(wrong.length === 0, wrong.length ? wrong.join("; ") : `${some(fact.at.length, fact.what)} in place`);
      }
      case "pattern": {
        const axis = axisOf[fact.axis], [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
        const wrong = fact.heights.flatMap((height) => {
          const { rings } = sectionOf(solids.get(fact.file)!.triangles, axis, height);
          return fact.at.filter((middle) => !rings.some((ring) => isRound(ring, [middle[u], middle[v]], fact.air, fact.material))).map((middle): Vec => { const at: Vec = [...middle]; at[axis] = height; return at; });
        });
        return say(wrong.length === 0, wrong.length ? `no such hole at ${places(wrong)}` : `${some(fact.at.length, "hole")} in place`);
      }
      case "teeth": {
        const { tree } = piece(fact.piece), pitch = 360 / fact.count, steps = 12 * fact.count;
        // the difference between two angles, when one tooth is like the next
        const apart = (a: number, b: number) => (a - b) - pitch * Math.round((a - b) / pitch);
        const seen = fact.heights.flatMap((z, h) => fact.radii.map((radius, k) => {
          const solid = (degrees: number) => { const a = (degrees * Math.PI) / 180; return tree.depth([fact.at[0] + radius * Math.cos(a), fact.at[1] + radius * Math.sin(a), z]) > 0; };
          // a dozen looks at each tooth find its sides, and halving the step places them to 0.003 mm
          const looks = Array.from({ length: steps }, (_, i) => solid((i * 360) / steps));
          const sides = looks.flatMap((now, i) => {
            const next = looks[(i + 1) % steps];
            if (now === next) return [];
            let low = (i * 360) / steps, high = ((i + 1) * 360) / steps;
            while ((high - low) * radius > 0.2) { const half = (low + high) / 2; if (solid(half) === now) low = half; else high = half; }
            return [{ at: (low + high) / 2, starts: next }];
          });
          if (sides[0] && !sides[0].starts) sides.push({ at: sides.shift()!.at + 360, starts: false });
          const found = Array.from({ length: sides.length / 2 }, (_, i) => ({ middle: (sides[2 * i].at + sides[2 * i + 1].at) / 2, width: sides[2 * i + 1].at - sides[2 * i].at }));
          return { found, h, k, limit: ((fact.tolerance + 0.003) / radius) * (180 / Math.PI) };
        }));
        const first = seen[0].found[0]?.middle ?? 0;
        const worst = (way: number) => Math.max(...seen.flatMap(({ found, h, limit }) => found.map((t) => Math.abs(apart(t.middle, first + way * fact.turned[h])) / limit)));
        const counts = [...new Set(seen.map((s) => s.found.length))], place = Math.min(worst(1), worst(-1));
        const width = Math.max(...seen.flatMap(({ found, k, limit }) => found.map((t) => Math.abs(t.width - (fact.widths[k] ?? t.width)) / limit)));
        // the first tooth has an error of its own, so the others may be twice as far from it
        const ok = counts.join() === String(fact.count) && place <= 2 && width <= 2;
        return say(ok, counts.join() !== String(fact.count) ? `${counts.join(" or ")} teeth` : `${fact.count} teeth, within ${n(place * fact.tolerance)} mm of their place and ${n(width * fact.tolerance)} mm of their width`);
      }
      case "thread": {
        const { tree } = solids.get(fact.file)!, lines = 72, { low, high, pitch, width, tolerance, at: [x, y, z] = [0, 0, 0] } = fact, step = pitch / lines;
        const sides = Array.from({ length: lines }, (_, i) => {
          const a = (i / lines) * 2 * Math.PI, p = fact.radius * Math.cos(a), q = fact.radius * Math.sin(a);
          const at = (up: number): Vec => (fact.axis === "x" ? [x + up, y + p, z + q] : fact.axis === "y" ? [x + q, y + up, z + p] : [x + p, y + q, z + up]);
          return tree.stretches(at(low), at(high)).filter((s) => s.depth > 0).map((s) => ({ side: i, middle: low + (s.from + s.to) / 2, wide: s.to - s.from }));
        });
        const fits = (r: { wide: number }) => Math.abs(r.wide - width) <= tolerance, far = (r: { middle: number }) => Math.abs(r.middle - (low + high) / 2);
        const start = sides.flat().filter(fits).sort((r, s) => far(r) - far(s))[0];
        if (!start) return say(false, `no ridge that is ${n(width)} mm wide`);
        // follows the ridge both ways, as long as each step finds it at its width where the steady rise puts it
        const follow = (way: 1 | -1) => {
          for (let steps = 1; ; steps++) {
            const due = start.middle + way * steps * step;
            if (!sides[(((start.side + way * steps) % lines) + lines) % lines].some((r) => fits(r) && Math.abs(r.middle - due) <= tolerance)) return steps - 1;
          }
        };
        const climb = (follow(1) + follow(-1)) * step;
        // the places looked at may miss up to one step at each end
        return say(climb + 2 * step >= fact.climb, `even over ${n(climb)} mm of its rise`);
      }
      case "letters": {
        const { tree, triangles } = solids.get(fact.file)!, { boxes } = sectionOf(triangles, 2, fact.at);
        if (boxes.length !== fact.letters.length) return say(false, some(boxes.length, "letter"));
        const wrong = fact.letters.flatMap(({ inside, outside }, i) => {
          const { low, high } = boxes[i], solid = ([a, b]: [number, number]) => tree.depth([low[0] + a * (high[0] - low[0]), low[1] + b * (high[1] - low[1]), fact.at]) > 0;
          const off = [...inside.filter((p) => !solid(p)).map((p) => `air at ${list(p)}`), ...outside.filter(solid).map((p) => `material at ${list(p)}`)];
          return off.length ? [`letter ${i + 1} is no ${fact.letters[i].name}: ${off.join(", ")}`] : [];
        });
        return say(wrong.length === 0, wrong.length ? wrong.join("; ") : fact.letters.map((l) => l.name).join(" "));
      }
      case "thin": { const share = thinShare(solids.get(fact.file)!, fact.limit, effort.points); return say(share <= fact.share, `${n(share * 100)}%`); }
      case "wall": {
        const [low, high] = fact.between ?? [[-FAR_OUT, -FAR_OUT, -FAR_OUT], [FAR_OUT, FAR_OUT, FAR_OUT]], most = 2 * fact.atLeast;
        const least = thinnestWall(solids.get(fact.file)!, most, 10 * effort.points, low, high, fact.lean);
        return say(least >= fact.atLeast, least === most ? `${n(most)} mm or more` : `${n(least)} mm`);
      }
      case "sharp": { const long = sharpLength(solids.get(fact.file)!.triangles, fact.degrees); return say(long <= fact.length, `${n(long)} mm`); }
      case "starts": {
        const found = startsOf(printed.get(fact.file)!), allowed = fact.allowed.flatMap((a) => Array.from({ length: a.count }, () => a));
        const users: (Start | undefined)[] = allowed.map(() => undefined);
        // whoever holds an allowance makes room if another one fits it too, so their order does not matter
        const allow = (s: Start, asked: Set<number>): boolean => allowed.some((a, i) => {
          if (asked.has(i) || a.what !== s.what || !within(s.height, a.height) || (a.what !== "point" && s.length > a.length)) return false;
          asked.add(i);
          const user = users[i];
          if (user && !allow(user, asked)) return false;
          users[i] = s;
          return true;
        });
        const extra = found.filter((s) => !allow(s, new Set()));
        const said = (places: Start[]) => {
          // the same place often comes back all along a part
          const alike = new Map<string, Start[]>();
          for (const s of places) { const key = `${s.what} ${s.height.toFixed(2)} ${s.length.toFixed(2)}`; alike.set(key, [...(alike.get(key) ?? []), s]); }
          return [...alike.values()].map((same) => {
            const { what, height, length } = same[0], count = same.length > 1 ? some(same.length, what) : `${what === "edge" ? "an" : "a"} ${what}`;
            return `${count} ${n(height)} mm above the bed${what === "point" ? "" : `, ${n(length)} mm long`}`;
          }).join("; ");
        };
        const named = found.filter((s) => !extra.includes(s));
        return say(extra.length === 0, [extra.length ? said(extra) : "", named.length ? `allowed: ${said(named)}` : ""].filter(Boolean).join("; ") || "none");
      }
      case "overhang": { const area = hangingArea(printed.get(fact.file)!, fact.degrees); return say(area <= fact.area, `${n(area)} mm²`); }
      case "bed": { const area = bedArea(printed.get(fact.file)!); return say(area >= fact.area, `${n(area)} mm²`); }
      case "seam": {
        const [part, other] = fact.between, seam = seamOf(solids.get(part)!, solids.get(other)!.tree, fact.off, effort.points);
        return say(!seam.overlap && within(seam.open, fact.open), `${n(seam.open)} mm² open${seam.overlap ? `, and ${part} reaches into ${other} at ${list(seam.overlap)}` : ""}`);
      }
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
      case "sunk": {
        const steps = fact.steps * effort.finer, rests = new Map<string, { sunk: number; onto: string; time: number }[]>();
        for (let i = 0; i <= steps; i++) {
          const time = i / steps, start = fact.motion(time), pose: Record<string, Move> = { ...start };
          for (const [name, onto] of fact.order) {
            const room = (sunk: number) => {
              pose[name] = then(start[name] ?? STILL, shift(...scale(fact.down, sunk)));
              return onto.reduce((least, other) => { const room = gap([name, other], pose, least.room); return room < least.room ? { room, other } : least; }, { room: FAR, other: "nothing" });
            };
            let sunk = 0, now = room(0);
            // flat pieces may touch from above once the piece below has dropped, and part again right away
            while (now.room < FILM && sunk < 5 * FILM) now = room((sunk += FILM / 4));
            if (now.room < FILM) return say(false, `${name} touches ${now.other} at ${n(time * 100)}% of the way, before it sinks`);
            // how much of each step brings it closer. On a slope that is only a part
            let closing = 1;
            while (sunk < FAR) {
              // no piece gets closer to another by more than it moves, so the room at both ends of a step has to cover all of it.
              // Past a wall it goes on in small steps
              const safe = (at: number) => Math.max(at - FILM, FILM / 4);
              const step = (2 * safe(now.room)) / (1 + closing), there = room(sunk + step);
              const met = there.room < 0.9 * FILM && there.room < now.room;
              // a longer step that meets something would end too high
              if (step > 1.0001 * safe(now.room) && (met || step > safe(now.room) + safe(there.room))) { closing = 1; continue; }
              if (met) { now = there; break; }
              closing = Math.min(1, Math.max(0, (now.room - there.room) / step));
              sunk += step;
              now = there;
            }
            if (sunk >= FAR) return say(false, `${name} sinks by ${FAR} mm or more at ${n(time * 100)}% of the way`);
            room(sunk);
            rests.set(name, [...(rests.get(name) ?? []), { sunk, onto: now.other, time }]);
          }
        }
        const climbs = [...rests].map(([name, all]) => {
          const low = all.reduce((a, b) => (b.sunk > a.sunk ? b : a)), high = all.reduce((a, b) => (b.sunk < a.sunk ? b : a));
          return { name, low, high, by: low.sunk - high.sunk };
        });
        return say(climbs.every((c) => c.by <= fact.climb), climbs.map(({ name, low, high, by }) => by <= fact.climb ? `${name} sinks ${n(low.sunk)} onto ${low.onto}` : `${name} sinks ${n(low.sunk)} onto ${low.onto}, but only ${n(high.sunk)} onto ${high.onto} at ${n(high.time * 100)}% of the way`).join(", "));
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

/** The files and pieces that a fact looks at */
function namesIn(fact: Fact): string[] {
  if ("file" in fact) return [fact.file];
  if ("piece" in fact) return [fact.piece];
  if ("between" in fact) return fact.between;
  return fact.kind === "free" ? fact.pairs.flat() : fact.order.flatMap(([piece, onto]) => [piece, ...onto]);
}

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

/** The first places of a list. `verify/ladder/targets/` has all of them */
const places = (at: Vec[]) => `${at.slice(0, 12).map((p) => `(${list(p)})`).join(" ")}${at.length > 12 ? ` and ${at.length - 12} more like them` : ""}`;

/** What a fact asks for, in words */
export function wanted(fact: Fact): string {
  switch (fact.kind) {
    case "bodies": return `${fact.count} separate ${fact.count === 1 ? "body" : "bodies"} in ${fact.file}`;
    case "tunnels": return `${fact.count} ${fact.count === 1 ? "way" : "ways"} through ${fact.piece}`;
    case "bounds": return `${fact.file} from ${list(fact.low)} to ${list(fact.high)} within ${fact.tolerance}`;
    case "volume": return `${fact.piece} of ${range(fact.range)} mm³`;
    case "section": return `${fact.file} cut at ${fact.axis} = ${n(fact.at)}: ${range(fact.area)} mm²${fact.outlines === undefined ? "" : `, ${some(fact.outlines, "outline")}`}${fact.holes === undefined ? "" : `, ${some(fact.holes, "hole")}`}${fact.holesInEach ? `, with ${fact.holesInEach.join(", ")} holes from left to right` : ""}${Object.entries(fact.reach ?? {}).map(([axis, [low, high, tolerance]]) => `, ${axis} from ${n(low)} to ${n(high)} within ${tolerance}`).join("")}`;
    case "line": return `${fact.file} from ${list(fact.from)} to ${list(fact.to)}: ${fact.lengths.map((x, i) => `${n(x)} ${i % 2 ? "air" : "material"}`).join(", ")}, after ${n(fact.start)} of air, within ${fact.tolerance}`;
    case "round": return `${fact.file}: ${fact.at.length === 1 ? `a round ${fact.what}` : `round ${fact.what}s`} along ${["x", "y", "z"].find((_, k) => fact.along[k] === 1) ?? `(${list(fact.along)})`} at ${places(fact.at)}, with ${fact.what === "hole" ? `only air ${n(fact.air)} mm and only material ${n(fact.material)} mm` : `only material ${n(fact.material)} mm and only air ${n(fact.air)} mm`} from the middle`;
    case "pattern": return `${fact.file} cut at ${fact.axis} = ${list(fact.heights)}: ${fact.at.length} round holes at ${places(fact.at)}, each with its whole edge between ${n(fact.air)} and ${n(fact.material)} mm from the middle`;
    case "teeth": return `${fact.piece}: ${fact.count} evenly spaced teeth, ${fact.radii.map((r, k) => { const width = fact.widths[k]; return width === undefined ? `open between them at ${n(r)} mm` : `${n(width)}° wide at ${n(r)} mm`; }).join(", ")} from the middle${fact.turned.some((a) => a) ? `, turned by ${list(fact.turned)}° at heights of ${list(fact.heights)}` : `, at heights of ${list(fact.heights)}`}, within ${n(2 * fact.tolerance)} mm`;
    case "thread": return `${fact.file}: a right-hand ridge that rises ${n(fact.pitch)} mm per turn and is ${n(fact.width)} mm wide at ${n(fact.radius)} mm from ${fact.at ? `the line along ${fact.axis ?? "z"} through ${list(fact.at)}` : "the middle"}, both within ${fact.tolerance}. It lies between ${fact.at ? "" : "z = "}${n(fact.low)} and ${n(fact.high)}${fact.at ? " on it" : ""}, and climbs at least ${n(fact.climb)} mm without a break`;
    case "letters": return `${fact.file} cut at z = ${n(fact.at)} shows ${fact.letters.map((l) => `${l.name} (${[l.inside.length ? `material at ${l.inside.map((p) => `(${list(p)})`).join(" ")}` : "", l.outside.length ? `air at ${l.outside.map((p) => `(${list(p)})`).join(" ")}` : ""].filter(Boolean).join(", ")})`).join(", ")}, as shares of the width and height of each letter`;
    case "points": return `${fact.file}: ${[fact.inside.length ? `material at ${places(fact.inside)}` : "", fact.outside.length ? `air at ${places(fact.outside)}` : ""].filter(Boolean).join(", ")}`;
    case "wall": return `no wall of ${fact.file} is thinner than ${fact.atLeast} mm${fact.between ? `, from ${list(fact.between[0])} to ${list(fact.between[1])}` : ""}${fact.lean !== undefined ? `, where its sides are within ${fact.lean}° of parallel` : ""}`;
    case "thin": return `at most ${n(fact.share * 100)}% of the surface of ${fact.file} has less than ${fact.limit} mm behind it`;
    case "sharp": return `at most ${n(fact.length)} mm of edges on ${fact.file} that bend by more than ${fact.degrees}°`;
    case "overhang": return `at most ${n(fact.area)} mm² of ${fact.file} hangs more than ${fact.degrees}° from upright`;
    case "starts": return fact.allowed.length === 0 ? `no layer of ${fact.file} starts in the air`
      : `only these layers of ${fact.file} start in the air: ${fact.allowed.map((a) => `${some(a.count, a.what)}, ${range(a.height)} mm above the bed${a.what === "point" ? "" : ` and at most ${n(a.length)} mm long`}`).join(", ")}`;
    case "bed": return `at least ${n(fact.area)} mm² of ${fact.file} on the bed`;
    case "seam": return `${fact.between.join(" lies against ")} within ${n(fact.off)} mm, apart from ${range(fact.open)} mm² of its surface, and they do not overlap`;
    case "gap": return `${range(fact.range)} mm between ${fact.between.join(" and ")}${fact.pose ? " in this position" : ""}`;
    case "free": return `at least ${n(fact.atLeast)} mm between ${fact.pairs.map((p) => p.join(" and ")).join(", ")} all the way`;
    case "sunk": return `after ${fact.order.map(([name, onto]) => `${name} has sunk onto ${onto.join(" or ")}`).join(", ")} along ${list(fact.down)}, no piece has to climb by more than ${n(fact.climb)} mm all the way`;
    case "blocked": return `${fact.between.join(" and ")} stop each other: ${Object.keys(fact.motions).join(", ")}`;
  }
}
