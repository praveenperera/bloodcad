// parts that replace something lost or broken
import { driftOf, pullOf, roomAt } from "../hold.ts";
import type { Request } from "../request.ts";
import { block, lathe, rod, together, turned } from "../shapes.ts";
import { nutM4, sized } from "../things.ts";
import { place, STILL, then, turn } from "../../ladder/vec.ts";

/** The front of a drawer with an M4 screw that sticks out of it by 12 mm */
const front = (thick: number) => together(block([-150, 0, -80], [150, 18, 80]), turned(rod(thick, 13, -1), [1, 0, 0], 90));
/** The side of a cabinet with a hole of 5 mm, 11 mm deep, and one of the shelves of 16 to 19 mm that lie beside it */
const side = (hole: number) => turned(together(lathe([[hole / 2, 0], [60, 0], [60, 11], [hole / 2, 11]]), rod(120, 5, 11)), [0, 1, 0], -90);

export const replacements: Request[] = [{
  id: "drawer-knob", sort: "replacement", title: "Knob for a drawer",
  ask: "A knob of my kitchen drawer broke. The screw is still there, it comes through from the inside and sticks out of the front by 12 mm. It's an M4 screw, and I have the matching hex nuts. Can you make me a new knob, about 30 mm wide?",
  things: [
    { name: "nut", ...nutM4, pose: "an M4 hex nut. It lies on z = 0 around the z axis, with two of its flat sides facing x and -x. It goes into the knob before the knob goes onto the screw" },
    { name: "drawer", fixed: true, ...sized(front, 3.8, 4), pose: "the front of the drawer. Its surface is at y = 0, the room is on the side of -y, and the screw sticks out along -y from the origin" },
  ],
  pieces: [{ name: "knob", what: "the knob" }],
  rules: [
    {
      id: "the nut does not turn along", kind: "own", wanted: "the smallest nut runs into the knob when it is turned by 30° either way", why: "otherwise the knob cannot be screwed tight",
      look: (scene) => {
        const nut = scene.things("nut")[0], still = scene.parts.map((p) => ({ tree: p.body.tree })), axis = place([...nut.line.place.slice(0, 3), [0, 0, 0]] as unknown as typeof STILL, [0, 0, 1]), middle = place(nut.line.place, [0, 0, 1.5]);
        const free = [30, -30].filter((degrees) => roomAt(nut.least, then(nut.line.place, turn(axis, degrees, middle)), still, 1e-3) > 0);
        return { ok: free.length === 0, measured: free.length ? "it turns freely" : "it is held" };
      },
    },
    {
      id: "the nut stays when the knob is pulled", kind: "own", wanted: "the smallest nut moves by at most 2 mm toward the drawer, even with the drawer away", why: "the nut has to pull the drawer open",
      look: (scene) => {
        const nut = scene.things("nut")[0], { far } = driftOf(nut.least, nut.line.place, scene.parts.map((p) => ({ tree: p.body.tree })), [0, 1, 0], 3);
        return { ok: far <= 2, measured: far > 2 ? "it is pulled out of the knob" : `${far.toFixed(2)} mm` };
      },
    },
    {
      id: "the nut sits on the screw", kind: "own", wanted: "all of the nut is on the 12 mm of the screw, around the same line", why: "a nut that the screw does not reach holds nothing",
      look: (scene) => {
        const nut = scene.things("nut")[0], [a, b] = [0, 3.2].map((z) => place(nut.line.place, [0, 0, z])), off = Math.max(...[a, b].map((p) => Math.hypot(p[0], p[2]))), deep = Math.min(a[1], b[1]);
        return { ok: off <= 0.5 && deep >= -12.1, measured: `${off.toFixed(1)} mm beside the screw, and it ends ${(-deep).toFixed(1)} mm in front of the drawer` };
      },
    },
    { id: "a hand can grip it", kind: "own", wanted: "25 to 38 mm wide, and 15 to 45 mm in front of the drawer", why: "the person asked for about 30 mm", look: (scene) => {
      const { size, low } = scene.size(), wide = Math.max(size[0], size[2]);
      return { ok: wide >= 25 && wide <= 38 && low[1] <= -15 && low[1] >= -45, measured: `${wide.toFixed(1)} mm wide, ${(-low[1]).toFixed(1)} mm in front` };
    } },
  ],
  judge: ["Is there a rim or a narrow neck that fingers can pull at?"],
}, {
  id: "shelf-pin", sort: "load", title: "Pin that holds a shelf",
  ask: "One of the little pins that hold up the shelf in my cabinet is gone. The holes in the side of the cabinet are the usual 5 mm ones. Can you make a new one? There are heavy books on that shelf.",
  things: [
    { name: "side", fixed: true, least: side(5.1), most: side(4.95), pose: "the side of the cabinet with one of the holes. Its surface is at x = 0, the inside of the cabinet is on the side of +x, and the hole goes 11 mm deep along -x from the origin" },
    { name: "shelf", least: block([1, -80, 0], [15, 80, 16]), most: block([1, -80, 0], [15, 80, 19]), grams: 300, near: 2, pose: "the edge of the shelf, which lies level on the pin. Its underside is at z = 0, above the origin, so move it up or down to where it lies. It ends 1 mm from the side of the cabinet" },
  ],
  pieces: [{ name: "pin", what: "the pin" }],
  rules: [
    { id: "goes into the hole", kind: "opens", piece: "pin", why: "a wooden hole does not give way" },
    { id: "stays in the hole", kind: "mounted", on: ["side"], ways: [[0, 0, -1], [0, 0.17, -1], [0, -0.17, -1]], most: 2, why: "the weight of the shelf must not lever it out" },
    { id: "holds the shelf", kind: "own", wanted: "the shelf rests on it within 2.5 mm of its place, and at least 6 mm of the pin are below it", why: "the shelf must not slip off its end", look: (scene) => {
      const shelf = scene.things("shelf")[0], tree = scene.part("pin").body.tree, far = pullOf(shelf.least, shelf.line.place, [{ tree }], [[0, 0, -1]], 5), under = place(shelf.line.place, [0, 0, 0])[2] - far - 0.7;
      const reach = [-3, 0, 3].reduce((most, y) => Math.max(most, tree.stretches([1, y, under], [15, y, under]).reduce((end, s) => (s.depth > 0 ? s.to : end), 0)), 0);
      return { ok: far <= 2.5 && reach >= 6, measured: far > 2.5 ? "nothing is below the shelf" : `it sinks by ${far.toFixed(2)} mm, and ${reach.toFixed(1)} mm are below it` };
    } },
    { id: "is strong enough", kind: "carries", thing: "shelf", newtons: 40, on: ["side"], why: "16 kg of books and boards on four pins" },
  ],
  judge: ["Does the shelf lie on a flat surface rather than on a thin edge?"],
}];
