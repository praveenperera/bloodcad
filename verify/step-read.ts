// writes the shapes of the cases as STEP files with brepjs, reads them with build/step, and compares the solids: node step-read.ts FOLDER [PART OF]
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { exportSTEPConfigured, getSolids, unwrap } from "brepjs/quick";
import type { Area } from "./areas.ts";
import { loadCases, type Built } from "./harness.ts";
import { CHORD, compareMesh, exact, readStl } from "./mesh.ts";

const [folder, partText = "0", ofText = "1", ...rest] = process.argv.slice(2), turn = Number(partText), of = Number(ofText);
if (!folder || rest.length > 0 || !Number.isInteger(turn) || !Number.isInteger(of) || turn < 0 || turn >= of) throw new Error("usage: node step-read.ts FOLDER [PART OF], such as out/x 0 2 for the first half");
/** The areas that build shapes with many kinds of faces. The others repeat them */
const areas: Area[] = ["foundation", "curves-2d", "solids", "io", "text-projection"];
// each file has another unit and another version of the format than the one before it
const forms = [{ unit: "mm", schema: 214 }, { unit: "inch", schema: 203 }, { unit: "m", schema: 242 }, { unit: "cm", schema: 214 }];
/** Surfaces and curves that the reader does not know yet */
const unknown = /B_SPLINE_SURFACE|SURFACE_OF_(REVOLUTION|LINEAR_EXTRUSION)|OFFSET_SURFACE/;

/** Open CASCADE prints a page for each file that it writes */
function quietly<T>(make: () => T): T {
  const write = process.stdout.write;
  process.stdout.write = () => true;
  try { return make(); } finally { process.stdout.write = write; }
}

rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
let failed = 0, read = 0, missing = 0, count = 0;
const cases = await loadCases();
for (const area of areas) for (const [name, one] of Object.entries(cases.get(area)!)) {
  if (one.kind !== "builds" || count++ % of !== turn) continue;
  const parts = Object.entries(((await one.make()) as Built).parts ?? {});
  for (const [part, shape] of parts) {
    const base = `${area}-${name}-${part}`, file = `${folder}/${base}.step`, stl = `${folder}/${base}.stl`, form = forms[(turn + read + missing) % forms.length]!;
    const text = quietly(() => unwrap(exportSTEPConfigured([{ shape: shape as any, name: part }], { ...form, modelUnit: "mm" })) as string);
    writeFileSync(file, text);
    const run = spawnSync("build/step", [file, "--stl", stl], { encoding: "utf8" }), said = run.stdout + run.stderr, problems: string[] = [];
    if (unknown.test(text)) {
      // a body that is left out has its line, and no file claims to have it
      missing++;
      if (!said.includes("NOT READ: body ")) problems.push(`has a surface that cannot be read, and says ${said}`);
      if (run.status !== 1 && !/WITHOUT the \d+ bod/.test(said)) problems.push("says that all is well");
    } else {
      read++;
      if (run.status !== 0) problems.push(`is refused: ${said}`);
      else problems.push(...compareMesh(readStl(readFileSync(stl)), await exact(shape, CHORD)));
    }
    if (problems.length) failed++;
    console.log(`${problems.length ? "FAIL" : "ok  "} ${base} ${getSolids(shape as any).length} in ${form.unit}`);
    for (const problem of problems) console.log(`       ${problem}`);
  }
}
console.log(`${read} files read and ${missing} with surfaces that are not read yet, ${failed} wrong`);
process.exitCode = failed > 0 || read === 0 || missing === 0 ? 1 : 0;
