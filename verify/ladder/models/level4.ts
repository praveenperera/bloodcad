import { ball, block, brep, common, cone, cut, join, lip, model, prism, rod, round, slide, type Shape } from "./kit.ts";
import { length, sub, unit, type Vec } from "../vec.ts";

const four = [[1, 1], [-1, 1], [1, -1], [-1, -1]] as const;
/** A round bar between two points */
const strut = (from: Vec, to: Vec, radius: number): Shape => rod(radius, length(sub(to, from)), from, unit(sub(to, from)));
const hex = (flats: number, from: number, to: number) =>
  prism(Array.from({ length: 6 }, (_, i) => { const a = ((30 + 60 * i) * Math.PI) / 180, r = flats / Math.sqrt(3); return [r * Math.cos(a), r * Math.sin(a)] as [number, number]; }), from, to);

export const level4 = {
  "printed-hinge": model<"fused" | "no cones">({
    build: (flaw) => {
      const barrel = (i: number, side: 1 | -1) => { const y = -20 + 8.1 * i; return join(rod(5, 7.6, [0, y, 5], [0, 1, 0]), block([side < 0 ? -6 : 0, y, 0], [side < 0 ? 0 : 6, y + 7.6, 4])); };
      const flat = (side: 1 | -1) => block([side < 0 ? -34 : 5.5, -20, 0], [side < 0 ? -5.5 : 34, 20, 4]);
      // a cone on each face of a left barrel that looks at a right one, moved by `back` for its hollow
      const cones = (back: number) => [1, 3].flatMap((i) => { const y = -20 + 8.1 * i; return [cone(3.5, 1, 2.5, [0, y - 0.5 + back, 5], [0, 1, 0]), cone(3.5, 1, 2.5, [0, y + 8.1 - back, 5], [0, -1, 0])]; });
      const left = join(flat(-1), ...[0, 2, 4].map((i) => barrel(i, -1))), right = join(flat(1), ...[1, 3].map((i) => barrel(i, 1)));
      if (flaw === "no cones") return { part: [left, right] };
      if (flaw === "fused") return { part: join(left, ...cones(0), right) };
      return { part: [join(left, ...cones(0)), cut(right, ...cones(0.5))] };
    },
    flaws: {
      fused: { what: "the cones have grown together with their hollows", caughtBy: ["bodies: part", "tunnels: left", "tunnels: right", "volume: left", "volume: right", "line: cones along the axis", "points: cones in their hollows", "gap: joint", "free: folding", "sunk: folding after the right plate has dropped", "blocked: stays together"] },
      "no cones": { what: "nothing joins the two plates", caughtBy: ["sunk: folding after the right plate has dropped", "volume: left", "volume: right", "line: cones along the axis", "points: cones in their hollows", "gap: joint", "blocked: stays together"] },
    },
  }),
  "duct-transition": model<"closed" | "thin wall" | "narrow end">({
    build: (flaw) => {
      const duct = (inset: number, from: number, to: number) => {
        const flat = (z: number) => brep.drawRoundedRectangle(80 - 2 * inset, 40 - 2 * inset, 4 - inset).sketchOnPlane("XY", z) as any;
        const circle = (z: number) => brep.drawCircle(25 - inset).translate(20, 0).sketchOnPlane("XY", z) as any;
        return join(flat(from).extrude(10 - from), flat(10).loftWith([circle(80)], { ruled: true }), circle(80).extrude(to - 80));
      };
      const pipe = cut(duct(0, 0, 100), duct(flaw === "thin wall" ? 1.2 : 2, -1, 101));
      return { part: flaw === "closed" ? join(pipe, rod(24, 2, [20, 0, 85])) : flaw === "narrow end" ? join(pipe, lip(23, [20, 0, 100], [0, 0, -1])) : pipe };
    },
    flaws: {
      "narrow end": { what: "the round end is too narrow at its mouth", caughtBy: ["holes: round end inside"] },
      closed: { what: "a wall blocks the round end", caughtBy: ["tunnels: part", "overhang: part", "starts: part"] },
      "thin wall": { what: "the walls are 1.2 mm thick", caughtBy: ["volume: part", "section: rectangular end", "section: round end", "section: halfway", "line: rectangular end along x", "line: rectangular end along y", "holes: round end inside", "points: rounded corners at the rectangular end", "thin: part"] },
    },
  }),
  "t-grip": model<"sharp corner" | "narrow hole">({
    build: (flaw) => {
      const pen = brep.draw([-35, 0]).lineTo([-35, 10]).threePointsArcTo([35, 10], [0, 13]).lineTo([35, 0]).close();
      const middle = (pen.sketchOnPlane("XZ") as any).revolve([1, 0, 0], { origin: [0, 0, 0] });
      const bar = join(middle, ball(10, [-35, 0, 0]), ball(10, [35, 0, 0]));
      const whole = join(bar, rod(9, 50, [0, 0, -50]));
      const soft = flaw === "sharp corner" ? whole : round(whole, 8, ([x, y, z]) => Math.abs(Math.hypot(x, y) - 9) < 0.01 && z > -20 && z < 0);
      const part = cut(soft, hex(6.5, -51, -35));
      return { part: flaw === "narrow hole" ? join(part, cut(hex(6.9, -50, -48.6), cone(2.85, 3.95, 1.4, [0, 0, -50]))) : part };
    },
    flaws: { "narrow hole": { what: "the bit hole narrows toward its mouth", caughtBy: ["holes: bit hole"] }, "sharp corner": { what: "the stem meets the crossbar in a sharp corner", caughtBy: ["points: soft curve at the stem", "sharp: part"] } },
  }),
  "rounded-corner": model<"sharp inside" | "sharp outside" | "small rounding" | "moved holes" | "narrow holes">({
    build: (flaw) => {
      let part = cut(block([0, 0, 0], [60, 60, 60]), block([8, 8, 8], [70, 70, 70]));
      const inside = ([x, y, z]: Vec) => [x, y, z].filter((c) => Math.abs(c - 8) < 0.01).length >= 2 && Math.max(x, y, z) < 59;
      if (flaw !== "sharp inside") part = round(part, 8, inside);
      if (flaw !== "sharp outside") {
        const seams = (m: Vec, edge: Shape) => brep.facesOfEdge(part, edge).length === 2 && [m[0], m[1], m[2]].some((c) => c < 0.01 || c > 59.99);
        part = round(part, flaw === "small rounding" ? 1.2 : 2, seams);
      }
      part = cut(part, rod(2.5, 10, flaw === "moved holes" ? [25, 48, -1] : [38, 38, -1]), rod(2.5, 10, [38, -1, 38], [0, 1, 0]), rod(2.5, 10, [-1, 38, 38], [1, 0, 0]));
      return { part: flaw === "narrow holes" ? join(part, lip(2.5, [38, 38, 0]), lip(2.5, [38, 0, 38], [0, 1, 0]), lip(2.5, [0, 38, 38], [1, 0, 0])) : part };
    },
    flaws: {
      "small rounding": { what: "the outside edges have a radius of 1.2 mm", caughtBy: ["points: roundings outside"] },
      "narrow holes": { what: "the screw holes are too narrow on the outside", caughtBy: ["holes: screw hole in plate *"] },
      "moved holes": { what: "the hole in one plate is elsewhere", caughtBy: ["holes: screw hole in plate z"] },
      "sharp inside": { what: "the inside edges are not rounded", caughtBy: ["volume: part", "points: roundings inside", "sharp: part"] },
      "sharp outside": { what: "the outside edges are not rounded", caughtBy: ["points: roundings outside", "sharp: part"] },
    },
  }),
  "lattice-panel": model<"strut missing">({
    build: (flaw) => {
      const cell = (struts: readonly (readonly [number, number])[]) =>
        common(join(...(struts.map(([x, y]) => { const at: Vec = [6 - 9 * x, 6 - 9 * y, 10 - 12]; return strut(at, [12 - at[0], 12 - at[1], 20 - at[2]], 1.2); }) as [Shape])), block([0, 0, 1], [12, 12, 19]));
      const whole = cell(four), broken = flaw ? cell(four.slice(1)) : whole;
      const rows = [0, 1, 2, 3].map((i) => join(...([0, 1, 2, 3].map((j) => slide(i === 1 && j === 2 ? broken : whole, 12 * i, 12 * j, 0)) as [Shape])));
      return { part: join(block([0, 0, 0], [48, 48, 2]), join(...(rows as [Shape])), block([0, 0, 18], [48, 48, 20])) };
    },
    flaws: { "strut missing": { what: "one of the 64 struts is missing", caughtBy: ["tunnels: part", "section: struts below the crossings", "section: struts above the crossings", "posts: struts toward +x +y"] } },
  }),
  "split-wrist-rest": model<"straight keys" | "no room">({
    build: (flaw) => {
      const half = (from: number, to: number) => {
        const whole = block([from, -35, 0], [to, 35, 18]);
        return round(round(whole, 8, ([, y, z]) => y < -34.9 && z > 17.9), 3, ([, y, z]) => y > 34.9 && z > 17.9);
      };
      const end = flaw === "straight keys" ? 6 : 9, room = flaw === "no room" ? 0 : 0.15;
      // the pocket is the key with its sides moved out straight
      const key = (y: number, more: number): Shape => {
        const lean = (end - 6) / 14, wide = more * Math.hypot(1, lean), w = (x: number) => 6 + lean * x + wide;
        return prism([[-1, y - w(-1)], [14 + more, y - w(14 + more)], [14 + more, y + w(14 + more)], [-1, y + w(-1)]], more ? -1 : 0, more ? 19 : 18);
      };
      const pocket = (y: number) => key(y, room || 1e-9);
      return { left: join(half(-220, 0), key(18, 0), key(-18, 0)), right: cut(half(0.15, 220), pocket(18), pocket(-18)) };
    },
    flaws: {
      "straight keys": { what: "the keys do not widen, so the halves slide apart", caughtBy: ["volume: left", "volume: right", "line: keys at *", "line: pockets at *", "blocked: holds together"] },
      "no room": { what: "the pockets are as large as the keys", caughtBy: ["line: pockets at *", "line: depth of the pocket at *", "gap: joint", "free: goes in from above"] },
    },
  }),
};
