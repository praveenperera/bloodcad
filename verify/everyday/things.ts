// the real things, each as the smallest and the largest one that people own. The sizes come from standards or from many products
import type { Triangles } from "../ladder/mesh.ts";
import type { Thing } from "./request.ts";
import { at, block, prism, rod, together, tube, turned } from "./shapes.ts";

/** A thing with two sizes of the same shape */
export const sized = <Size>(shape: (size: Size) => Triangles, least: Size, most: Size) => ({ least: shape(least), most: shape(most) });

/** IEC 60086-2: LR6 is 13.5 to 14.5 mm wide and 49.5 to 50.5 mm long with its nub, LR03 is 9.5 to 10.5 and 43.3 to 44.5 mm */
const battery = ([wide, long, nub]: number[]) => together(rod(wide, long - 1), rod(nub, 1.2, long - 1.2));
export const AA = { ...sized(battery, [13.5, 49.5, 4.2], [14.5, 50.5, 5.5]), grams: 24 };

/** ISO/IEC 7810 ID-1: 85.47 to 85.72 by 53.92 to 54.03 mm, and 0.68 to 0.84 mm thick */
export const cards = (count: number) => ({ ...sized(([x, y, z]: number[]) => block([-x / 2, -y / 2, 0], [x / 2, y / 2, z * count]), [85.47, 53.92, 0.68], [85.72, 54.03, 0.84]), grams: 5.5 * count });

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
