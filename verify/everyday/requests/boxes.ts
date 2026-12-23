// boxes that close
import { EVERY_WAY } from "../hold.ts";
import type { Request } from "../request.ts";
import { AA, cards } from "../things.ts";

export const boxes: Request[] = [{
  id: "battery-box", sort: "box", title: "Box for 8 AA batteries",
  ask: "I carry spare batteries in my bag and they fly around everywhere. Can you make me a box for 8 AA batteries, with a lid that stays shut in the bag? I should be able to get the batteries out without tools.",
  things: [{ name: "battery", count: 8, ...AA, pose: "an AA battery that stands on its flat end, with the middle of that end at the origin and its nub up" }],
  pieces: [{ name: "box", what: "the piece that the batteries go into" }, { name: "lid", what: "the piece that closes it" }],
  rules: [
    { id: "keeps every battery", kind: "held", what: "battery", ways: EVERY_WAY, most: 5, why: "with the lid on, a battery may rattle a little, whichever way the bag lies" },
    { id: "the lid comes off", kind: "opens", piece: "lid", snap: 0.8, why: "a wall of plastic gives way by less than 1 mm" },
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
    { id: "the lid swings open", kind: "opens", piece: "lid", degrees: 90, snap: 0.8, why: "below a right angle the lid is in the way of a hand" },
    { id: "the lid stays shut", kind: "shut", piece: "lid", most: 3, why: "a catch or a tight fit has to hold it" },
    { id: "the lid cannot get lost", kind: "joined", piece: "lid", why: "the hinge has to hold the open lid too" },
  ],
  judge: ["Is there a place for a fingernail to open the lid?", "Can a person get a single card out easily?", "Is the box flat enough for a pocket?"],
}];
