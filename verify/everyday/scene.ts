// reads an answer and puts its pieces and the real things where they belong
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { boundsOf, joinNear, moved, read3mf, readMesh, solidOf, type Solid, type Triangles } from "../ladder/mesh.ts";
import { STILL, then, type Move } from "../ladder/vec.ts";
import { parse3mf } from "../threemf.ts";
import { Body } from "./hold.ts";
import { endOf, readPlaces, type Line } from "./places.ts";
import type { Request, Thing } from "./request.ts";
import { together } from "./shapes.ts";

export type Outcome = { id: string; ok: boolean; wanted: string; measured: string };

/** One piece. `print` is how its file has it, and `body` is where it is used */
export type Part = { kind: "piece"; name: string; line: Line; print: Solid; body: Body };
/** One thing, with its smallest and largest size the way they are described, before they are moved to their place */
export type Real = { kind: "thing"; name: string; line: Line; thing: Thing; least: Body; most: Body };
/** What prints in one go: usually a piece, and several if they come out of the printer inside each other */
export type Plate = { name: string; parts: Part[]; mesh: Triangles };

export class Scene {
  readonly request: Request;
  /** In the order in which they are put together */
  readonly items: (Part | Real)[];
  readonly plates: Plate[];
  readonly before?: () => Scene;
  constructor(request: Request, items: (Part | Real)[], plates: Plate[], before?: () => Scene) {
    this.request = request; this.items = items; this.plates = plates; this.before = before;
  }
  get parts(): Part[] { return this.items.filter((i) => i.kind === "piece"); }
  get reals(): Real[] { return this.items.filter((i) => i.kind === "thing"); }
  /** All things with a name, whatever their number */
  things(name: string): Real[] { return this.reals.filter((r) => r.thing.name === name); }
  /** The answer that this one goes on from. It is only read when a rule needs it, so that a lost one spoils nothing else */
  earlier(): Scene {
    try { return this.before!(); } catch (error) { throw error instanceof Unreadable ? new Unreadable(`the answer to "${this.request.after}", which this one goes on from: ${error.message}`) : error; }
  }
  part(name: string): Part { return this.parts.find((p) => p.name === name)!; }
  /** All pieces as one mesh, in use */
  whole(): Triangles { return together(...this.parts.map((p) => p.body.triangles)); }
  /** The box around all pieces, in use */
  size(): { low: number[]; high: number[]; size: number[] } { const { low, high } = boundsOf(this.whole()); return { low, high, size: high.map((h, k) => h - low[k]) }; }
}

/** The files do not say what they should, so that nothing can be measured */
export class Unreadable extends Error {}

/** Where the mesh files of an answer are */
export const meshesIn = (folder: string): string[] => (existsSync(folder) && statSync(folder).isDirectory() ? readdirSync(folder).filter((n) => /^[^.].*\.(stl|3mf)$/i.test(n)).sort() : []);

/** Reads the pieces from the files of a folder, each with the number of the file it came from. `known` are the names in places.txt */
function readPieces(folder: string, known: string[]): { name: string; file: number; mesh: Triangles }[] {
  const files = meshesIn(folder), found: { name: string; file: number; mesh: Triangles }[] = [];
  files.forEach((file, i) => {
    const path = join(folder, file), stem = file.replace(/\.[^.]*$/, "").toLowerCase();
    if (/\.stl$/i.test(file)) { found.push({ name: stem, file: i, mesh: readMesh(path) }); return; }
    const { items, objects } = parse3mf(readFileSync(path), path, true), names = items.map(({ id }) => objects.get(id)?.name);
    // many tools give an only object a name of their own, and then the file has the right one
    if (items.length === 1) { const own = names[0]?.toLowerCase(); found.push({ name: own !== undefined && known.includes(own) ? own : stem, file: i, mesh: readMesh(path) }); return; }
    const own = names.map((name) => { if (!name) throw new Unreadable(`${file} has several objects, and one has no name`); return name; });
    if (new Set(own).size < own.length) throw new Unreadable(`${file} has two objects with the same name`);
    for (const [name, mesh] of read3mf(path, own)) found.push({ name: name.toLowerCase(), file: i, mesh });
  });
  for (const [i, { name }] of found.entries()) if (found.findIndex((f) => f.name === name) < i) throw new Unreadable(`two pieces are named "${name}"`);
  return found;
}

