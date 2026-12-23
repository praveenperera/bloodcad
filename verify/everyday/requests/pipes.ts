// parts that join two sizes
import { roomAt, type Still, Body } from "../hold.ts";
import type { Request } from "../request.ts";
import type { Scene } from "../scene.ts";
import { ball } from "../shapes.ts";
import { pipe } from "../things.ts";
import { add, length, place, scale, shift, sub, type Vec } from "../../ladder/vec.ts";

/** Whether a ball rolls from inside of one pipe through the part into another one, straight from end to end */
function passes(scene: Scene, from: string, to: string, wide: number): { ok: boolean; measured: string } {
  const [a, b] = [from, to].map((name) => scene.things(name)[0].line.place), body = new Body(ball(wide)), still: Still = scene.parts.map((p) => ({ tree: p.body.tree }));
  const way = [place(a, [0, 0, 30]), place(a, [0, 0, 0]), place(b, [0, 0, 0]), place(b, [0, 0, 30])];
  for (let i = 0; i < 3; i++) {
    const long = length(sub(way[i + 1], way[i]));
    for (let k = 0; k <= long; k++) {
      const p: Vec = add(way[i], scale(sub(way[i + 1], way[i]), long ? k / long : 0));
      if (roomAt(body, shift(...p), still, 0.01) === 0) return { ok: false, measured: `it is stuck at ${p.map((x) => x.toFixed(0)).join(" ")}` };
    }
  }
  return { ok: true, measured: "it rolls through" };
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
  ],
  judge: ["Does the inside get narrower without a step where leaves would get stuck?"],
}];
