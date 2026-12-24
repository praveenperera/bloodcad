// boxes that close
import { EVERY_WAY, pullOf } from "../hold.ts";
import type { Request } from "../request.ts";
import { AA, cards, sized } from "../things.ts";
import { rod } from "../shapes.ts";
import { STILL } from "../../ladder/vec.ts";

export const boxes: Request[] = [{
  id: "battery-box", sort: "box", title: "Box for 8 AA batteries",
  ask: "I carry spare batteries in my bag and they fly around everywhere. Can you make me a box for 8 AA batteries, with a lid that stays shut in the bag? I should be able to get the batteries out without tools.",
  things: [{ name: "battery", count: 8, ...AA, pose: "an AA battery that stands on its flat end, with the middle of that end at the origin and its nub up" }],
  pieces: [{ name: "box", what: "the piece that the batteries go into" }, { name: "lid", what: "the piece that closes it" }],
  rules: [
    { id: "keeps every battery", kind: "held", what: "battery", ways: EVERY_WAY, most: 5, why: "with the lid on, a battery may rattle a little, whichever way the bag lies" },
    { id: "the lid comes off", kind: "opens", piece: "lid", why: "a catch may give way, but it must not break, and a hand has to open it" },
    { id: "the lid stays shut", kind: "shut", piece: "lid", most: 2, why: "a catch, a slide or a tight fit has to hold it" },
  ],
  judge: ["Can a finger get hold of a battery to take it out?", "Is it clear where to pull or push to open the lid?"],
}, {
  id: "card-box", sort: "moves", title: "Hinged box for bank cards",
  ask: "I'd like a flat little box for 10 plastic cards, the size of bank cards. The lid should be on a hinge so I can't lose it, and it shouldn't open by itself in my pocket. If the whole thing can come out of the printer in one go, even better.",
  things: [{ name: "cards", ...cards(10), pose: "the stack of 10 cards, lying flat. Its long side goes along x, the middle of its underside is at the origin" }],
  pieces: [{ name: "box", what: "the piece that the cards lie in" }, { name: "lid", what: "the piece that swings open" }],
  rules: [
    { id: "keeps the cards", kind: "held", what: "cards", ways: EVERY_WAY, most: 5, why: "with the lid shut, the cards may slide a little" },
    { id: "the lid swings open", kind: "opens", piece: "lid", degrees: 90, why: "below a right angle the lid is in the way of a hand" },
    { id: "the lid stays shut", kind: "shut", piece: "lid", most: 3, why: "a catch or a tight fit has to hold it" },
    { id: "the lid cannot get lost", kind: "joined", piece: "lid", why: "the hinge has to hold the open lid too" },
  ],
  judge: ["Is there a place for a fingernail to open the lid?", "Can a person get a single card out easily?", "Is the box flat enough for a pocket?"],
}, {
  id: "screw-jar", sort: "moves", title: "Little jar with a screw lid",
  ask: "I keep losing small screws. I'd like a round jar with a real screw-on lid, about 35 mm wide and 40 mm deep on the inside, so that a hundred or so little screws fit in. The lid should go on with a turn or two and stay on when the jar falls off the bench.",
  things: [{ name: "content", ...sized(([wide, high]: number[]) => rod(wide, high), [33, 36], [34, 38]), grams: 60, pose: "the screws, as a round heap that is a little smaller than the inside. It stands on z = 0 around the z axis" }],
  pieces: [{ name: "jar", what: "the jar" }, { name: "lid", what: "the lid" }],
  rules: [
    { id: "keeps the screws in", kind: "held", what: "content", ways: EVERY_WAY, most: 7, why: "with the lid on" },
    { id: "the lid screws off", kind: "opens", piece: "lid", degrees: 180, why: "less than half a turn is no screw. Nothing may be in the way while it turns and rises" },
    { id: "the lid stays on", kind: "own", wanted: "nobody can pull the lid off straight by 2 mm", why: "the thread has to hold it", look: (scene) => {
      const lid = scene.part("lid"), far = pullOf(lid.body, STILL, [{ tree: scene.part("jar").body.tree }], [[0, 0, 1]], 2.5);
      return { ok: far <= 2, measured: far > 2 ? "it comes off" : `${far.toFixed(2)} mm` };
    } },
  ],
  judge: ["Can a hand get a good grip on the lid?", "Is the thread coarse enough to print and to use?"],
}];