const list = (names: string[]) => names.map((n) => `"${n}"`).join(", ");

/** Reads an answer, and says what is wrong if its files do not fit the request */
export function readScene(request: Request, folder: string, before?: () => Scene): Scene {
  try {
    if (meshesIn(folder).length === 0) throw new Unreadable("there is no STL or 3MF file");
    const path = join(folder, "places.txt");
    if (!existsSync(path)) throw new Unreadable("there is no places.txt");
    const { lines, together: groups } = readPlaces(readFileSync(path, "utf8")), pieces = readPieces(folder, lines.map((l) => l.name));
    const wanted = request.things.flatMap((thing) => (thing.count ? Array.from({ length: thing.count }, (_, i) => ({ thing, name: `${thing.name} ${i + 1}` })) : [{ thing, name: thing.name }]));
    const needed = [...(request.pieces ?? []).map((p) => p.name)].filter((name) => !pieces.some((p) => p.name === name));
    if (needed.length) throw new Unreadable(`there is no piece ${list(needed)}, only ${list(pieces.map((p) => p.name))}`);
    const clash = pieces.find((p) => wanted.some((w) => w.name === p.name));
    if (clash) throw new Unreadable(`the piece "${clash.name}" has the name of a thing`);
    const missing = [...pieces, ...wanted].filter(({ name }) => !lines.some((l) => l.name === name)).map((m) => m.name);
    if (missing.length) throw new Unreadable(`places.txt has no line for ${list(missing)}`);
    const bodies = new Map<string, { least: Body; most: Body }>();
    const items = lines.map((line): Part | Real => {
      const piece = pieces.find((p) => p.name === line.name);
      if (piece) {
        const { triangles } = joinNear(piece.mesh), print = solidOf(triangles);
        return { kind: "piece", name: line.name, line, print, body: new Body(moved(print.triangles, line.place)) };
      }
      const real = wanted.find((w) => w.name === line.name);
      if (!real) throw new Unreadable(`places.txt has a line for "${line.name}", which is neither a piece nor a thing of this request`);
      const { thing } = real;
      if (!bodies.has(thing.name)) bodies.set(thing.name, { least: new Body(thing.least), most: new Body(thing.most) });
      return { kind: "thing", name: line.name, line, thing, ...bodies.get(thing.name)! };
    });
    const parts = items.filter((i) => i.kind === "piece"), names = parts.map((p) => p.name);
    for (const name of groups.flat()) if (!names.includes(name)) throw new Unreadable(`"print together" names "${name}", which is no piece`);
    return new Scene(request, items, platesOf(parts, groups, pieces, request.colors === true), before);
  } catch (error) {
    if (error instanceof Unreadable) throw error;
    // the readers of meshes and lines say what they could not read
    throw new Unreadable(error instanceof Error ? error.message : String(error));
  }
}

/** Finds out which pieces share a print. Objects of one 3MF file do if the boxes around them overlap */
function platesOf(parts: Part[], groups: string[][], pieces: { name: string; file: number }[], colors: boolean): Plate[] {
  const group = parts.map((_, i) => i), join = (a: number, b: number) => { const [from, to] = [group[a], group[b]]; group.forEach((g, i) => { if (g === from) group[i] = to; }); };
  const at = (name: string) => parts.findIndex((p) => p.name === name);
  for (const names of groups) for (const name of names) join(at(name), at(names[0]));
  const boxes = parts.map((p) => boundsOf(p.print.triangles)), file = (i: number) => pieces.find((p) => p.name === parts[i].name)!.file;
  parts.forEach((_, a) => parts.forEach((_, b) => {
    if (a < b && (colors || (file(a) === file(b) && [0, 1, 2].every((k) => boxes[a].low[k] < boxes[b].high[k] && boxes[b].low[k] < boxes[a].high[k])))) join(a, b);
  }));
  return [...new Set(group)].map((g) => { const own = parts.filter((_, i) => group[i] === g); return { name: own.map((p) => p.name).join(" + "), parts: own, mesh: together(...own.map((p) => p.print.triangles)) }; });
}

/** Where something is while everything above its line stands still: at its place, or away if its line is further down */
export const away = (line: Line): Move => endOf(line.out);
export const put = (item: Part | Real, move: Move = STILL): Move => (item.kind === "piece" ? move : then(item.line.place, move));
