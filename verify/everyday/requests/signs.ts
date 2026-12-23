// parts with words on them
import { biteOf, EVERY_WAY } from "../hold.ts";
import type { Request } from "../request.ts";
import type { Outcome, Scene } from "../scene.ts";
import { lathe, placed } from "../shapes.ts";
import { sized } from "../things.ts";
import { boundsOf, seamOf, sectionOf, solidOf, type Triangles } from "../../ladder/mesh.ts";
import { shift, STILL, then, turn } from "../../ladder/vec.ts";

/** Looks for a cut that shows this many letters with this many closed rings in them, whatever the font. The letters may be raised or cut in */
export function letters(mesh: Triangles, count: number, rings: number): Omit<Outcome, "id" | "wanted"> {
  const { low, high } = boundsOf(mesh), seen = new Set<string>();
  for (const axis of [0, 1, 2] as const) for (let at = low[axis] + 0.107; at < high[axis]; at += 0.2) {
    const { outlines, holes } = sectionOf(mesh, axis, at);
    // a rim or a hole for a ring adds an outline with a hole, or a hole, so the letters alone decide the difference
    if (outlines >= count && outlines <= count + 2 && outlines - holes === count - rings) return { ok: true, measured: `${count} raised letters` };
    // letters that are cut in are holes, and what is inside of their rings stands as an outline of its own
    if (outlines === rings + 1 && holes >= count && holes <= count + 2) return { ok: true, measured: `${count} letters that are cut in` };
    if (outlines + holes > 2) seen.add(`${outlines} outlines with ${holes} holes`);
  }
  return { ok: false, measured: seen.size ? `no cut shows them, only ${[...seen].slice(0, 5).join(", ")}` : "no cut shows any letters" };
}

/** A key ring lies in x and z, and the origin is the middle of its wire at the lowest place. It has two turns of wire */
const keyRing = ([wire, wide]: number[]) => placed(lathe(Array.from({ length: 16 }, (_, i) => { const a = (2 * Math.PI * i) / 16; return [wide / 2 + (wire / 2) * Math.cos(a), (wire / 2) * Math.sin(a)]; }), 48), then(turn([1, 0, 0], 90), shift(0, 0, wide / 2)));

const lettersOf = (scene: Scene) => scene.part("letters").print;

export const signs: Request[] = [{
  id: "key-tag", sort: "text", title: "Tag for the spare key",
  ask: "Please make a tag for our spare key that says SPARE in capital letters, big enough to read without glasses. It has to go on a normal key ring, and it should survive in a coat pocket.",
  things: [{ name: "ring", stays: true, ...sized(keyRing, [2, 24], [3, 30]), room: 0.15, grams: 5, pose: "the key ring. It stands in x and z, and the origin is in the middle of its wire at the lowest place. It is wound through the hole of the tag, so it needs no way out" }],
  rules: [
    { id: "stays on the ring", kind: "held", what: "ring", ways: EVERY_WAY, most: 32, why: "the ring may turn in the hole, but not leave it" },
    { id: "says SPARE", kind: "own", wanted: "a cut shows 5 letters, and 3 of them have a closed ring, as in P, A and R", why: "this holds for any usual font", look: (scene) => letters(scene.parts[0].print.triangles, 5, 3) },
    { id: "fits a pocket", kind: "own", wanted: "35 to 90 mm long, and at most 40 mm wide", why: "smaller letters cannot be read, and larger ones are in the way", look: (scene) => {
      const [, wide, long] = [...scene.size().size].sort((a, b) => a - b);
      return { ok: long >= 35 && long <= 90 && wide <= 40, measured: `${long.toFixed(0)} by ${wide.toFixed(0)} mm` };
    } },
  ],
  judge: ["Can you read the word SPARE, and is it spelled right?", "Are the letters large and clear enough?"],
}, {
  id: "door-sign", sort: "colors", title: "Door sign in two colors",
  ask: "My son wants a sign for the door of his room with his name on it, LEO. It should be about 15 cm wide, and the letters should have another color than the plate, my printer can do two. I'll stick it on with double-sided tape.",
  things: [], colors: true,
  pieces: [{ name: "plate", what: "all that has the first color" }, { name: "letters", what: "all that has the second color. Both files show their piece where it lies in the finished sign" }],
  rules: [
    { id: "says LEO", kind: "own", wanted: "the letters are 3 pieces, and 2 of them have no ring, unlike the O", why: "this holds for any usual font", look: (scene) => {
      const { triangles, bodies } = lettersOf(scene), { low, high } = boundsOf(triangles), size = high.map((h, k) => h - low[k]), axis = size.indexOf(Math.min(...size)) as 0 | 1 | 2;
      // each letter in its own middle, since they need not be equally high
      const cuts = bodies.map((body) => { const own = boundsOf(body.triangles); return sectionOf(body.triangles, axis, (own.low[axis] + own.high[axis]) / 2); });
      const outlines = cuts.reduce((sum, c) => sum + c.outlines, 0), holes = cuts.reduce((sum, c) => sum + c.holes, 0);
      return { ok: outlines === 3 && holes === 1, measured: `${outlines} outlines with ${holes} holes` };
    } },
    { id: "both colors make one part", kind: "own", wanted: "each letter lies against the plate, and they do not share any space", why: "a gap would let the letters fall off, and the slicer prints shared space twice", look: (scene) => {
      const plate = scene.part("plate"), own = lettersOf(scene), bite = biteOf(scene.part("letters").body, STILL, [{ tree: plate.body.tree }]);
      const loose = own.bodies.filter((body) => { const solid = solidOf(body.triangles); let area = 0; for (let i = 0; i < body.triangles.length; i += 9) { const [a, b, c] = [0, 3, 6].map((k) => body.triangles.subarray(i + k, i + k + 3)); area += Math.hypot((b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]), (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]), (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2; } return seamOf(solid, plate.print.tree, 0.05, 2000).open > 0.9 * area; }).length;
      return { ok: loose === 0 && bite <= 0.05, measured: loose ? `${loose} of ${own.bodies.length} letters touch nothing` : bite > 0.05 ? `they overlap by ${bite.toFixed(2)} mm` : "they lie against each other" };
    } },
    { id: "about 15 cm wide", kind: "own", wanted: "130 to 170 mm on its longest side", why: "the person asked for about 15 cm", look: (scene) => { const long = Math.max(...scene.size().size); return { ok: long >= 130 && long <= 170, measured: `${long.toFixed(0)} mm` }; } },
    { id: "can be stuck on", kind: "own", wanted: "at least 2000 mm² of flat back", why: "the tape needs a surface", look: (scene) => {
      let most = 0;
      const mesh = scene.whole(), { low, high } = boundsOf(mesh);
      for (const axis of [0, 1, 2] as const) for (const [at, step] of [[low[axis], 0.05], [high[axis], -0.05]]) most = Math.max(most, sectionOf(mesh, axis, at + step).area);
      return { ok: most >= 2000, measured: `${most.toFixed(0)} mm²` };
    } },
  ],
  judge: ["Can you read the name LEO from a few meters away, and is it spelled right?", "Do the letters stand out from the plate?"],
}];
