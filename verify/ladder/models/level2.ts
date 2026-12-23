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
  "lidded-box": model<"tight" | "no rim">({
    build: (flaw) => {
      const s = flaw === "tight" ? 76 : 75.6;
      const box = cut(plate(80, 60, 5, 0, 40), plate(76, 56, 3, 2, 41));
      const lid = plate(80, 60, 5, 40, 42.4);
      return { box, lid: flaw === "no rim" ? lid : join(lid, cut(plate(s, s - 20, 2.8, 34, 41), plate(s - 3.2, s - 23.2, 1.2, 33, 40))) };
    },
    flaws: {
      tight: { what: "the rim of the lid is as wide as the box inside", caughtBy: ["gap: rim to wall", "free: lid lifts off"] },
      "no rim": { what: "the lid has no rim", caughtBy: ["bounds: lid", "volume: lid", "section: rim", "gap: rim to wall", "blocked: lid stays in place"] },
    },
  }),
  "vented-shell": model<"even inside">({
    build: (flaw) => {
      const outside = round(plate(100, 64, 10, 0, 28), 4, ([, , z]) => z < 0.01);
      // the wrong version keeps the inside edge sharp, so the wall gets thin in the rounding
      const inside = flaw ? plate(96, 60, 8, 2, 29) : round(plate(96, 60, 8, 2, 29), 2, ([, , z]) => z < 2.01);
      return { part: cut(outside, inside, ...Array.from({ length: 8 }, (_, i) => slide(plate(2.5, 24, 1.249, -1, 3), (i - 3.5) * 7, 0, 0))) };
    },
    flaws: { "even inside": { what: "the inside edge is sharp, so the wall is thin where the outside is round", caughtBy: ["line: rounded long edge", "line: rounded end", "thin: part"] } },
  }),
  "name-tag": model<"filled" | "mirrored">({
    build: (flaw) => {
      const two: [number, number][] = [[2.75, 2.9], [-2.75, 2.9]];
      const open = (list: [number, number][]) => (flaw === "filled" ? [] : list);
      const letters = [slab(-15, 9.5, open(two)), slab(-3, 10.5, open([[0, 7.4]])), join(stroke([5.1, -6], [12.9, 6], 2.4), stroke([5.1, 6], [12.9, -6], 2.4)), slab(23, 9.5, open(two))];
      const flat = cut(join(...(letters as [Shape])), block([-40, -40, 0], [40, -6, 10]), block([-40, 6, 0], [40, 40, 10]));
      return { part: cut(join(plate(70, 24, 4, 0, 3), flaw === "mirrored" ? slide(spin(flat, 180), 5, 0, 0) : flat), rod(2.5, 5, [-29, 0, -1])) };
    },
    flaws: {
      filled: { what: "the openings of the letters are filled", caughtBy: ["volume: part", "section: letters"] },
      mirrored: { what: "the text runs the other way", caughtBy: ["section: letters"] },
    },
  }),
  "honeycomb-grille": model<"one missing" | "thin bars">({
    build: (flaw) => {
      const spots: [number, number][] = [];
      for (let i = -3; i <= 3; i++) for (let j = -3; j <= 3; j++) if (Math.abs(i + j) <= 3) spots.push([9.6 * (i + j / 2), 9.6 * j * Math.sqrt(0.75)]);
      if (flaw === "one missing") spots.splice(8, 1);
      const size = flaw === "thin bars" ? 8.8 : 8;
      return { part: cut(rod(45, 3), brep.compound(spots.map(([x, y]) => slide(hex(size, -1, 4), x, y, 0)))) };
    },
    flaws: {
      "one missing": { what: "one hole is missing", caughtBy: ["tunnels: part", "volume: part", "section: grille"] },
      "thin bars": { what: "the bars between the holes are half as thick", caughtBy: ["volume: part", "section: grille", "line: middle row", "line: row at 60°", "thin: part"] },
    },
  }),
  "scalloped-knob": model<"round hole">({
    build: (flaw) => {
      const body = lathe([[0, 0], [18, 0], [18, 12.5], [16.5, 14], [0, 14]]);
      const shaft = rod(3.1, 11, [0, 0, -1]);
      return { part: cut(body, ...ring(12, () => rod(4, 16, [19.5, 0, -1])), flaw ? shaft : cut(shaft, block([1.6, -5, -2], [5, 5, 12]))) };
    },
    flaws: { "round hole": { what: "the shaft hole has no flat side", caughtBy: ["line: through two grooves"] } },
  }),
  "hose-adapter": model<"wide bore">({
    build: (flaw) => {
      const wide = flaw ? 8.5 : 7.5;
      const outside = lathe([[0, 0], [9.5, 0], [10.5, 8], [9.5, 8], [10.5, 16], [9.5, 16], [10.5, 24], [14.5, 28], [14.5, 32], [7.5, 32], [6.5, 40], [7.5, 40], [6.5, 48], [7.5, 48], [6.5, 56], [0, 56]]);
      return { part: cut(outside, lathe([[0, -1], [wide, -1], [wide, 28], [4.5, 34], [4.5, 57], [0, 57]])) };
    },
    flaws: { "wide bore": { what: "the bore is 2 mm too wide, so the wall is 1 mm", caughtBy: ["volume: part", "section: wide end", "section: collar", "line: last wide barb", "line: foot of a wide barb", "line: first narrow barb", "thin: part"] } },
  }),
};
