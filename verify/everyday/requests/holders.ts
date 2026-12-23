// things that hold something on a desk or a wall
import { tilted } from "../hold.ts";
import type { Request } from "../request.ts";
import { block } from "../shapes.ts";
import { headphones } from "../things.ts";

/** A desk top is off by a few tenths of a mm from what its owner says */
const desk = (thick: number) => ({
  name: "desk", fixed: true as const, least: block([-400, -400, -thick + 0.3], [0, 400, 0]), most: block([-400, -400, -thick - 0.2], [0, 400, 0]),
  pose: "the desk top. Its upper side is at z = 0, its front edge is at x = 0, and from there it goes toward -x and far along y both ways",
});

export const holders: Request[] = [{
  id: "headphone-hook", sort: "load", title: "Headphone hook for a desk",
  ask: "I want a hook for my headphones at the front edge of my desk. The desk top is 25 mm thick, and I don't want to drill or glue anything, the hook should just push on. The headphones must not slide off when somebody bumps into the desk.",
  things: [desk(25), {
    name: "headphones", ...headphones, near: 3,
    pose: "the headphones, hanging. The headband goes along y in an arch, with the middle of its underside at the origin and both ear cups below. It is wide along x",
  }],
  pieces: [{ name: "hook", what: "the piece that goes on the desk" }],
  rules: [
    { id: "goes on the desk", kind: "opens", piece: "hook", snap: 1, why: "a clamp may be up to 1 mm narrower than the desk and spring open" },
    { id: "stays on the desk", kind: "mounted", on: ["desk"], ways: [[0, 0, -1], ...tilted(5, 4)], most: 4, why: "with the headphones on it, the hook leans by its play and then stays" },
    { id: "keeps the headphones", kind: "held", what: "headphones", ways: [[0, 0, -1], ...tilted(12, 8)], most: 35, why: "a bump is like a tilt of 12°. A narrow band may slide along a wide hook until a rim stops it" },
    { id: "is strong enough", kind: "carries", thing: "headphones", newtons: 10, on: ["desk"], why: "headphones weigh up to 0.5 kg, and somebody pulls at them" },
  ],
  judge: ["Does the headband lie on a rounded or wide surface, so that it gets no dent?", "Does the hook keep out of the way of a person who sits at the desk?"],
}];
