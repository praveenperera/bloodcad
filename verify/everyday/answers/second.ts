// answers to everything that stands on a desk or hangs on a wall
import { block, common, cone, cut, join, prism, prismY, rod, slide, spin, type Shape } from "../../ladder/models/kit.ts";
import { answer } from "./answer.ts";

/** A hole for a countersunk screw of 4 mm. The head ends at `z`, and the screw goes toward -z */
const sunk = (x: number, y: number, z: number, wide = 4.5) => join(rod(wide / 2, 60, [x, y, z - 50]), cone(wide / 2, 4.35, 4.35 - wide / 2, [x, y, z - (4.35 - wide / 2)]), rod(4.35, 20, [x, y, z]));

const twoHooks = answer<"old" | "short" | "flat" | "thin">({
  request: "headphone-hook-2",
  make: (flaw) => {
    const slot = flaw === "old" ? 25.6 : 38.6, long = flaw === "short" ? 60 : 114, thick = flaw === "thin" ? 2.5 : 9, rim = flaw === "flat" ? 0.01 : 12, low = -slot - 30;
    const outline: [number, number][] = [[-55, -slot], [0, -slot], [0, 0], [-55, 0], [-55, 9], [9, 9], [9, low], [long, low], [long, low + rim], [long + 6, low + rim], [long + 6, low - thick], [0, low - thick], [0, -slot - 9], [-55, -slot - 9]];
    const spots = flaw === "short" ? [32, 36] : [32.5, 87.5], arm = prism(outline, 0, 30);
    return { pieces: { hook: flaw === "short" ? arm : join(arm, prism([[58, low - 1], [62, low - 1], [62, low + 12], [58, low + 12]], 0, 30)) }, places: `desk:\nhook: turn x 90, move 0 15 0, out move 80 0 0\n${spots.map((x, i) => `headphones ${i + 1}: move ${x} 0 ${low}, out move 0 0 14, move 200 0 0`).join("\n")}` };
  },
  flaws: {
    old: { what: "the slot still has the size of the old desk", caughtBy: ["fit: desk", "opens: goes on the desk"] },
    short: { what: "there is only room for one pair, so the second one is put into the first one", caughtBy: ["fit: nothing in the same place", "way: headphones *"] },
    flat: { what: "nothing holds the outer headphones at the end of the arm", caughtBy: ["held: keeps the headphones, headphones 2"] },
    thin: { what: "the arm is 2.5 mm thick", caughtBy: ["carries: is strong enough*"] },
  },
});

const tapeHolder = answer<"narrow" | "smooth" | "loose" | "hidden">({
  request: "tape-holder",
  make: (flaw) => {
    const peg = flaw === "narrow" ? 40 : 58, edge = flaw === "smooth" ? 20 : 28, x = flaw === "hidden" ? 23 : 45;
    const shape = join(block([-55, -20, 0], [55, 20, 6]), rod(20, peg + 8), ...(edge > 20 ? [cone(20, edge, 8, [0, 0, peg])] : []), rod(edge, 2, [0, 0, peg + 8]));
    const holes = [x, -x].map((at) => (flaw === "loose" ? rod(4.5, 20, [at, 0, -1]) : sunk(at, 0, 6)));
    return {
      pieces: { holder: cut(shape, ...holes) },
      places: `wall:\nholder: turn x 90\nscrew 1: turn x 90, move ${x} -6 0, out move 0 -60 0\nscrew 2: turn x 90, move ${-x} -6 0, out move 0 -60 0\ntape: turn x 90, move 0 -32 -17.6, out move 0 0 9, move 0 -100 0`,
    };
  },
  flaws: {
    narrow: { what: "the peg is 10 mm too short for the roll", caughtBy: ["fit: tape", "way: tape"] },
    smooth: { what: "the peg has no rim, so the roll slides off", caughtBy: ["held: keeps the roll"] },
    loose: { what: "the holes are wider than the heads of the screws", caughtBy: ["mounted: stays on the wall", "carries: is strong enough"] },
    hidden: { what: "the screws sit so close to the peg that no screwdriver gets there", caughtBy: ["way: screw *"] },
  },
});

/** Turns what points up to the room, away from the wall */
const outward = (s: Shape): Shape => spin(s, 90, [1, 0, 0]);
/** An open box with a back that goes up to the screws */
const bin = (deep: number, { rim = 100, wide = 45, head = true } = {}): Shape => {
  const shape = cut(join(block([-wide - 2, -deep, 0], [wide + 2, 0, rim]), block([-wide - 2, -5, 0], [wide + 2, 0, 135])), block([-wide, -deep + 2, 2], [wide, -5, 200]));
  return cut(shape, ...[30, -30].map((x) => slide(outward(head ? sunk(0, 0, 0) : rod(4.6, 30, [0, 0, -20])), x, -5, 118)));
};
const screws = [30, -30].map((x, i) => `screw ${i + 1}: turn x 90, move ${x} -5 118, out move 0 -60 0`).join("\n");

