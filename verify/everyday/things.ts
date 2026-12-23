// the real things, each as the smallest and the largest one that people own. The sizes come from standards or from many products
import type { Triangles } from "../ladder/mesh.ts";
import type { Thing } from "./request.ts";
import { at, block, bored, hexagon, lathe, prism, rod, rounded, together, tube, turned } from "./shapes.ts";

/** A thing with two sizes of the same shape */
export const sized = <Size>(shape: (size: Size) => Triangles, least: Size, most: Size) => ({ least: shape(least), most: shape(most) });

/** IEC 60086-2: LR6 is 13.5 to 14.5 mm wide and 49.5 to 50.5 mm long with its nub, LR03 is 9.5 to 10.5 and 43.3 to 44.5 mm */
const battery = ([wide, long, nub]: number[]) => together(rod(wide, long - 1), rod(nub, 1.2, long - 1.2));
export const AA = { ...sized(battery, [13.5, 49.5, 4.2], [14.5, 50.5, 5.5]), grams: 24 };

/** ISO/IEC 7810 ID-1: 85.47 to 85.72 by 53.92 to 54.03 mm, 0.68 to 0.84 mm thick, with corners of 2.88 to 3.48 mm radius */
export const cards = (count: number) => ({ ...sized(([x, y, z, corner]: number[]) => prism(rounded(x, y, corner), 0, z * count), [85.47, 53.92, 0.68, 3.48], [85.72, 54.03, 0.84, 2.88]), grams: 5.5 * count });

/** Plastic drain pipes of this size may be up to 0.3 mm wider, and are hardly ever thinner */
export const pipe = (outside: number) => ({ ...sized((wide: number) => tube(wide, outside - 3.6, 200), outside - 0.1, outside + 0.3), grams: 60 });

/** A headband with ear cups. The band is 20 to 45 mm wide and 8 to 20 mm thick, and bends around 75 to 90 mm */
export const headphones: Pick<Thing, "least" | "most" | "grams"> = {
  ...sized(([wide, thick, radius]: number[]) => {
    const wedge = (k: number) => {
      const [a, b] = [k, k + 1].map((i) => (i * 10 * Math.PI) / 180), far = radius + thick;
      const outline: [number, number][] = [[radius * Math.sin(a), radius * Math.cos(a)], [radius * Math.sin(b), radius * Math.cos(b)], [far * Math.sin(b), far * Math.cos(b)], [far * Math.sin(a), far * Math.cos(a)]];
      // the outline lies in y and z, and the band is wide along x
      return at(turned(turned(prism(outline, -wide / 2, wide / 2), [1, 0, 0], 90), [0, 0, 1], 90), 0, 0, -radius);
    };
    const cup = (side: number) => block([-wide / 2, Math.min(side * radius, side * (radius + 25)), -radius - 80], [wide / 2, Math.max(side * radius, side * (radius + 25)), -radius + 5]);
    return together(...Array.from({ length: 18 }, (_, i) => wedge(i - 9)), cup(-1), cup(1));
  }, [20, 8, 90], [45, 20, 75]),
  grams: 350,
};

/** ISO 7046 and wood screws of 4 mm: a flat head of 7.5 to 8.1 mm that gets narrower at 90°, on a shank of 3.7 to 4 mm */
const flatHead = ([head, shank, long]: number[]) => lathe([[0, -long], [shank / 2, -long + 3], [shank / 2, -(head - shank) / 2], [head / 2, 0], [0, 0]], 36);
export const woodScrew = {
  ...sized(flatHead, [7.5, 3.7, 40], [8.1, 4, 40]), grams: 3,
  // the screwdriver needs its place too
  leaves: together(flatHead([8.1, 4, 40]), rod(8, 120, 0.5)),
  pose: "a countersunk wood screw, 4 mm thick and 40 mm long. The middle of its flat head is at the origin, its tip points to -z. A screwdriver has to reach it",
};
export const wall: Thing = {
  name: "wall", fixed: true, ...sized(() => block([-500, 0, -500], [500, 60, 500]), 0, 0),
  pose: "the wall. Its surface is at y = 0, and the room is on the side of -y",
};

/** Rolls of packing tape are 48 to 50.5 mm wide, on a core with a hole of 75.5 to 77 mm, and up to 130 mm across */
export const tape = { ...sized(([across, hole, wide]: number[]) => at(tube(across, hole, wide), 0, 0, -wide / 2), [90, 77, 48], [130, 75.5, 50.5]), grams: 250 };

/** Phones are 140 to 165 mm long, 67 to 79 mm wide and 7 to 9 mm thick, and a case adds up to 2.5 mm on every side. Their
 * corners have a radius of 6 to 12 mm */
export const phone = { ...sized(([x, y, z, corner]: number[]) => at(turned(prism(rounded(x, z, corner), -y / 2, y / 2), [1, 0, 0], 90), 0, 0, z / 2), [67, 7, 140, 12], [84, 14, 170, 6]), grams: 230 };

/** USB-C plugs: the metal is 8.25 by 2.4 mm, and the housing at most 12.35 by 6.5 mm by the standard, 12.5 by 7 mm as sold */
export const usbC = { ...sized(([x, y]: number[]) => together(prism(rounded(x, y, y / 2 - 0.1), -22, 0), prism(rounded(8.3, 2.5, 1.2), 0, 6.5), rod(4, 60, -80)), [10, 5], [12.5, 7]), grams: 5 };

/** ISO 4032: the nut for M4 is 6.78 to 7 mm across its flats and 2.9 to 3.2 mm thick */
export const nutM4 = { ...sized(([flats, thick]: number[]) => bored(hexagon(flats), 4.4, thick), [6.78, 2.9], [7, 3.2]), grams: 1 };

/** A stack of 20 coins of the euro, by the size of one. Coins are off by less than 0.1 mm, and a stack never lies quite flat */
export const coins = (across: number, thick: number) => ({ ...sized(([wide, high]: number[]) => rod(wide, high), [across - 0.1, thick * 20 - 1], [across + 0.1, thick * 20 + 1]), grams: 150 });
