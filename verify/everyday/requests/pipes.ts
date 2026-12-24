// parts that join two sizes
import { Body, roomAt, undo, type Still } from "../hold.ts";
import type { Request } from "../request.ts";
import type { Scene } from "../scene.ts";
import { ball, placed, rod } from "../shapes.ts";
import { pipe } from "../things.ts";
import { add, length, place, scale, shift, sub, type Vec } from "../../ladder/vec.ts";

const SIDES: Vec[] = [[0, 0, -1], [0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]];
/** Everything that stops a ball: the part, both pipes, and a stopper in each, so that it does not leave at the far end */
const walls = (scene: Scene): Still => [...scene.parts.map((p) => ({ tree: p.body.tree })), ...scene.reals.flatMap((pipe) => [{ tree: pipe.least.tree.moved(pipe.line.place) }, { tree: new Body(placed(rod(36, 5, 45), pipe.line.place)).tree }])];
/**
 * Rolls a ball in steps to all sides, and goes on from the place that is closest to the end, where `left` is 0. Gives the closest
 * place it gets to. If a pipe is not in the part at all, there is no end to the places outside, so it gives up at some time
 */
function roll(still: Still, wide: number, start: Vec, step: number, left: (p: Vec) => number): { left: number; at: Vec } {
  const body = new Body(ball(wide)), seen = new Set(["0 0 0"]), open: { by: Vec; far: number }[] = [{ by: [0, 0, 0], far: left(start) }];
  let best = { left: Infinity, at: start };
  while (open.length && seen.size < 40_000) {
    const [{ by: from, far }] = open.splice(open.reduce((best, { far }, i) => (far < open[best].far ? i : best), 0), 1);
    if (far < best.left) best = { left: far, at: add(start, from) };
    if (far <= 0) break;
    for (const side of SIDES) {
      const by = add(from, scale(side, step)), key = by.join(" "), there = add(start, by);
      if (seen.has(key)) continue;
      seen.add(key);
      if (roomAt(body, shift(...there), still, 0.01) > 0) open.push({ by, far: left(there) });
    }
  }
  return best;
}
const said = (p: Vec) => p.map((x) => x.toFixed(0)).join(" ");
/** Inside of a pipe, 30 mm from its opening */
const inside = (scene: Scene, name: string): Vec => place(scene.things(name)[0].line.place, [0, 0, 30]);

/** Whether a ball finds a way from inside of one pipe through the part into another one, around any bend */
export function passes(scene: Scene, first: string, second: string, wide: number): { ok: boolean; measured: string } {
  const end = inside(scene, second), { left, at } = roll(walls(scene), wide, inside(scene, first), 1, (p) => Math.max(0, length(sub(end, p)) - 1));
  return { ok: left === 0, measured: left === 0 ? "it rolls through" : `it gets no further than ${said(at)}` };
}
/** Whether a small ball gets out of the part beside the pipes */
export function leaks(scene: Scene, first: string, wide: number): { ok: boolean; measured: string } {
  const { low, high } = scene.size(), back = scene.reals.map((pipe) => undo(pipe.line.place));
  // a pipe goes on beyond the part, and in there the water is where it should be
  const piped = (p: Vec) => back.some((move) => { const [x, y, z] = place(move, p); return z > 0 && Math.hypot(x, y) < 18; });
  const { left, at } = roll(walls(scene), wide, inside(scene, first), wide / 2, (p) => (piped(p) ? 1000 : Math.max(0, wide + Math.min(...p.map((x, k) => Math.min(x - low[k], high[k] - x))))));
  return { ok: left > 0, measured: left > 0 ? "it stays inside" : `it gets out near ${said(at)}` };
}

/** A pipe is pushed in along its own axis, and has to stop there and to sit without wobbling */
const PUSHED: Vec[] = [[0, 0, -1], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]];

export const pipes: Request[] = [{
  id: "pipe-adapter", sort: "adapter", title: "Adapter between two drain pipes",
  ask: "Behind the garden shed a 40 mm drain pipe should go on into a 32 mm one, and nobody sells the piece in between. Both numbers are the outside of the pipes. I want to push each pipe into one end of the part. It's only rain water, so it doesn't have to hold pressure.",
  things: [
    { name: "wide pipe", ...pipe(40), pose: "the end of the 40 mm pipe. The middle of its opening is at the origin, and the pipe goes up along +z from there" },
    { name: "narrow pipe", ...pipe(32), pose: "the end of the 32 mm pipe, the same way" },
  ],
  rules: [
    { id: "the wide pipe sits", kind: "held", what: "wide pipe", ways: PUSHED, along: true, most: 7, why: "the pipe is 200 mm long here. If it sits less than about 15 mm deep, or loosely, its middle swings further" },
    { id: "the narrow pipe sits", kind: "held", what: "narrow pipe", ways: PUSHED, along: true, most: 7, why: "as for the wide one" },
    { id: "water gets through", kind: "own", wanted: "a ball of 20 mm rolls from one pipe into the other", look: (scene) => passes(scene, "wide pipe", "narrow pipe", 20), why: "leaves must not clog it" },
    { id: "water stays inside", kind: "own", wanted: "a ball of 4 mm finds no way out beside the pipes", look: (scene) => leaks(scene, "wide pipe", 4), why: "rain water has no pressure, but it runs out of every hole" },
  ],
  judge: ["Does the inside get narrower without a step where leaves would get stuck?"],
}];