const wallBin = answer<"tight" | "low" | "loose" | "bottomless" | "split">({
  request: "wall-bin",
  make: (flaw) => flaw === "split" ? {
    pieces: { back: spin(common(bin(25), block([-100, -5, -1], [100, 1, 200])), -90, [1, 0, 0]), bin: common(bin(25), block([-100, -30, -1], [100, -5.5, 200])) },
    places: `wall:\nback: turn x 90\nbin:\n${screws}\nphone: move 0 -14 2.2, out move 0 0 180`,
  } : {
    pieces: { bin: flaw === "bottomless" ? cut(bin(25), block([-42, -21, -1], [42, -7, 5])) : bin(25, { wide: flaw === "tight" ? 41.8 : 45, rim: flaw === "low" ? 8 : 100, head: flaw !== "loose" }) },
    places: `wall:\nbin:\n${screws}\nphone: move 0 -14 2.2, out move 0 0 180`,
  },
  flaws: {
    tight: { what: "a phone with a case is wider than the box", caughtBy: ["fit: phone", "way: phone"] },
    low: { what: "the rim is only 6 mm high, so the phone falls out to the front", caughtBy: ["held: keeps the phone"] },
    loose: { what: "the holes are wider than the heads of the screws", caughtBy: ["mounted: stays on the wall", "carries: is strong enough"] },
    bottomless: { what: "the floor has a hole that a phone without a case falls through", caughtBy: ["held: keeps the phone"] },
    split: { what: "the box is a piece of its own, 0.5 mm in front of the back that is screwed on", caughtBy: ["mounted: stays on the wall"] },
  },
});

const deeperBin = answer<"same" | "small" | "covered" | "beside">({
  request: "wall-bin-2",
  make: (flaw) => {
    const y = flaw === "same" ? -19 : -35, hole = flaw === "small" ? block([-4.5, y - 2, -1], [4.5, y + 2, 5]) : block([-6.6, y - 4, -1], [6.6, y + 4, 5]);
    return { pieces: { bin: flaw === "covered" || flaw === "beside" ? bin(45) : cut(bin(flaw === "same" ? 25 : 45), hole) }, places: `wall:\nbin:\n${screws}\nphone: move 0 -14 2.2, out move 0 0 180\nplug: move ${flaw === "beside" ? 100 : 0} ${y} 8, out move 0 0 -60` };
  },
  flaws: {
    same: { what: "the box got its hole, but is no deeper", caughtBy: ["own: 20 mm deeper, and nothing else", "fit: nothing in the same place", "way: plug"] },
    small: { what: "only the metal end of the plug fits through the hole", caughtBy: ["fit: plug", "way: plug"] },
    beside: { what: "there is no hole, and the file puts the plug beside the box", caughtBy: ["own: the cable comes up into the box"] },
    covered: { what: "there is no hole", caughtBy: ["fit: plug", "way: plug"] },
  },
});

const clip = answer<"tight" | "open" | "closed" | "loose" | "wide">({
  request: "cable-clip",
  make: (flaw) => {
    const slot = flaw === "open" ? 4.2 : flaw === "closed" ? 1.6 : 3, spots = [10, 20, 30], round = flaw === "tight" ? 2 : 2.8;
    const circle = (x: number) => prismY(Array.from({ length: 32 }, (_, i): [number, number] => [x + round * Math.cos((i * Math.PI) / 16), 5 + round * Math.sin((i * Math.PI) / 16)]), -10, 10);
    const shape = cut(join(block([3, -8, 0], [36, 8, 9]), block([-13, -8, 0], [4, 8, 5])), ...spots.flatMap((x) => [circle(x), block([x - slot / 2, -10, 5], [x + slot / 2, 10, 10])]), flaw === "loose" || flaw === "wide" ? rod(flaw === "wide" ? 3.9 : 4.6, 20, [-5, 0, -5]) : sunk(-5, 0, 5));
    return { pieces: { clip: shape }, places: `desk:\nclip:\nscrew: move -5 0 5, out move 0 0 60\n${spots.map((x, i) => `cable ${i + 1}: move ${x} 0 5, out move 0 0 30`).join("\n")}` };
  },
  flaws: {
    tight: { what: "the grooves are narrower than a thick cable", caughtBy: ["fit: cable *"] },
    open: { what: "the slots are as wide as the cables, so they fall out", caughtBy: ["held: keeps the cables*"] },
    closed: { what: "the slots are too narrow to press a cable through", caughtBy: ["way: cable *"] },
    loose: { what: "the hole is wider than the head of the screw", caughtBy: ["mounted: stays on the desk"] },
    wide: { what: "a large head holds it, but a small one slips through", caughtBy: ["mounted: stays on the desk"] },
  },
});

export const second = [twoHooks, tapeHolder, wallBin, deeperBin, clip];
