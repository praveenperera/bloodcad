// things that hold something on a desk or a wall
import { tilted } from "../hold.ts";
import type { Request, Rule } from "../request.ts";
import { add, place, type Vec } from "../../ladder/vec.ts";
import { block, rod, turned } from "../shapes.ts";
import { headphones, phone, tape, usbC, wall, woodScrew } from "../things.ts";

/** A desk top is off by a few tenths of a mm from what its owner says */
const desk = (thick: number) => ({
  name: "desk", fixed: true as const, springs: true as const, least: block([-400, -400, -thick + 0.3], [0, 400, 0]), most: block([-400, -400, -thick - 0.2], [0, 400, 0]),
  pose: "the desk top. Its upper side is at z = 0, its front edge is at x = 0, and from there it goes toward -x and far along y both ways",
});

const hanging = {
  name: "headphones", ...headphones, near: 3,
  pose: "the headphones, hanging. The headband goes along y in an arch, with the middle of its underside at the origin and both ear cups below. It is wide along x",
};
/** A cable of 3.5 to 5 mm. It is soft, and the lips of a clip give way too, so it leaves through a slot of 2.4 mm. That is more
 * than half of the smallest and almost half of the largest, and the cable does most of it, so the shape of the lips does not count here */
const cable = { least: turned(rod(3.5, 200, -100), [1, 0, 0], 90), most: turned(rod(5, 200, -100), [1, 0, 0], 90), leaves: turned(rod(2.4, 200, -100), [1, 0, 0], 90), squeeze: 0.3, grams: 10 };
const screws = { name: "screw", count: 2, ...woodScrew, into: { name: "wall", least: 20 } };
const OFF_THE_WALL: Vec[] = [[0, 0, -1], [0, -1, 0], [1, 0, 0], [-1, 0, 0]];
const bin = {
  things: [wall, screws, { name: "phone", ...phone, pose: "the phone in its case, standing on its short side with the screen toward -y. The middle of its underside is at the origin" }],
  rules: [
    { id: "stays on the wall", kind: "mounted", on: ["wall", "screw"], ways: OFF_THE_WALL, most: 3, why: "the heads of the screws have to hold it" },
    { id: "keeps the phone", kind: "held", what: "phone", ways: [[0, 0, -1], ...tilted(10, 8)], most: 60, why: "the phone may lean and slide inside, but not fall over the rim" },
    { id: "is strong enough", kind: "carries", thing: "phone", newtons: 15, on: ["wall", "screw"], why: "somebody will lean on it" },
  ] satisfies Rule[],
};

