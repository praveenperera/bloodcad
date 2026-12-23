// parts that join two sizes
import { roomAt, type Still, Body } from "../hold.ts";
import type { Request } from "../request.ts";
import type { Scene } from "../scene.ts";
import { ball, placed, rod } from "../shapes.ts";
import { pipe } from "../things.ts";
import { add, length, place, shift, sub, type Vec } from "../../ladder/vec.ts";

/** Whether a ball finds a way from inside of one pipe through the part into another one, around any bend */
export function passes(scene: Scene, first: string, second: string, wide: number): { ok: boolean; measured: string } {
  const [a, b] = [first, second].map((name) => scene.things(name)[0]), body = new Body(ball(wide));
  // a stopper in each pipe, so that the ball cannot leave at its far end and come back from the outside
  const still: Still = [...scene.parts.map((p) => ({ tree: p.body.tree })), ...[a, b].flatMap((pipe) => [{ tree: pipe.least.tree.moved(pipe.line.place) }, { tree: new Body(placed(rod(wide * 1.6, 5, 45), pipe.line.place)).tree }])];
  const start = place(a.line.place, [0, 0, 30]), end = place(b.line.place, [0, 0, 30]), seen = new Set(["0 0 0"]), open: { by: Vec; far: number }[] = [{ by: [0, 0, 0], far: length(sub(end, start)) }];
  let closest = Infinity, last = start;
  // it tries every step of 1 mm to any side, and goes on from the place that is closest to the end. If a pipe is not in the part at
  // all, there is no end to the places outside
  while (open.length && seen.size < 30_000) {
    const [{ by: from, far }] = open.splice(open.reduce((best, { far }, i) => (far < open[best].far ? i : best), 0), 1), here = add(start, from);
    if (far < 1) return { ok: true, measured: "it rolls through" };
    if (far < closest) { closest = far; last = here; }
    for (const step of SIDES) {
      const by = add(from, step), key = by.join(" ");
      if (seen.has(key)) continue;
      seen.add(key);
      if (roomAt(body, shift(...add(start, by)), still, 0.01) > 0) open.push({ by, far: length(sub(end, add(start, by))) });
    }
  }
  return { ok: false, measured: `it gets no further than ${last.map((x) => x.toFixed(0)).join(" ")}` };
}
const SIDES: Vec[] = [[0, 0, -1], [0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]];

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
  ],
  judge: ["Does the inside get narrower without a step where leaves would get stuck?"],
}];
