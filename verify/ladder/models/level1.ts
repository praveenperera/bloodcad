import { block, cone, cut, join, lip, model, plate, prism, prismY, ring, rod, spin } from "./kit.ts";

const four = (x: number, y: number) => [[x, y], [-x, y], [x, -y], [-x, -y]] as const;
const hex = (flats: number, from: number, to: number) =>
  prism(Array.from({ length: 6 }, (_, i) => { const a = ((30 + 60 * i) * Math.PI) / 180, r = flats / Math.sqrt(3); return [r * Math.cos(a), r * Math.sin(a)] as [number, number]; }), from, to);

export const level1 = {
  "wall-plate": model<"hole" | "flat" | "narrow holes">({
    build: (flaw) => {
      const spots = four(32, 17).slice(flaw === "hole" ? 1 : 0);
      const screws = spots.flatMap(([x, y]) => [rod(2.25, 7, [x, y, -1]), ...(flaw === "flat" ? [] : [cone(2.25, 5.5, 3.25, [x, y, 2.75])])]);
      const part = cut(plate(80, 50, 6, 0, 5), rod(10, 7, [0, 0, -1]), ...screws);
      return { part: flaw === "narrow holes" ? join(part, lip(10, [0, 0, 0]), lip(2.25, [32, 17, 0])) : part };
    },
    flaws: {
      hole: { what: "one screw hole is missing", caughtBy: ["tunnels: part", "volume: part", "section: back half", "line: two screw holes near the back", "holes: screw holes", "line: two screw holes near the front at y = 17"] },
      "narrow holes": { what: "the cable hole and a screw hole are too narrow at the back", caughtBy: ["holes: screw holes", "holes: cable hole across"] },
      flat: { what: "the screw holes do not widen", caughtBy: ["volume: part", "line: two screw holes near the front at *"] },
    },
  }),
  "shelf-bracket": model<"thin brace" | "narrow holes">({
    build: (flaw) => {
      const half = flaw === "thin brace" ? 1.5 : 3;
      const part = cut(
        join(block([0, -20, 0], [60, 20, 6]), block([0, -20, 0], [6, 20, 70]), prismY([[5, 5], [50, 5], [50, 6], [6, 60], [5, 60]], -half, half)),
        ...[-12, 12].flatMap((y) => [rod(2.75, 10, [45, y, -1]), rod(2.75, 10, [-1, y, 55], [1, 0, 0])]),
      );
      return { part: flaw === "narrow holes" ? join(part, lip(2.75, [45, 12, 0]), lip(2.75, [0, 12, 55], [1, 0, 0])) : part };
    },
    flaws: { "narrow holes": { what: "a screw hole in each side is too narrow at its back", caughtBy: ["holes: shelf screw holes in place", "holes: wall screw holes in place"] }, "thin brace": { what: "the brace is half as thick", caughtBy: ["volume: part", "line: brace thickness"] } },
  }),
  "parts-tray": model<"thin floor" | "divider">({
    build: (flaw) => {
      const floor = flaw === "thin floor" ? 1.2 : 2.4;
      const across = (flaw === "divider" ? [-1] : [-1, 1]).map((s) => block([s * 19.6 - 0.8, -39, 1], [s * 19.6 + 0.8, 39, 24]));
      return { part: join(cut(block([-60, -40, 0], [60, 40, 30]), block([-58, -38, floor], [58, 38, 31])), block([-59, -0.8, 1], [59, 0.8, 24]), ...across) };
    },
    flaws: {
      "thin floor": { what: "the floor is 1.2 mm thick", caughtBy: ["volume: part", "line: floor at *"] },
      divider: { what: "one divider is missing", caughtBy: ["volume: part", "section: compartments", "line: three compartments at *", "line: divider height at 19.6, -20", "line: divider height at 19.6, 20"] },
    },
  }),
  "electronics-box": model<"deep holes" | "gland" | "moved post" | "narrow holes">({
    build: (flaw) => {
      const posts = four(35, 20).map(([x, y], i) => (flaw === "moved post" && i === 3 ? [x + 10, y + 5] : [x, y]));
      const box = join(cut(block([-45, -30, 0], [45, 30, 35]), block([-42.5, -27.5, 2.5], [42.5, 27.5, 36])), ...posts.map(([x, y]) => rod(4, 9.5, [x, y, 1])));
      const holes = posts.map(([x, y]) => rod(1.5, 20, [x, y, flaw === "deep holes" ? -1 : 3.5]));
      const part = cut(box, ...holes, block([-46, -7, 12], [-42, 7, 20]), ...(flaw === "gland" ? [] : [rod(6.25, 5, [41.5, 0, 20], [1, 0, 0])]));
      return { part: flaw === "narrow holes" ? join(part, lip(1.5, [35, 20, 10.5], [0, 0, -1]), lip(6.25, [45, 0, 20], [-1, 0, 0]), block([-45, -7.2, 11.8], [-44.6, -6.7, 20.2])) : part };
    },
    flaws: {
      "deep holes": { what: "the screw holes come out at the bottom", caughtBy: ["tunnels: part", "section: below the screw holes", "line: screw hole depth at *"] },
      "moved post": { what: "one post is not under its hole in the board", caughtBy: ["posts: posts in place", "holes: screw holes", "line: screw hole depth at -35, -20", "line: post height at -35, -20"] },
      "narrow holes": { what: "a screw hole, the cable hole and the slot are too narrow at one end", caughtBy: ["holes: screw holes", "holes: cable hole in place", "line: slot width at x = -44.8"] },
      gland: { what: "the cable hole is missing", caughtBy: ["tunnels: part", "holes: cable hole in place", "line: cable hole"] },
    },
  }),
  "pipe-saddle": model<"tight" | "snug" | "narrow hole">({
    build: (flaw) => {
      const solid = join(rod(16.75, 20, [0, -10, 0], [0, 1, 0]), block([-31, -10, 0], [31, 10, 4]));
      const part = cut(solid, block([-40, -11, -20], [40, 11, 0]), rod(flaw === "tight" ? 12.25 : flaw === "snug" ? 12.6 : 12.75, 22, [0, -11, 0], [0, 1, 0]), rod(2.5, 6, [25, 0, -1]), rod(2.5, 6, [-25, 0, -1]));
      return { part: flaw === "narrow hole" ? join(part, lip(2.5, [25, 0, 0])) : part };
    },
    flaws: { "narrow hole": { what: "a screw hole is too narrow at the underside", caughtBy: ["holes: screw holes"] }, snug: { what: "the opening leaves 0.1 mm of room around the pipe instead of 0.25 mm", caughtBy: ["volume: part", "section: through the strap", "line: opening", "line: strap at the top", "points: room around the pipe"] }, tight: { what: "the opening is 24.5 mm wide, too narrow for the pipe", caughtBy: ["volume: part", "section: through the strap", "line: opening", "line: strap at the top", "points: round strap", "points: room around the pipe"] } },
  }),
  "flanged-hub": model<"no pocket" | "uneven holes" | "narrow holes">({
    build: (flaw) => {
      const part = cut(
      join(rod(20, 6), rod(12, 26)), rod(4.2, 30, [0, 0, -1]), ...(flaw === "uneven holes" ? [20, 75, 130, 200, 255, 310].map((a) => spin(rod(1.7, 8, [15, 0, -1]), a)) : ring(6, () => rod(1.7, 8, [16, 0, -1]))), ...(flaw === "no pocket" ? [] : [hex(13.3, 19.2, 27)]),
      );
      return { part: flaw === "narrow holes" ? join(part, lip(4.2, [0, 0, 0]), lip(1.7, [16, 0, 0])) : part };
    },
    flaws: { "narrow holes": { what: "the bolt hole and a screw hole are too narrow at the underside", caughtBy: ["holes: bolt hole", "holes: screw holes"] }, "uneven holes": { what: "the screw holes are unevenly spaced on a smaller circle", caughtBy: ["holes: screw holes"] }, "no pocket": { what: "the nut pocket is missing", caughtBy: ["volume: part", "section: nut pocket", "line: between the flat sides", "line: between the corners", "line: pocket depth"] } },
  }),
};
