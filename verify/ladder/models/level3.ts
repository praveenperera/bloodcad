import { block, brep, common, cone, cut, flip, join, lip, model, plate, prism, prismY, ridge, rod, slide, spin, type Shape, tip, tipHeight } from "./kit.ts";

const { unwrap } = brep;

const jarRidge = { pitch: 4, height: 10, depth: 1.5, root: 2.6, crest: 0.8 };
/** Four slanted sides between a rectangle at z = a and one at z = b */
function tapered(x: number, y: number, a: number, x2: number, y2: number, b: number): Shape {
  const at = (w: number, d: number, z: number) => (brep.drawRectangle(w, d).sketchOnPlane("XY", z) as any);
  return at(x, y, a).loftWith([at(x2, y2, b)], { ruled: true });
}
const alongY = (radius: number, from: number, to: number, x = 0, z = 6) => rod(radius, to - from, [x, from, z], [0, 1, 0]);

export const level3 = {
  "screw-jar": model<"no thread" | "tight thread" | "left-hand thread" | "narrow mouth" | "short thread" | "low thread">({
    build: (flaw) => {
      const shell = cut(join(rod(30, 36), rod(26, 50)), rod(23.5, 60, [0, 0, 3]));
      const cap = cut(rod(32, 16, [0, 0, 37.4]), rod(flaw === "tight thread" ? 27.6 : 28, 13.01, [0, 0, 37.39]));
      const lid = flaw === "no thread" ? cap : join(cap, ridge({ ...jarRidge, radius: flaw === "tight thread" ? 27.6 : 28, inward: true, from: 38.9 }));
      if (flaw === "left-hand thread") return { jar: flip(join(shell, ridge({ ...jarRidge, radius: 26, from: 38.5 })), [0, 1, 0]), lid: flip(lid, [0, 1, 0]) };
      const jar = join(shell, ridge({ ...jarRidge, radius: 26, ...(flaw === "short thread" ? { from: 40.5, height: 6 } : { from: 38.5 }), ...(flaw === "low thread" ? { depth: 1 } : {}) }));
      return { jar: flaw === "narrow mouth" ? join(jar, lip(23.5, [0, 0, 50], [0, 0, -1])) : jar, lid };
    },
    flaws: {
      "no thread": { what: "the lid has no thread", caughtBy: ["volume: lid", "thread: lid *", "blocked: lid holds"] },
      "narrow mouth": { what: "the jar is too narrow at its mouth", caughtBy: ["holes: jar inside"] },
      "left-hand thread": { what: "the thread turns the other way", caughtBy: ["thread: jar *", "thread: lid *", "free: lid unscrews"] },
      "short thread": { what: "the thread of the jar has one turn and a half", caughtBy: ["thread: jar *"] },
      "low thread": { what: "the ridge of the jar is only 1 mm tall", caughtBy: ["thread: jar *"] },
      "tight thread": { what: "the thread of the lid is 0.4 mm too tight", caughtBy: ["volume: lid", "holes: lid inside", "thread: lid *", "gap: thread, closed", "free: lid unscrews"] },
    },
  }),
  "snap-cover": model<"no hooks" | "fused" | "narrow slot">({
    build: (flaw) => {
      const spread = flaw === "fused" ? 0.3 : 0;
      const frame = cut(block([-30, -15, 0], [30, 15, 8]), ...[-1, 1].map((s) => block(s < 0 ? [-20.3, -4.3, -1] : [16.2, -4.3, -1], s < 0 ? [-16.2, 4.3, 9] : [20.3, 4.3, 9])));
      const arm = (s: number) => prismY((flaw === "no hooks" ? [[18, 9], [18, -4.2], [20, -4.2], [20, 9]] : [[18, 9], [18, -4.2], [20 + spread, -4.2], [21.5, -2.2], [21.5, -0.2], [20 + spread, -0.2], [20 + spread, 9]]).map(([x, z]) => [s * x, z] as [number, number]), -4, 4);
      return { frame: flaw === "narrow slot" ? join(frame, prismY([[16, 0], [16.6, 0], [16.2, 0.7], [16, 0.7]], -4.4, 4.4)) : frame, cover: join(block([-30, -15, 8.2], [30, 15, 11.2]), arm(1), arm(-1)) };
    },
    flaws: {
      "no hooks": { what: "the arms have no hooks", caughtBy: ["volume: cover", "line: hook width at *", "line: hook height at *", "line: slanted hook tips", "line: hooks", "blocked: cover holds"] },
      "narrow slot": { what: "one slot of the frame is too narrow at the underside", caughtBy: ["line: slots at z = 0.2"] },
      fused: { what: "the arms touch the ends of the slots", caughtBy: ["line: arms", "line: hook height at *", "line: slanted hook tips", "gap: cover in frame"] },
    },
  }),
  "ribbed-cover": model<"no ribs" | "thin walls">({
    build: (flaw) => {
      const t = flaw === "thin walls" ? 1.2 : 2, z = (h: number) => (12 * h) / 32;
      const inside = (from: number, to: number) => tapered(120 - 2 * t - z(from), 80 - 2 * t - z(from), from, 120 - 2 * t - z(to), 80 - 2 * t - z(to), to);
      const shell = cut(tapered(120, 80, 0, 108, 68, 32), inside(-1, 29.6));
      if (flaw === "no ribs") return { part: shell };
      const grid = join(block([-60, -0.8, 23.6], [60, 0.8, 30.5]), ...[-25, 0, 25].map((x) => block([x - 0.8, -40, 23.6], [x + 0.8, 40, 30.5])));
      return { part: join(shell, common(grid, tapered(118 - z(22), 78 - z(22), 22, 118 - z(31), 78 - z(31), 31))) };
    },
    flaws: {
      "no ribs": { what: "the ribs are missing", caughtBy: ["volume: part", "section: ribs", "line: ribs across", "line: rib depth at *", "line: rib along the length"] },
      "thin walls": { what: "the walls are 1.2 mm thick", caughtBy: ["volume: part", "section: walls", "section: ribs", "line: side walls", "line: ribs across", "line: rib along the length", "thin: part"] },
    },
  }),
  "pin-hinge": model<"thick pin" | "fused barrels" | "moved holes" | "narrow holes">({
    build: (flaw) => {
      const pitch = 12.1, long = flaw === "fused barrels" ? 12.1 : 11.6;
      const leaf = (side: 1 | -1, places: number[]) => {
        const barrels = places.map((i) => { const y = -30 + pitch * i, end = Math.min(30, y + long); return join(alongY(6, y, end), block([side < 0 ? -7 : 0, y, 0], [side < 0 ? 0 : 7, end, 4])); });
        const flat = block(side < 0 ? [-36, -30, 0] : [6.5, -30, 0], side < 0 ? [-6.5, 30, 4] : [36, 30, 4]);
        return cut(join(flat, ...barrels), alongY(2.7, -31, 31), ...[-18, 18].map((y) => (flaw === "moved holes" && side > 0 ? rod(2.25, 6, [28, (y * 14) / 18, -1]) : rod(2.25, 6, [side * 22, y, -1]))));
      };
      const narrow = (side: Shape, x: number) => (flaw === "narrow holes" ? join(side, lip(2.25, [x, 18, 0])) : side);
      return { left: narrow(leaf(-1, [0, 2, 4]), -22), right: narrow(leaf(1, [1, 3]), 22), pin: join(alongY(flaw === "thick pin" ? 2.7 : 2.5, -30, 31), alongY(4.5, 30.2, 32.2)) };
    },
    flaws: {
      "thick pin": { what: "the pin is as thick as its hole", caughtBy: ["volume: pin", "posts: pin", "gap: pin in the right leaf", "gap: pin in the left leaf", "sunk: right leaf swings on *", "free: right leaf swings", "free: pin slides out"] },
      "narrow holes": { what: "a screw hole in each leaf is too narrow at the underside", caughtBy: ["holes: screw holes of the left leaf", "holes: screw holes of the right leaf"] },
      "moved holes": { what: "the screw holes of the right leaf are elsewhere than those of the left one", caughtBy: ["holes: screw holes of the right leaf"] },
      "fused barrels": { what: "the barrel sections touch", caughtBy: ["volume: right", "line: barrel sections of the left leaf", "line: barrel sections of the right leaf", "gap: between the leaves", "sunk: right leaf swings on *", "free: right leaf swings"] },
    },
  }),
  "pull-handle": model<"no holes" | "drill tips" | "square" | "narrow hole">({
    build: (flaw) => {
      const pen = brep.draw([-48, 2]).lineTo([-48, 14]);
      const path = flaw === "square"
        ? brep.draw([-48, 2]).lineTo([-48, 30]).lineTo([48, 30]).lineTo([48, 2]).done()
        : pen.threePointsArcTo([-32, 30], [-32 - 16 * Math.SQRT1_2, 14 + 16 * Math.SQRT1_2]).lineTo([32, 30]).threePointsArcTo([48, 14], [32 + 16 * Math.SQRT1_2, 14 + 16 * Math.SQRT1_2]).lineTo([48, 2]).done();
      const bar = (path.sketchOnPlane("XZ") as any).sweepSketch((plane: any, origin: any) => brep.sketchEllipse(5, 8, { plane, origin }), flaw === "square" ? { transitionMode: "right" } : {});
      const feet = [-48, 48].map((x) => rod(12, 5, [x, 0, 0]));
      const whole = join(bar, ...feet);
      const part = flaw === "no holes" ? whole : cut(whole, ...[-48, 48].flatMap((x) => (flaw === "drill tips" ? [rod(1.7, 15 - tipHeight(1.7), [x, 0, -1]), tip(1.7, [x, 0, 14 - tipHeight(1.7)], [0, 0, 1])] : [rod(1.7, 15, [x, 0, -1])])));
      return { part: flaw === "narrow hole" ? join(part, lip(1.7, [48, 0, 0])) : part };
    },
    flaws: {
      "no holes": { what: "the screw holes are missing", caughtBy: ["volume: part", "section: feet", "line: screw hole depth at *", "holes: screw holes"] },
      "drill tips": { what: "the 14 mm reach to the tips of the screw holes, so their full width ends 1 mm too early", caughtBy: ["holes: screw holes"] },
      "narrow hole": { what: "a screw hole is too narrow at its mouth", caughtBy: ["holes: screw holes"] },
      square: { what: "the bar turns at square corners", caughtBy: ["volume: part", "line: screw hole depth at *", "line: thickness in the bend", "points: round bends", "starts: part"] },
    },
  }),
  // brepjs takes `flankThinning` off each side of a tooth, so half of what the request says
  "gear-pair": model<"no play" | "wrong count" | "narrow bores">({
    build: (flaw) => {
      const gear = (teeth: number, bore: number) => (unwrap(brep.makeExternalGear({ teeth, moduleSize: 2, thickness: 10, bore, flankThinning: flaw === "no play" ? 0 : 0.075, clearance: 0.25, samples: 12 })) as any).solid;
      const small = gear(18, 6), large = slide(gear(flaw === "wrong count" ? 31 : 30, 8), 48, 0, 0);
      return flaw === "narrow bores" ? { small: join(small, lip(3, [0, 0, 0])), large: join(large, lip(4, [48, 0, 0])) } : { small, large };
    },
    flaws: {
      "no play": { what: "the teeth have their full thickness, so they rub", caughtBy: ["gap: between the teeth", "free: gears turn together"] },
      "narrow bores": { what: "the bores are too narrow at the underside", caughtBy: ["holes: bore of the small gear", "holes: bore of the large gear"] },
      "wrong count": { what: "the large gear has 31 teeth", caughtBy: ["bounds: large", "volume: large", "teeth: large", "posts: roots and tips of the large gear", "gap: between the teeth", "free: gears turn together"] },
    },
  }),
  "vent-grille": model<"one missing" | "narrow below" | "straight rows" | "eight-sided holes" | "square corners">({
    build: (flaw) => {
      const opening = flaw === "eight-sided holes" ? prism(Array.from({ length: 8 }, (_, i): [number, number] => { const a = ((i + 0.5) * Math.PI) / 4; return [2.5 * Math.cos(a), 2.5 * Math.sin(a)]; }), -1, 4) : rod(2.5, 5, [0, 0, -1]);
      const pierced = (sheet: Shape, count: number, y: number, skip?: number) => cut(sheet, brep.compound(Array.from({ length: count }, (_, i) => slide(opening, 7 * (i - (count - 1) / 2), y, 0)).filter((_, i) => i !== skip)));
      const strip = (count: number, skip?: number) => pierced(block([-120, -3, 0], [120, 3, 3]), count, 0, skip);
      const narrow = () => cut(block([-120, -3, 0], [120, 3, 3]), brep.compound(Array.from({ length: 30 }, (_, i) => cone(1.5, 2.5, 1.5, [7 * (i - 14.5), 0, 0]))), brep.compound(Array.from({ length: 30 }, (_, i) => rod(2.5, 2, [7 * (i - 14.5), 0, 1.5]))));
      const long = strip(31), short = flaw === "straight rows" ? long : strip(30), damaged = flaw === "one missing" ? strip(30, 8) : flaw === "narrow below" ? narrow() : short;
      const rows = Array.from({ length: 35 }, (_, i) => i - 17).map((row) => slide(row === 7 ? damaged : row % 2 ? short : long, 0, 6 * row, 0));
      const outline = flaw === "square corners" ? block([-120, -120, 0], [120, 120, 3]) : plate(240, 240, 10, 0, 3);
      const end = cut(pierced(common(outline, block([-130, 105, -1], [130, 130, 4])), 31, 108), rod(2.25, 5, [-112, 112, -1]), rod(2.25, 5, [112, 112, -1]));
      // the time to mesh a face grows with the square of its holes, so each row keeps a face of its own
      return { part: unwrap(brep.fuseAll([...rows, end, spin(end, 180)], { simplify: false })) };
    },
    fine: { off: 0.04, turn: 0.3 },
    flaws: {
      "one missing": { what: "one of the 1,129 holes is missing", caughtBy: ["tunnels: part", "section: grille", "pattern: vents"] },
      "narrow below": { what: "the holes of one row narrow to 3 mm at the underside", caughtBy: ["pattern: vents"] },
      "straight rows": { what: "the rows are not staggered", caughtBy: ["tunnels: part", "section: grille", "line: row beside it*", "pattern: vents"] },
      "eight-sided holes": { what: "the holes have eight flat sides", caughtBy: ["volume: part", "section: grille", "line: middle row*", "line: row beside it*", "pattern: vents"] },
      "square corners": { what: "the outer corners are not rounded", caughtBy: ["points: rounded corners"] },
    },
  }),
};
