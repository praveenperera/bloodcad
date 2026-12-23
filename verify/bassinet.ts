// checks an exported bassinet against recorded brepjs measurements, using the newer kernel inside brepjs
// node bassinet.ts CANDIDATE_FOLDER [BASELINE_STEP]
// a baseline STEP file adds a cut of each solid from its counterpart
import { readFileSync } from "node:fs";
import { cut, getBounds, getFaces, getSolids, importSTEP, intersect, isValid, measureDistance, measureVolume, unwrap } from "brepjs/quick";

const [candidate, baselineStep] = process.argv.slice(2);
if (!candidate) throw new Error("usage: node bassinet.ts CANDIDATE_FOLDER [BASELINE_STEP]");
const expected: {
  solids: { name: string; volume: number; faces: number; box: number[] }[];
  meshes: { path: string; volume: number; box: number[] }[];
} = JSON.parse(readFileSync(new URL("bassinet.json", import.meta.url), "utf8"));

let failed = false;
const check = (good: boolean, what: string) => {
  console.log(`${good ? "ok  " : "FAIL"} ${what}`);
  failed ||= !good;
};
const farthest = (a: number[], b: number[]) => Math.max(...a.map((x, i) => Math.abs(x - b[i])));
const volume = (shape: any): number => getSolids(shape).reduce((sum, solid: any) => sum + Number(unwrap(measureVolume(solid) as any)), 0);
const box = (shape: any) => { const b = getBounds(shape); return [b.xMin, b.yMin, b.zMin, b.xMax, b.yMax, b.zMax]; };

/** Reads the solids of an assembly from left to right */
async function solids(path: string): Promise<any[]> {
  const shape: any = unwrap(await importSTEP(new Blob([readFileSync(path)])));
  const middle = (solid: any) => getBounds(solid).xMin + getBounds(solid).xMax;
  return getSolids(shape).sort((a: any, b: any) => middle(a) - middle(b)) as any[];
}

function readMesh(path: string) {
  const data = readFileSync(path);
  const count = data.readUInt32LE(80);
  if (data.length !== 84 + count * 50) throw new Error(`${path} has the wrong length`);
  const edges = new Map<string, number>();
  const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
  let flat = 0, sum = 0;
  for (let i = 0; i < count; i++) {
    const p = [0, 1, 2].map((corner) => [0, 1, 2].map((axis) => data.readFloatLE(96 + i * 50 + corner * 12 + axis * 4)));
    for (const q of p) q.forEach((x, axis) => { low[axis] = Math.min(low[axis], x); high[axis] = Math.max(high[axis], x); });
    const keys = p.map(String);
    if (new Set(keys).size < 3) flat++;
    // +1 one way and -1 the other, so a closed and consistently wound mesh sums to zero
    for (let j = 0; j < 3; j++) {
      const [from, to] = [keys[j], keys[(j + 1) % 3]];
      const [key, turn] = from < to ? [`${from}|${to}`, 1] : [`${to}|${from}`, -1];
      edges.set(key, (edges.get(key) ?? 0) + turn);
    }
    const [a, b, c] = p;
    sum += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
  }
  return { count, flat, open: [...edges.values()].filter((n) => n !== 0).length, volume: sum, box: [...low, ...high] };
}

for (const want of expected.meshes) {
  const got = readMesh(`${candidate}/${want.path}`);
  check(got.open === 0 && got.flat === 0, `${want.path}: ${got.count} triangles, ${got.open} open edges, ${got.flat} flat`);
  check(Math.abs(got.volume / want.volume - 1) < 1e-4, `${want.path}: volume ${got.volume.toFixed(2)} mm3, expected ${want.volume.toFixed(2)} mm3`);
  check(farthest(got.box, want.box) < 0.025, `${want.path}: bounding box within ${farthest(got.box, want.box).toFixed(4)} mm`);
}

const mine = await solids(`${candidate}/bassinet.step`);
const theirs = baselineStep ? await solids(baselineStep) : undefined;
check(mine.length === expected.solids.length, `${mine.length} solids in the assembly`);
for (const [i, want] of expected.solids.entries()) {
  const solid = mine[i];
  check(isValid(solid), `${want.name}: valid topology`);
  check(getFaces(solid).length === want.faces, `${want.name}: ${getFaces(solid).length} faces, expected ${want.faces}`);
  check(Math.abs(volume(solid) / want.volume - 1) < 1e-6, `${want.name}: volume ${volume(solid)} mm3, expected ${want.volume} mm3`);
  check(farthest(box(solid), want.box) < 1e-5, `${want.name}: bounding box within ${farthest(box(solid), want.box)} mm`);
  if (theirs) {
    const rest = volume(unwrap(cut(solid, theirs[i]))) + volume(unwrap(cut(theirs[i], solid)));
    check(rest < 0.01, `${want.name}: ${rest} mm3 left after cutting each version from the other`);
  }
  if (want.name !== "basket") {
    const gap = unwrap(measureDistance(mine[1], solid));
    check(gap < 0.001, `${want.name}: ${gap} mm from the basket`);
    check(getSolids(unwrap(intersect(mine[1], solid)) as any).length === 0, `${want.name}: does not overlap the basket`);
  }
}
process.exitCode = failed ? 1 : 0;
