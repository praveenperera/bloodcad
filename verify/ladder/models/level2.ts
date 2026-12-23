import { block, brep, cut, join, lathe, model, plate, prism, ring, rod, round, slide, spin, type Shape } from "./kit.ts";

const hex = (flats: number, from: number, to: number) =>
  prism(Array.from({ length: 6 }, (_, i) => { const a = ((30 + 60 * i) * Math.PI) / 180, r = flats / Math.sqrt(3); return [r * Math.cos(a), r * Math.sin(a)] as [number, number]; }), from, to);

/** A straight stroke of a letter */
function stroke([ax, ay]: [number, number], [bx, by]: [number, number], width: number): Shape {
  const l = Math.hypot(bx - ax, by - ay), x = (-(by - ay) / l) * (width / 2), y = ((bx - ax) / l) * (width / 2);
  return prism([[ax + x, ay + y], [ax - x, ay - y], [bx - x, by - y], [bx + x, by + y]], 2, 4.2);
}
/** A letter made of a slab with rounded corners and openings */
const slab = (x: number, width: number, openings: [number, number][]) =>
  cut(slide(plate(width, 12, 2.5, 2, 4.2), x, 0, 0), ...openings.map(([y, tall]) => slide(plate(width - 4.4, tall, 0.8, 1, 5), x, y, 0)));

