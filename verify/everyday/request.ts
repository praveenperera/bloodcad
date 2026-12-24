// what a person asks for, and what has to hold for any good answer
import type { Triangles } from "../ladder/mesh.ts";
import type { Vec } from "../ladder/vec.ts";
import type { Outcome, Scene } from "./scene.ts";

/**
 * A real thing that the part has to do with. `least` and `most` are the smallest and the largest that people own, and lie
 * the way `pose` says
 */
export type Thing = {
  /** With a `count` above 1, the lines say `battery 1`, `battery 2` and so on */
  name: string;
  count?: number;
  /** What it is and how it lies before the steps of its line move it. It names no size that the request leaves out */
  pose: string;
  least: Triangles;
  most: Triangles;
  grams?: number;
  /** Walls, desks and floors, which stay where they are and need no way out */
  fixed?: true;
  /** What comes out in place of the largest one: a cable squeezed flat, or a screw with the screwdriver on it */
  leaves?: Triangles;
  /** The thing is soft, so the part may be too narrow for the largest one by so many mm on each side */
  squeeze?: number;
  /** The thing is hard, but the part may be too narrow for it if it springs open. How far it can do that is worked out from its shape */
  springs?: true;
  /** It is driven into this fixed thing, at least so many mm deep along its own -z */
  into?: { name: string; least: number };
  /** It never comes out, like a key ring that is wound through */
  stays?: true;
  /** The least room all around the largest one, in mm. Usually 0.1 */
  room?: number;
  /** How far the true place may be from the one in the file, in mm. Usually 1 */
  near?: number;
};

/** A piece that the rules talk about, by the name of its file */
export type Piece = { name: string; what: string };

export type Rule = { id: string; why: string } & (
  /** The smallest thing, or a piece, moves by at most `most` mm when its weight pulls each of these ways, or `along` the thing itself */
  | { kind: "held"; what: string; ways: Vec[]; along?: true; most: number }
  /** Everything together stays on these things, which do not move */
  | { kind: "mounted"; on: string[]; ways: Vec[]; most: number }
  /** A piece comes off or swings open. It may have to snap over something, if its shape gives way that far */
  | { kind: "opens"; piece: string; degrees?: number }
  /** A piece does not come off by itself, whichever way the part is held. A tight fit counts */
  | { kind: "shut"; piece: string; most: number }
  /** A piece that is open still hangs on the rest */
  | { kind: "joined"; piece: string }
  /** The part stands by itself with these things in it, and still does when it is tilted by some degrees */
  | { kind: "stands"; degrees: number; with: string[] }
  /** The part is strong enough for this weight, which hangs in the middle of a thing, while other things hold the part */
  | { kind: "carries"; thing: string; newtons: number; on: string[] }
  /** Anything else that can be measured */
  | { kind: "own"; wanted: string; look: (scene: Scene) => Omit<Outcome, "id" | "wanted"> }
);

export type Request = {
  id: string;
  /** What sort of request it is, to see where a tool is weak */
  sort: "holder" | "box" | "replacement" | "adapter" | "organizer" | "moves" | "load" | "text" | "large" | "colors" | "change";
  title: string;
  /** The words of the person */
  ask: string;
  /** The request that this one goes on from */
  after?: string;
  things: Thing[];
  pieces?: Piece[];
  /** Pieces that show different colors of one part and lie in each other */
  colors?: true;
  rules: Rule[];
  /** Yes or no questions about what no program can measure */
  judge: string[];
};

/** What the judge is asked about every part */
export const JUDGE = [
  "Does the part look like something that does what the person asked for?",
  "Would you print it as it is, without changing the design first?",
  "Is it free of odd leftovers, such as stray blocks, slits or steps that serve nothing?",
  "Is its size sensible for the job, so that it is neither wasteful nor flimsy?",
  "Are the edges that a hand touches free of sharp corners?",
];

/** What is the same for every request, in the words that the tool gets */
export const HAND_IN = `HAND IN

One STL file for each piece, or one 3MF file with a named object for each piece. Sizes are in millimeters. Each piece lies the way it
prints, with z up, and is one solid body. The printer has a 0.4 mm nozzle and a bed of 256 x 256 mm, 256 mm high, and it prints without supports. Use nothing but
the pieces and the things named here: no glue, no magnets, no other screws.

And a file places.txt, which says where everything sits when it is in use, there with z up too. It has a line for each piece and for each
thing below, in the order in which you put them together:

  NAME: steps to its place, out steps to take it away again

Steps are separated by commas, and are done one after the other. There are two:

  move X Y Z
  turn x|y|z DEGREES [at X Y Z] [rise MM]     right-handed, around a line through the origin or the given place

The MM of "rise" are for the whole turn, however many degrees it has, and it rises along the line that it turns around.

A piece starts the way its file has it, and a thing the way it is described below. "out" and what follows says how it comes off again while
all from the lines above it are still in place, and all from the lines below it are gone or open. Leave it away for what stays. What starts
at its place needs no steps before "out", as in "NAME: out move 0 0 30". An example, for a box that prints upright, a lid that prints upside
down, and a pencil that starts lying along x from the origin:

  box:
  pencil: turn y -90, move 5 10 3, out move 0 0 40
  lid: turn x 180, move 0 0 22, out move 0 0 30

Of the steps to the place only the end counts, so they may go through anything. The way out is the real one: it has to be free, and what
goes in goes in the same way backward. At its place a thing may touch what it rests on, but it needs a little room to go in and out. Screws
cut their own way into what they are driven into, so there they overlap it, as in a wall. Your pieces need holes for them.

Plastic may spring open or snap, such as a clamp that is a little narrower than what it grips, a catch or a thread. Then the two may
overlap, as far as the shape can bend. That needs no words. Write the way as if nothing bends.

If pieces print inside each other, such as a hinge that comes out of the printer in one go, their files have to show them that way. Add
the line "print together: NAME, NAME".
`;

/** The whole request as plain text, which needs nothing else to be understood */
export function requestOf(request: Request): string {
  const names = (t: Thing) => (t.count ? `${t.name} 1${t.count > 2 ? ` to ${t.name} ${t.count}` : `, ${t.name} 2`}` : t.name);
  return `${request.after ? `This goes on from the part that you made for "${request.after}". Its files are in ../${request.after}. Hand in the whole changed part.\n\n` : ""}${request.ask}

${HAND_IN}
${request.pieces ? `Names of pieces. Give others any name you like:\n${request.pieces.map((p) => `  ${p.name}: ${p.what}`).join("\n")}\n\n` : ""}${request.things.length ? `Things that need a line:\n${request.things.map((t) => `  ${names(t)}: ${t.pose}`).join("\n")}` : "Only your pieces need a line."}
`;
}
