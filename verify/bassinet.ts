// compares the exported meshes of the 170 mm bassinet with recorded brepjs measurements
// node bassinet.ts FOLDER
import { readFileSync } from "node:fs";

/** Facets lie up to 0.01 mm inside a curved surface, so a side of the box may be that much short. The rest is for 32-bit rounding */
const BOX_TOLERANCE = 0.0101;
/** 0.01 mm over the whole surface would be 0.4 % of the volume. Facets stay far closer on average */
const VOLUME_TOLERANCE = 1e-4;

const [folder] = process.argv.slice(2);
if (!folder) throw new Error("usage: node bassinet.ts FOLDER");
const expected: { files: { path: string; solids: number; volume: number; box: number[] }[] } =
  JSON.parse(readFileSync(new URL("bassinet.json", import.meta.url), "utf8"));

let failed = false;
const check = (good: boolean, what: string) => {
  console.log(`${good ? "ok  " : "FAIL"} ${what}`);
  failed ||= !good;
};

/** Reads a binary STL file and joins corners at equal places */
function readMesh(path: string) {
  const data = readFileSync(path);
  const count = data.readUInt32LE(80);
  if (data.length !== 84 + count * 50) throw new Error(`${path} has the wrong length`);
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
  for (let i = 0; i < count; i++) {
    const p = [0, 1, 2].map((corner) => [0, 1, 2].map((axis) => data.readFloatLE(96 + i * 50 + corner * 12 + axis * 4)));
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
  return { count, flat, open, solids, volume, box: [...low, ...high] };
}

for (const want of expected.files) {
  const got = readMesh(`${folder}/${want.path}`);
  check(got.open === 0 && got.flat === 0 && got.solids === want.solids,
    `${want.path}: ${got.count} triangles, ${got.solids} of ${want.solids} solids, ${got.open} bad edges, ${got.flat} flat`);
  const off = Math.abs(got.volume / want.volume - 1);
  check(off < VOLUME_TOLERANCE, `${want.path}: volume ${got.volume.toFixed(2)} mm3, expected ${want.volume.toFixed(2)} mm3, ${(off * 100).toFixed(4)} % off`);
  const far = Math.max(...got.box.map((x, i) => Math.abs(x - want.box[i])));
  check(far < BOX_TOLERANCE, `${want.path}: box within ${far.toFixed(4)} mm`);
}
process.exitCode = failed ? 1 : 0;