export const level2 = {
  "lidded-box": model<"tight" | "no rim" | "loose">({
    build: (flaw) => {
      const s = flaw === "tight" ? 76 : 75.6;
      const box = cut(plate(80, 60, 5, 0, 40), plate(76, 56, 3, 2, 41));
      const lid = plate(80, 60, 5, 40, 42.4), short = flaw === "loose" ? 0.6 : 0;
      const rim = cut(slide(plate(s - short, s - 20, 2.8, 34, 41), short / 2, 0, 0), slide(plate(s - 3.2 - short, s - 23.2, 1.2, 33, 40), short / 2, 0, 0));
      return { box, lid: flaw === "no rim" ? lid : join(lid, rim) };
    },
    flaws: {
      loose: { what: "the rim is 0.6 mm too short at one end", caughtBy: ["line: rim along x", "blocked: lid stays in place"] },
      tight: { what: "the rim of the lid is as wide as the box inside", caughtBy: ["line: rim along x", "line: rim along y", "gap: rim to wall", "free: lid lifts off"] },
      "no rim": { what: "the lid has no rim", caughtBy: ["bounds: lid", "volume: lid", "section: rim", "line: rim along x", "line: rim along y", "gap: rim to wall", "blocked: lid stays in place"] },
    },
  }),
  "vented-shell": model<"even inside" | "thin rounding" | "dent">({
    build: (flaw) => {
      const outside = round(plate(100, 64, 10, 0, 28), 4, ([, , z]) => z < 0.01);
      // the wrong version keeps the inside edge sharp, so the wall gets thin in the rounding
      const inside = flaw === "even inside" ? plate(96, 60, 8, 2, 29) : round(plate(96, 60, 8, 2, 29), flaw === "thin rounding" ? 1.5 : 2, ([, , z]) => z < 2.01), dents = flaw === "dent" ? [block([47.9, 5, 12], [49, 5.25, 12.25])] : [];
      return { part: cut(outside, inside, ...dents, ...Array.from({ length: 8 }, (_, i) => slide(plate(2.5, 24, 1.249, -1, 3), (i - 3.5) * 7, 0, 0))) };
    },
    flaws: { dent: { what: "a dent of 0.25 mm by 0.25 mm leaves 1 mm of the wall", caughtBy: ["wall: part"] }, "thin rounding": { what: "the inside edge is rounded too little, so the wall is 1.79 mm there", caughtBy: ["line: rounded long edge at *", "line: rounded end at *", "wall: part"] }, "even inside": { what: "the inside edge is sharp, so the wall is thin where the outside is round", caughtBy: ["line: rounded long edge at *", "line: rounded end at *", "wall: part"] } },
  }),
  "name-tag": model<"thin strokes" | "filled" | "mirrored" | "other word">({
    build: (flaw) => {
      const two: [number, number][] = [[2.75, 2.9], [-2.75, 2.9]];
      const open = (list: [number, number][]) => (flaw === "filled" ? [] : list);
      // a B has square corners at its stem, and an 8 is round all over
      const B = (x: number) => join(slab(x, 9.5, open(two)), ...[-6, 3].map((y) => block([x - 4.75, y, 2], [x - 2.55, y + 3, 4.2])));
      const eight = (x: number) => slab(x, 9.5, open(two)), swap = flaw === "other word", width = flaw === "thin strokes" ? 1.4 : 2.4;
      const letters = [swap ? eight(-15) : B(-15), slab(-3, 10.5, open([[0, 7.4]])), join(stroke([5.1, -6], [12.9, 6], width), stroke([5.1, 6], [12.9, -6], width)), swap ? B(23) : eight(23)];
      const flat = cut(join(...(letters as [Shape])), block([-40, -40, 0], [40, -6, 10]), block([-40, 6, 0], [40, 40, 10]));
      return { part: cut(join(plate(70, 24, 4, 0, 3), flaw === "mirrored" ? slide(spin(flat, 180), 5, 0, 0) : flat), rod(2.5, 5, [-29, 0, -1])) };
    },
    flaws: {
      "thin strokes": { what: "the strokes of the X are 1.4 mm wide instead of at least 1.6 mm", caughtBy: ["wall: part"] },
      filled: { what: "the openings of the letters are filled", caughtBy: ["volume: part", "section: letters", "letters: part"] },
      "other word": { what: "it says 8OXB", caughtBy: ["letters: part"] },
      mirrored: { what: "the text runs the other way", caughtBy: ["section: letters", "letters: part"] },
    },
  }),
  "honeycomb-grille": model<"one missing" | "thin bars" | "slightly thin bars">({
    build: (flaw) => {
      const spots: [number, number][] = [];
      for (let i = -3; i <= 3; i++) for (let j = -3; j <= 3; j++) if (Math.abs(i + j) <= 3) spots.push([9.6 * (i + j / 2), 9.6 * j * Math.sqrt(0.75)]);
      if (flaw === "one missing") spots.splice(8, 1);
      const size = flaw === "thin bars" ? 8.8 : flaw === "slightly thin bars" ? 8.1 : 8;
      return { part: cut(rod(45, 3), brep.compound(spots.map(([x, y]) => slide(hex(size, -1, 4), x, y, 0)))) };
    },
    flaws: {
      "one missing": { what: "one hole is missing", caughtBy: ["tunnels: part", "volume: part", "section: grille", "line: row 7 at 0°", "line: row 6 at 60°", "line: row 3 at 120°", "holes: holes"] },
      "slightly thin bars": { what: "the bars between the holes are 1.5 mm thick instead of 1.6 mm", caughtBy: ["volume: part", "section: grille", "wall: part"] },
      "thin bars": { what: "the bars between the holes are half as thick", caughtBy: ["volume: part", "section: grille", "line: row 1 at *", "line: row 2 at *", "line: row 3 at *", "line: row 4 at *", "line: row 5 at *", "line: row 6 at *", "line: row 7 at *", "wall: part"] },
    },
  }),
  "scalloped-knob": model<"round hole">({
    build: (flaw) => {
      const body = lathe([[0, 0], [18, 0], [18, 12.5], [16.5, 14], [0, 14]]);
      const shaft = rod(3.1, 11, [0, 0, -1]);
      return { part: cut(body, ...ring(12, () => rod(4, 16, [19.5, 0, -1])), flaw ? shaft : cut(shaft, block([1.6, -5, -2], [5, 5, 12]))) };
    },
    flaws: { "round hole": { what: "the shaft hole has no flat side", caughtBy: ["line: through two grooves", "line: width at 15°", "line: width at 45°", "line: width at 135°", "line: width at 165°"] } },
  }),
  "hose-adapter": model<"wide bore" | "slow bore">({
    build: (flaw) => {
      const wide = flaw === "wide bore" ? 8.5 : 7.5, narrow = flaw === "slow bore" ? 34 : 33;
      const outside = lathe([[0, 0], [9.5, 0], [10.5, 8], [9.5, 8], [10.5, 16], [9.5, 16], [10.5, 24], [14.5, 28], [14.5, 32], [7.5, 32], [6.5, 40], [7.5, 40], [6.5, 48], [7.5, 48], [6.5, 56], [0, 56]]);
      return { part: cut(outside, lathe([[0, -1], [wide, -1], [wide, 28], [4.5, narrow], [4.5, 57], [0, 57]])) };
    },
    flaws: { "slow bore": { what: "the bore narrows too slowly, so the wall is 1.79 mm where the narrow end starts", caughtBy: ["section: collar", "line: foot of the narrow barb at z = 32", "line: collar and narrowing bore", "wall: part"] }, "wide bore": { what: "the bore is 2 mm too wide, so the wall is 1 mm", caughtBy: ["volume: part", "section: wide end", "section: collar", "line: foot of the wide barb at *", "line: end of the wide barb at *", "line: slope to the collar", "line: collar and narrowing bore", "holes: bore", "wall: part"] } },
  }),
};
