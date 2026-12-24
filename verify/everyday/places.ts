// reads places.txt, the few lines that say where everything sits and how it comes out again
import { scale, shift, STILL, then, turn, unit, type Move, type Vec } from "../ladder/vec.ts";

/** One movement. `part` runs from 0 to 1, and `length` is about how far the furthest point goes, in mm */
export type Step = { at: (part: number) => Move; length: number; way?: Vec; degrees: number; /** How far a turn rises on the way, as a thread does */ rise: number };
/** One line: a piece or a thing, how it gets to its place, and how it comes out */
export type Line = { name: string; place: Move; out: Step[] };
export type Places = {
  /** In the order in which a person puts them together */
  lines: Line[];
  /** Pieces whose files show them the way they lie beside or in each other in the printer */
  together: string[][];
};

const AXES: Record<string, Vec> = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1], "-x": [-1, 0, 0], "-y": [0, -1, 0], "-z": [0, 0, -1] };
const NUMBER = String.raw`[-+]?(?:\d+\.?\d*|\.\d+)`;
const STEP = new RegExp(String.raw`^(?:move\s+(${NUMBER})\s+(${NUMBER})\s+(${NUMBER})|turn\s+(-?[xyz])\s+(${NUMBER})(?:\s+at\s+(${NUMBER})\s+(${NUMBER})\s+(${NUMBER}))?(?:\s+rise\s+(${NUMBER}))?)$`, "i");

/** A lever for turns, since a file does not say how large a thing is */
const LEVER = 50;

function step(text: string, line: string): Step {
  const found = STEP.exec(text.trim());
  if (!found) throw new Error(`"${text.trim()}" in the line "${line}" is neither "move X Y Z" nor "turn x|y|z DEGREES [at X Y Z] [rise MM]"`);
  const [, x, y, z, axis, degrees, a, b, c, rise] = found;
  if (axis === undefined) {
    const by = [x, y, z].map(Number) as Vec, length = Math.hypot(...by);
    return { at: (part) => shift(by[0] * part, by[1] * part, by[2] * part), length, way: length > 0 ? by : undefined, degrees: 0, rise: 0 };
  }
  const way = AXES[axis.toLowerCase()], angle = Number(degrees), up = Number(rise ?? 0), middle = [a ?? 0, b ?? 0, c ?? 0].map(Number) as Vec;
  return { at: (part) => then(turn(way, angle * part, middle), shift(...(way.map((w) => w * up * part) as Vec))), length: Math.hypot((Math.abs(angle) * Math.PI * LEVER) / 180, up), degrees: angle, rise: up };
}
const steps = (text: string, line: string): Step[] => text.split(",").map((s) => s.trim()).filter(Boolean).map((s) => step(s, line));

/** Where a line of steps ends, and every place on the way there no more than `each` mm apart */
export function* along(out: Step[], each: number): Generator<Move> {
  let done: Move = STILL;
  for (const s of out) {
    const count = Math.max(1, Math.ceil(s.length / each));
    for (let i = 1; i <= count; i++) yield then(done, s.at(i / count));
    done = then(done, s.at(1));
  }
}
/** How much further a thing goes on after its last move, until nobody doubts that it is gone */
const GONE = 300;
/** The way in which something goes on after the last step, if that is a move. What ends with a turn hangs on a hinge, and stays */
const lastWay = (out: Step[]): Vec | undefined => out.at(-1)?.way;
export const isGone = (out: Step[]): boolean => lastWay(out) !== undefined;
/** The whole way out, no more than `each` mm apart, and then on until the thing is gone */
export function* outOf(out: Step[], each: number): Generator<Move> {
  yield* along(out, each);
  const way = lastWay(out), end = endOf(out);
  if (way) for (let far = 2; far <= GONE; far += far < 40 ? 1 : 4) yield then(end, shift(...scale(unit(way), far)));
}
export const endOf = (out: Step[]): Move => then(STILL, ...out.map((s) => s.at(1)));

export function readPlaces(text: string): Places {
  const lines: Line[] = [], together: string[][] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/#.*/, "").trim();
    if (!line) continue;
    const at = line.indexOf(":");
    if (at < 0) throw new Error(`the line "${line}" has no colon after a name`);
    const name = line.slice(0, at).trim().replace(/\.(stl|3mf)$/i, "").toLowerCase(), rest = line.slice(at + 1);
    if (name === "print together") { together.push(rest.split(",").map((n) => n.trim().replace(/\.(stl|3mf)$/i, "").toLowerCase()).filter(Boolean)); continue; }
    if (lines.some((l) => l.name === name)) throw new Error(`"${name}" has two lines`);
    const halves = rest.split(/\bout\b/i);
    if (halves.length > 2) throw new Error(`the line "${line}" says "out" twice`);
    lines.push({ name, place: endOf(steps(halves[0], line)), out: steps(halves[1] ?? "", line) });
  }
  return { lines, together };
}
