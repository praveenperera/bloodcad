// writes a folder with parts.json whose parts have bodies, filaments, supports and brims, without any code from this library
// node filaments.ts FOLDER [WIDTH_MM] [MARK_LOW_MM]
import { createHash } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Point } from "./threemf.ts";

const [folder, width = "40", low = "3"] = process.argv.slice(2);
if (!folder) throw new Error("usage: node filaments.ts FOLDER [WIDTH_MM] [MARK_LOW_MM]");
const half = Number(width) / 2;

/** A binary STL file of a block between two corners */
function block([x, y, z]: Point, [X, Y, Z]: Point): Buffer {
  const points: Point[] = [[x, y, z], [X, y, z], [X, Y, z], [x, Y, z], [x, y, Z], [X, y, Z], [X, Y, Z], [x, Y, Z]];
  // counterclockwise seen from outside, two triangles per side
  const sides = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
  const triangles = sides.flatMap(([a, b, c, d]) => [[a, b, c], [a, c, d]]);
  const data = Buffer.alloc(84 + 50 * triangles.length);
  data.writeUInt32LE(triangles.length, 80);
  triangles.forEach((t, i) => t.forEach((corner, c) => points[corner].forEach((value, axis) => data.writeFloatLE(value, 96 + 50 * i + 12 * c + 4 * axis))));
  return data;
}

mkdirSync(join(folder, "parts"), { recursive: true });
function body(id: string, file: string, stl: Buffer, material?: { slot: number; name?: string; color?: string }) {
  writeFileSync(join(folder, "parts", file), stl);
  return { id, mesh: `parts/${file}`, sha256: createHash("sha256").update(stl).digest("hex"), material };
}
const still = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], at = (x: number, y: number, z: number) => [1, 0, 0, 0, 1, 0, 0, 0, 1, x, y, z];
const white = { slot: 1, name: "White PLA", color: "#F0F0F0" }, red = { slot: 3, name: "Red \"silk\" & gloss", color: "#c01020" };
const badge = [
  body("plate", "badge.plate.stl", block([-half, -10, 0], [half, 10, 3]), white),
  // stands on the plate and shares a side with it, or sinks in
  body("mark", "badge.mark.stl", block([-5, -5, Number(low)], [5, 5, 4]), red),
  body("dot", "badge.dot.stl", block([8, -2, 3], [12, 2, 4]), { slot: 4, color: "#1E90FF" }),
  body("rest", "badge.rest.stl", block([-14, -2, 3], [-10, 2, 4])),
];
// the last two triangles of a block are its left side, and the two at 2 its top
const striped = { ...body("dice", "dice.stl", block([-5, -5, 0], [5, 5, 10]), white), faces: [
  { material: red, first: 2, count: 2 }, { material: { slot: 4, color: "#1E90FF" }, first: 10, count: 2 },
] };
const parts = [
  { id: "badge", bodies: badge, supports: "everywhere", brim: "width", brim_mm: 4.123456789, print_transform: at(0, 30, 0), assembly_transform: still },
  { ...body("knob", "knob.stl", block([-6, -6, 0], [6, 6, 12]), red), print_transform: at(0, -30, 0), assembly_transform: at(0, 0, 4), supports: "from-bed", brim: "auto" },
  // a filament without a color
  { ...body("foot", "foot.stl", block([-8, -8, 0], [8, 8, 2]), { slot: 2 }), print_transform: still, assembly_transform: at(0, 0, -2), supports: "off", brim: "off" },
  { ...body("spare", "spare.stl", block([-4, -4, 0], [4, 4, 2])), print_transform: at(40, 0, 0), assembly_transform: at(60, 0, 0) },
  // one body with sides in other filaments
  { ...striped, print_transform: at(-40, 0, 0), assembly_transform: at(-60, 0, 0) },
];
writeFileSync(join(folder, "parts.json"), JSON.stringify({
  format: "printable-parts", version: 1, unit: "mm", model: "badge", bed_mm: { width: 256, depth: 256 }, parts,
  plates: [{ number: 1, name: "badge", parts: ["badge", "knob"] }, { number: 2, name: "feet", parts: ["foot", "spare", "dice"] }],
}, null, 2));
