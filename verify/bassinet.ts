// compares the exported meshes of the 170 mm bassinet with recorded brepjs measurements. Those have
// 0.25 mm around the tabs, which verify/bassinet-printer.json asks for
// node bassinet.ts FOLDER
import { readFileSync } from "node:fs";

/** Facets lie up to 0.01 mm inside a curved surface, so a side of the box may be that much short. The rest is for 32-bit rounding */
const BOX_TOLERANCE = 0.0101;
/** 0.01 mm over the whole surface would be 0.4 % of the volume. Facets stay far closer on average */
const VOLUME_TOLERANCE = 1e-4;

const [folder] = process.argv.slice(2);
if (!folder) throw new Error("usage: node bassinet.ts FOLDER");
type Part = { id: string; mesh: string; assembled_mesh: string; plate: number; print_transform: number[] };
/** What to measure: the mesh of one part, all parts of a plate, or the finished object */
type Shape = { part: string } | { plate: number } | { assembled: true };
const expected: { shapes: (Shape & { solids: number; volume: number; box: number[] })[] } =
  JSON.parse(readFileSync(new URL("bassinet.json", import.meta.url), "utf8"));

const listed: { parts: Omit<Part, "plate">[]; plates: { number: number; parts: string[] }[] } = JSON.parse(readFileSync(`${folder}/parts.json`, "utf8"));
const parts: Part[] = listed.parts.map((p) => {
  const plate = listed.plates.find((q) => q.parts.includes(p.id));
  if (!plate) throw new Error(`${p.id} is on no plate`);
  return { ...p, plate: plate.number };
});

let failed = false;
const check = (good: boolean, what: string) => {
  console.log(`${good ? "ok  " : "FAIL"} ${what}`);
  failed ||= !good;
};

type Corner = number[];
/** The triangles of a binary STL file, moved by a transform in the order of a 3MF file */
function readTriangles(path: string, transform?: number[]): Corner[][] {
  const data = readFileSync(`${folder}/${path}`);
  const count = data.readUInt32LE(80);
  if (data.length !== 84 + count * 50) throw new Error(`${path} has the wrong length`);
  const move = (p: Corner) => transform ? [0, 1, 2].map((axis) => p[0] * transform[axis] + p[1] * transform[3 + axis] + p[2] * transform[6 + axis] + transform[9 + axis]) : p;
  return Array.from({ length: count }, (_, i) =>
    [0, 1, 2].map((corner) => move([0, 1, 2].map((axis) => data.readFloatLE(96 + i * 50 + corner * 12 + axis * 4)))));
}

function trianglesOf(shape: Shape): Corner[][] {
  if ("assembled" in shape) return parts.flatMap((p) => readTriangles(p.assembled_mesh));
  if ("plate" in shape) return parts.filter((p) => p.plate === shape.plate).flatMap((p) => readTriangles(p.mesh, p.print_transform));
  return parts.filter((p) => p.id === shape.part).flatMap((p) => readTriangles(p.mesh));
}

/** Joins corners at equal places */
function measure(triangles: Corner[][]) {
  const edges = new Map<string, number>();
  const parent = new Map<string, string>();
  const root = (key: string): string => {
    let at = key;
    while (parent.get(at) !== at) at = parent.get(at)!;
    parent.set(key, at);
    return at;
  };
  const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
  let flat = 0, volume = 0;
  for (const p of triangles) {
    for (const q of p) q.forEach((x, axis) => { low[axis] = Math.min(low[axis], x); high[axis] = Math.max(high[axis], x); });
    const keys = p.map(String);
    if (new Set(keys).size < 3) flat++;
    for (const key of keys) if (!parent.has(key)) parent.set(key, key);
    for (let j = 0; j < 3; j++) {
      const [from, to] = [keys[j], keys[(j + 1) % 3]];
      parent.set(root(from), root(to));
      edges.set(`${from}|${to}`, (edges.get(`${from}|${to}`) ?? 0) + 1);
    }
    const [a, b, c] = p;
    volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
  }
  // each edge needs one triangle in each direction
  const open = [...edges].filter(([key, n]) => n !== 1 || edges.get(key.split("|").reverse().join("|")) !== 1).length;
  const solids = new Set([...parent.keys()].map(root)).size;
  return { count: triangles.length, flat, open, solids, volume, box: [...low, ...high] };
}

for (const want of expected.shapes) {
  const got = measure(trianglesOf(want));
  const name = "assembled" in want ? "assembled" : "plate" in want ? `plate ${want.plate}` : want.part;
  check(got.open === 0 && got.flat === 0 && got.solids === want.solids,
    `${name}: ${got.count} triangles, ${got.solids} of ${want.solids} solids, ${got.open} bad edges, ${got.flat} flat`);
  const off = Math.abs(got.volume / want.volume - 1);
  check(off < VOLUME_TOLERANCE, `${name}: volume ${got.volume.toFixed(2)} mm3, expected ${want.volume.toFixed(2)} mm3, ${(off * 100).toFixed(4)} % off`);
  const far = Math.max(...got.box.map((x, i) => Math.abs(x - want.box[i])));
  check(far < BOX_TOLERANCE, `${name}: box within ${far.toFixed(4)} mm`);
}
process.exitCode = failed ? 1 : 0;
