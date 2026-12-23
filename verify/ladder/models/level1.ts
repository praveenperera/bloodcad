import { block, cone, cut, join, model, plate, prism, prismY, ring, rod } from "./kit.ts";

const four = (x: number, y: number) => [[x, y], [-x, y], [x, -y], [-x, -y]] as const;
const hex = (flats: number, from: number, to: number) =>
  prism(Array.from({ length: 6 }, (_, i) => { const a = ((30 + 60 * i) * Math.PI) / 180, r = flats / Math.sqrt(3); return [r * Math.cos(a), r * Math.sin(a)] as [number, number]; }), from, to);

export const level1 = {
  "wall-plate": model<"hole" | "flat">({
    build: (flaw) => {
      const spots = four(32, 17).slice(flaw === "hole" ? 1 : 0);
      const screws = spots.flatMap(([x, y]) => [rod(2.25, 7, [x, y, -1]), ...(flaw === "flat" ? [] : [cone(2.25, 5.5, 3.25, [x, y, 2.75])])]);
      return { part: cut(plate(80, 50, 6, 0, 5), rod(10, 7, [0, 0, -1]), ...screws) };
    },
    flaws: {
      hole: { what: "one screw hole is missing", caughtBy: ["tunnels: part", "volume: part", "line: two screw holes near the back", "section: back half"] },
      flat: { what: "the screw holes do not widen", caughtBy: ["volume: part", "line: two screw holes near the front"] },
    },
  }),
  "shelf-bracket": model<"thin brace">({
    build: (flaw) => {
      const half = flaw ? 1.5 : 3;
      return { part: cut(
        join(block([0, -20, 0], [60, 20, 6]), block([0, -20, 0], [6, 20, 70]), prismY([[5, 5], [50, 5], [50, 6], [6, 60], [5, 60]], -half, half)),
        ...[-12, 12].flatMap((y) => [rod(2.75, 10, [45, y, -1]), rod(2.75, 10, [-1, y, 55], [1, 0, 0])]),
      ) };
    },
    flaws: { "thin brace": { what: "the brace is half as thick", caughtBy: ["volume: part", "line: brace thickness"] } },
  }),
  "parts-tray": model<"thin floor" | "divider">({
    build: (flaw) => {
      const floor = flaw === "thin floor" ? 1.2 : 2.4;
      const across = (flaw === "divider" ? [-1] : [-1, 1]).map((s) => block([s * 19.6 - 0.8, -39, 1], [s * 19.6 + 0.8, 39, 24]));
      return { part: join(cut(block([-60, -40, 0], [60, 40, 30]), block([-58, -38, floor], [58, 38, 31])), block([-59, -0.8, 1], [59, 0.8, 24]), ...across) };
    },
    flaws: {
      "thin floor": { what: "the floor is 1.2 mm thick", caughtBy: ["volume: part", "line: floor"] },
      divider: { what: "one divider is missing", caughtBy: ["volume: part", "section: compartments", "line: three compartments"] },
    },
  }),
  "electronics-box": model<"deep holes" | "gland">({
    build: (flaw) => {
      const posts = four(35, 20);
      const box = join(cut(block([-45, -30, 0], [45, 30, 35]), block([-42.5, -27.5, 2.5], [42.5, 27.5, 36])), ...posts.map(([x, y]) => rod(4, 9.5, [x, y, 1])));
      const holes = posts.map(([x, y]) => rod(1.5, 20, [x, y, flaw === "deep holes" ? -1 : 3.5]));
      return { part: cut(box, ...holes, block([-46, -7, 12], [-42, 7, 20]), ...(flaw === "gland" ? [] : [rod(6.25, 5, [41.5, 0, 20], [1, 0, 0])])) };
    },
    flaws: {
      "deep holes": { what: "the screw holes come out at the bottom", caughtBy: ["tunnels: part", "section: below the screw holes", "line: screw hole depth"] },
      gland: { what: "the cable hole is missing", caughtBy: ["tunnels: part", "line: cable hole"] },
    },
  }),
  "pipe-saddle": model<"tight">({
    build: (flaw) => {
      const solid = join(rod(16.75, 20, [0, -10, 0], [0, 1, 0]), block([-31, -10, 0], [31, 10, 4]));
      return { part: cut(solid, block([-40, -11, -20], [40, 11, 0]), rod(flaw ? 12.25 : 12.75, 22, [0, -11, 0], [0, 1, 0]), rod(2.5, 6, [25, 0, -1]), rod(2.5, 6, [-25, 0, -1])) };
    },
    flaws: { tight: { what: "the opening is 24.5 mm wide, too narrow for the pipe", caughtBy: ["volume: part", "section: through the strap", "line: opening", "line: strap at the top"] } },
  }),
  "flanged-hub": model<"no pocket">({
    build: (flaw) => ({ part: cut(
      join(rod(20, 6), rod(12, 26)), rod(4.2, 30, [0, 0, -1]), ...ring(6, () => rod(1.7, 8, [16, 0, -1])), ...(flaw ? [] : [hex(13.3, 19.2, 27)]),
    ) }),
    flaws: { "no pocket": { what: "the nut pocket is missing", caughtBy: ["volume: part", "section: nut pocket", "line: between the flat sides", "line: between the corners", "line: pocket depth"] } },
  }),
};