export const holders: Request[] = [{
  id: "headphone-hook", sort: "load", title: "Headphone hook for a desk",
  ask: "I want a hook for my headphones at the front edge of my desk. The desk top is 25 mm thick, and I don't want to drill or glue anything, the hook should just push on. The headphones must not slide off when somebody bumps into the desk.",
  things: [desk(25), hanging],
  pieces: [{ name: "hook", what: "the piece that goes on the desk" }],
  rules: [
    { id: "goes on the desk", kind: "opens", piece: "hook", why: "a clamp may be narrower than the desk if its jaws spring open, and a hand has to get it on" },
    { id: "stays on the desk", kind: "mounted", on: ["desk"], ways: [[0, 0, -1], ...tilted(5, 4)], most: 4, why: "with the headphones on it, the hook leans by its play and then stays" },
    { id: "keeps the headphones", kind: "held", what: "headphones", ways: [[0, 0, -1], ...tilted(12, 8)], most: 35, why: "a bump is like a tilt of 12°. A narrow band may slide along a wide hook until a rim stops it" },
    { id: "is strong enough", kind: "carries", thing: "headphones", newtons: 10, on: ["desk"], why: "headphones weigh up to 0.5 kg, and somebody pulls at them" },
  ],
  judge: ["Does the headband lie on a rounded or wide surface, so that it gets no dent?", "Does the hook keep out of the way of a person who sits at the desk?"],
}, {
  id: "headphone-hook-2", sort: "change", title: "The hook for a thicker desk and two headphones", after: "headphone-hook",
  ask: "The hook is great! Now I've got a new desk and its top is 38 mm thick. Can you change the hook so it fits that one? And my daughter wants to hang her headphones there too, so please make room for two pairs.",
  things: [desk(38), { ...hanging, count: 2 }],
  pieces: [{ name: "hook", what: "the piece that goes on the desk" }],
  rules: [
    { id: "goes on the desk", kind: "opens", piece: "hook", why: "as before" },
    { id: "stays on the desk", kind: "mounted", on: ["desk"], ways: [[0, 0, -1], ...tilted(5, 4)], most: 5, why: "as before, with twice the weight" },
    { id: "keeps the headphones", kind: "held", what: "headphones", ways: [[0, 0, -1], ...tilted(12, 8)], most: 80, why: "a narrow band may slide along the hook until a rim or the other band stops it" },
    { id: "is strong enough", kind: "carries", thing: "headphones", newtons: 20, on: ["desk"], why: "two pairs, and somebody pulls at them" },
  ],
  judge: ["Can each pair be taken off without moving the other one?", "Does it still look like the same hook, only changed?"],
}, {
  id: "tape-holder", sort: "holder", title: "Wall holder for a roll of tape",
  ask: "I need something for the garage wall that holds a roll of packing tape, the usual 50 mm wide one with the big cardboard core. I want to pull tape off the roll while it hangs there, and changing the roll should be quick. I have two 4 x 40 countersunk wood screws left over.",
  things: [wall, screws, { name: "tape", ...tape, pose: "the roll of tape. Its axis goes along z through the origin, and the origin is its middle" }],
  rules: [
    { id: "stays on the wall", kind: "mounted", on: ["wall", "screw"], ways: OFF_THE_WALL, most: 3, why: "the heads of the screws have to hold it" },
    { id: "keeps the roll", kind: "held", what: "tape", ways: [[0, 0, -1], ...tilted(12, 8)], most: 45, why: "the core is much wider than most pegs, so the roll may move a lot, but not off the peg" },
    { id: "is strong enough", kind: "carries", thing: "tape", newtons: 25, on: ["wall", "screw"], why: "pulling off tape takes far more force than the roll weighs" },
  ],
  judge: ["Can the roll turn while tape is pulled off?", "Can the roll be changed with one hand, without the screws?"],
}, {
  id: "wall-bin", sort: "holder", title: "Little box on the wall for a phone",
  ask: "Can you make me a small open box that I can screw to the wall next to the front door? My phone should go in there standing up, with its case on. I'd use two normal 4 x 40 countersunk screws.",
  things: bin.things, rules: bin.rules,
  judge: ["Can a hand get hold of the phone easily?", "Are the screws out of the way of the phone, so that they cannot scratch it?"],
}, {
  id: "wall-bin-2", sort: "change", title: "The box on the wall, deeper and with a hole for a cable", after: "wall-bin",
  ask: "Thanks, that works. Please make it 20 mm deeper from front to back, so my wallet fits in too, and add a hole in the bottom so I can pull the USB-C cable of my charger up through it. The plug has to fit through. Leave the rest as it is.",
  things: [...bin.things, { name: "plug", ...usbC, room: 0.25, pose: "the plug of the cable, with its metal end up and its cable hanging down along z. The middle of the upper end of its housing is at the origin. Put it into the hole. It has to come out downwards" }],
  rules: [...bin.rules, {
    id: "the cable comes up into the box", kind: "own", wanted: "the floor goes around the plug on at least 6 of 8 sides, and walls stand around it on at least 3 of 4 sides 30 mm higher", why: "a plug beside the box would fit as well",
    look: (scene) => {
      const at = place(scene.things("plug")[0].line.place, [0, 0, 0]), trees = scene.parts.map((p) => p.body.tree);
      const sides = (count: number, up: number) => Array.from({ length: count }, (_, k) => (2 * Math.PI * (k + 0.01)) / count).filter((a) => { const from = add(at, [0, 0, up]); return trees.some((tree) => tree.stretches(from, add(from, [300 * Math.cos(a), 300 * Math.sin(a), 0])).some((s) => s.depth > 0)); }).length;
      // the housing is 22 mm long, and the floor may be anywhere along it
      const floor = Math.max(...Array.from({ length: 23 }, (_, k) => sides(8, -k + 0.3))), walls = sides(4, 30);
      return { ok: floor >= 6 && walls >= 3, measured: `the floor on ${floor} sides, and walls on ${walls}` };
    },
  }, {
    id: "20 mm deeper, and nothing else", kind: "own", wanted: "20 mm more along y than before, and the same along x and z, all within 1.5 mm", why: "the person asked for this change only",
    look: (scene) => {
      const before = scene.earlier().size().size, more = scene.size().size.map((x, k) => x - before[k]);
      return { ok: more.every((x, k) => Math.abs(x - (k === 1 ? 20 : 0)) <= 1.5), measured: `${more.map((x) => x.toFixed(1)).join(", ")} mm more along x, y, z` };
    },
  }],
  judge: ["Is the hole where the cable can reach the lower end of the phone?", "Does it still look like the same box, only changed?"],
}, {
  id: "cable-clip", sort: "holder", title: "Clip for three charging cables",
  ask: "My three charging cables always fall behind the desk. I'd like a clip that sits on the desk top with one 4 x 40 wood screw, where I just press the cables in from above and pull them out again when I need them. They're normal round USB cables.",
  things: [
    { name: "desk", fixed: true, least: block([-300, -300, -45], [300, 300, 0]), most: block([-300, -300, -45], [300, 300, 0]), pose: "the desk top. Its upper side is at z = 0, and it is much larger than the clip" },
    { name: "screw", ...woodScrew, into: { name: "desk", least: 20 } },
    { name: "cable", count: 3, ...cable, pose: "a straight piece of cable along y, with its middle at the origin" },
  ],
  rules: [
    { id: "stays on the desk", kind: "mounted", on: ["desk", "screw"], ways: [[0, 0, 1]], most: 2, why: "the head of the screw has to hold it when a cable is pulled up" },
    { id: "keeps the cables", kind: "held", what: "cable", ways: [[0, 0, 1], [1, 0, 0], [-1, 0, 0]], most: 6, why: "a thin cable of 3.5 mm must not jump out when it is pulled" },
  ],
  judge: ["Do the cables go in from above without bending them sharply?"],
}];
