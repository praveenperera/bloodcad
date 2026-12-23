// looks for sizes that no fact notices: moves each smooth surface of a reference mesh a little, and checks the result
// node audit.ts PART [--by MM]
// a surface that goes unnoticed is a size without a fact, or one that the request leaves open
import { mkdirSync } from "node:fs";
import { check, QUICK, readDelivery } from "./facts.ts";
import { modelOf, targetOf } from "./ladder.ts";
import { corner, solidOf, writeStl, type Triangles } from "./mesh.ts";
import { COARSE, trianglesOf } from "./models/kit.ts";
import { cross, dot, length, sub, unit, type Vec } from "./vec.ts";

const [id, option, value] = process.argv.slice(2), by = option === "--by" ? Number(value) : 0.6;
const target = targetOf(id), model = (await modelOf(target))!;
const shapes = model.build();
const folder = new URL(`../../out/ladder/${id}/audit`, import.meta.url).pathname;
mkdirSync(folder, { recursive: true });
for (const file of target.files) writeStl(`${folder}/${file}.stl`, trianglesOf(shapes[file], COARSE));
const delivery = readDelivery(target, folder);
// the quickest facts go first, since one that notices is enough
const later = [["gap", "thin", "wall", "sharp", "teeth"], ["free", "blocked"]];
const rounds = [target.facts.filter((f) => !later.flat().includes(f.kind)), ...later.map((kinds) => target.facts.filter((f) => kinds.includes(f.kind)))]
  .map((facts, i) => ({ ...target, facts, align: i ? target.align : undefined })).filter((t) => t.facts.length);
/** A pattern of many equal surfaces is only tried in part, and no part takes longer than this many seconds */
const MOST = 48, SECONDS = 60, start = performance.now();

/** Groups of triangles that join without an edge */
function surfaces(t: Triangles): number[][] {
  const count = t.length / 9, parent = Array.from({ length: count }, (_, i) => i);
  const root = (i: number): number => { while (parent[i] !== i) i = parent[i] = parent[parent[i]]; return i; };
  const out = Array.from({ length: count }, (_, i) => unit(cross(sub(corner(t, i, 1), corner(t, i, 0)), sub(corner(t, i, 2), corner(t, i, 0)))));
  const sides = new Map<string, number>();
  for (let i = 0; i < count; i++) for (let j = 0; j < 3; j++) {
    const a = corner(t, i, j).join(), b = corner(t, i, (j + 1) % 3).join(), other = sides.get(`${b}|${a}`);
    if (other === undefined) sides.set(`${a}|${b}`, i);
    else if (dot(out[i], out[other]) > Math.cos(Math.PI / 9)) parent[root(i)] = root(other);
  }
  const groups = new Map<number, number[]>();
  for (let i = 0; i < count; i++) { const r = root(i); groups.set(r, [...(groups.get(r) ?? []), i]); }
  return [...groups.values()];
}

let tried = 0, missed = 0, skipped = 0;
for (const file of target.files) {
  const mesh = delivery.solids.get(file)!.triangles;
  const all = surfaces(mesh), step = Math.max(1, all.length / MOST);
  // steps of the golden ratio visit the whole part early, in case the time runs out
  const chosen = Array.from({ length: Math.min(MOST, all.length) }, (_, i) => ({ group: all[Math.floor(i * step)], turn: (i * 0.618034) % 1 })).sort((a, b) => a.turn - b.turn);
  for (const { group } of chosen) {
    if ((performance.now() - start) / 1000 > SECONDS) { skipped++; continue; }
    const corners = new Set(group.flatMap((i) => [0, 1, 2].map((j) => corner(mesh, i, j).join())));
    let area = 0;
    const facing: Vec = [0, 0, 0], middle: Vec = [0, 0, 0];
    for (const i of group) {
      const n = cross(sub(corner(mesh, i, 1), corner(mesh, i, 0)), sub(corner(mesh, i, 2), corner(mesh, i, 0)));
      area += length(n);
      for (const k of [0, 1, 2]) { facing[k] += Math.abs(n[k]); middle[k] += (length(n) * (corner(mesh, i, 0)[k] + corner(mesh, i, 1)[k] + corner(mesh, i, 2)[k])) / 3; }
    }
    if (area < 2) continue;
    for (const k of [0, 1, 2]) for (const way of [by, -by]) {
      if (facing[k] / area < 0.3) continue;
      const bent = new Float64Array(mesh);
      for (let i = 0; i < mesh.length; i += 3) if (corners.has(`${mesh[i]},${mesh[i + 1]},${mesh[i + 2]}`)) bent[i + k] = Math.fround(bent[i + k] + way);
      const solids = new Map(delivery.solids).set(file, solidOf(bent));
      const notices = (part: typeof target) => check(part, { solids, printed: delivery.printed }, { ...QUICK, points: 1500, lines: 6 }).some((r) => !r.ok);
      tried++;
      if (rounds.some(notices)) continue;
      missed++;
      console.log(`${id}: nothing notices ${file} at (${middle.map((m) => (m / area).toFixed(1)).join(", ")}), ${(area / 2).toFixed(0)} mm², moved ${way} along ${"xyz"[k]}`);
    }
  }
}
console.log(`${id}: ${missed} of ${tried} moved surfaces go unnoticed${skipped ? `, ${skipped} surfaces skipped after ${SECONDS} s` : ""}`);
