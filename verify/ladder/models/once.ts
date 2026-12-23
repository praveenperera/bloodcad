// makes each shape once, as the wrong versions of a part share most of their steps with the reference
import * as kernel from "brepjs/quick";

const numbers = new WeakMap<object, number>(), made = new Map<string, unknown>();
let count = 0;

/** Tells apart everything that a step can start from. A shape is only equal to itself, and a function has no name */
function nameOf(x: unknown): string | undefined {
  if (typeof x === "function") return undefined;
  if (typeof x === "number") return Object.is(x, -0) ? "-0" : String(x);
  if (typeof x !== "object" || x === null) return JSON.stringify(x) ?? "undefined";
  const list = Array.isArray(x);
  if (!list && ("wrapped" in x || Object.getPrototypeOf(x) !== Object.prototype)) {
    if (!numbers.has(x)) numbers.set(x, ++count);
    return `#${numbers.get(x)}`;
  }
  const parts: string[] = [];
  for (const [key, value] of Object.entries(x)) {
    const name = nameOf(value);
    if (name === undefined) return undefined;
    parts.push(list ? name : `${key}:${name}`);
  }
  return list ? `[${parts.join()}]` : `{${parts.join()}}`;
}

/** The same step, but if it starts from the same things again, it gives the shape from the first time */
export const once = <In extends unknown[], Out>(step: string, make: (...from: In) => Out) => (...from: In): Out => {
  const name = nameOf(from);
  if (name === undefined) return make(...from);
  const key = step + name;
  if (!made.has(key)) made.set(key, make(...from));
  return made.get(key) as Out;
};

/** Calls of the kernel that change nothing and depend on nothing but what they are given. Pens are not among them, as they move */
const STEADY = [
  "box", "cylinder", "cone", "sphere", "torus", "thread", "makeExternalGear", "makeInternalGear",
  "line", "circle", "threePointArc", "interpolateCurve", "wire", "face", "outerWire", "innerWires", "getEdges", "getFaces",
  "extrude", "twistExtrude", "revolve", "loft", "sewShells", "solid", "compound",
  "fuse", "fuseAll", "cut", "intersect", "fillet", "translate", "rotate", "mirror",
] as const;

export const brep: typeof kernel = { ...kernel, ...Object.fromEntries(STEADY.map((name) => [name, once(name, kernel[name] as (...from: unknown[]) => unknown)])) };
