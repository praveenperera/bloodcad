// reads STEP files with Open CASCADE and compares each with the STL files of the same solids: node step.ts STEP=STL[,STL...]...
// or with what the solids of `stress steps` measure: node step.ts --facts FOLDER
import { readFileSync } from "node:fs";
import { getBounds, getFaces, getSolids, importSTEP, isValid, measureArea, measureVolume, unwrap } from "brepjs/quick";
import { inspect, readStl } from "./mesh.ts";

/** What Open CASCADE makes of a STEP file */
export async function readStep(bytes: Buffer) {
  const shape = unwrap(await importSTEP(new Blob([new Uint8Array(bytes)])));
  const box = getBounds(shape);
  return {
    valid: isValid(shape), solids: getSolids(shape), faces: getFaces(shape).length,
    volume: unwrap(measureVolume(shape as never)) as number, area: unwrap(measureArea(shape as never)) as number,
    box: [box.xMin, box.yMin, box.zMin, box.xMax, box.yMax, box.zMax],
  };
}

/** Lists how a STEP file differs from the triangles of the same solids */
export async function compareStep(step: Buffer, stls: Buffer[]): Promise<{ problems: string[]; facts: string }> {
  const got = await readStep(step), parts = stls.map(readStl), mesh = inspect(parts.flat()), problems: string[] = [];
  // counted file by file, as parts that touch would hang together
  const bodies = parts.reduce((sum, part) => sum + inspect(part).bodies, 0);
  // an STL file rounds its places to 24 bits, so that much is no fault of the other file
  const far = Math.max(...mesh.box.map(Math.abs)), grain = far / 2 ** 23 + 2e-6;
  if (!got.valid) problems.push("Open CASCADE finds it invalid");
  // a tiny hollow that became a solid of its own changes no other number enough
  if (got.solids.length !== bodies) problems.push(`it has ${got.solids.length} solids, expected ${bodies}`);
  if (!(Math.abs(got.volume - mesh.volume) <= grain * mesh.area)) problems.push(`its volume is ${got.volume}, expected ${mesh.volume}`);
  if (!(Math.abs(got.area - mesh.area) <= 1e-6 * mesh.area + 1e-6)) problems.push(`its area is ${got.area}, expected ${mesh.area}`);
  // the box of Open CASCADE has a margin of its tolerance on every side
  got.box.forEach((x, i) => { if (!(Math.abs(x - mesh.box[i]!) <= grain + 1e-5)) problems.push(`its box ends at ${x}, expected ${mesh.box[i]}`); });
  return { problems, facts: `${got.solids.length} bodies, ${got.faces} faces, ${(step.length / 1e6).toFixed(2)} MB` };
}

/** What a STEP file must hold. The volume may be off by `slack`, or by 1e-6 of itself */
export type StepFacts = { solids: number; faces?: number | undefined; volume: number; slack?: number; area?: number; box?: number[] };

/** Checks a STEP file against facts that come from somewhere else */
export const stepOf = (want: StepFacts) => async (bytes: Buffer): Promise<string[]> => {
  const got = await readStep(bytes), problems: string[] = [];
  const near = (what: string, is: number, should: number, slack: number) => { if (!(Math.abs(is - should) <= slack)) problems.push(`has ${what} ${is}, expected ${should}`); };
  if (!got.valid) problems.push("is not valid for Open CASCADE");
  near("solids:", got.solids.length, want.solids, 0);
  if (want.faces !== undefined) near("faces:", got.faces, want.faces, 0);
  near("a volume of", got.volume, want.volume, want.slack ?? 1e-6 * want.volume);
  if (want.area !== undefined) near("an area of", got.area, want.area, 1e-6 * want.area);
  // the box of Open CASCADE has a margin of its tolerance on every side
  want.box?.forEach((x, i) => near(`a box that ends`, got.box[i]!, x, 1e-5));
  return problems;
};

/** Checks the STEP files of `stress steps` in a folder. Each line of its `facts.txt` says what one of them must hold */
async function checkFacts(folder: string): Promise<number> {
  let faulty = 0;
  const lines = readFileSync(`${folder}/facts.txt`, "utf8").split("\n").filter(Boolean);
  for (const line of lines) {
    const [name, ...rest] = line.split(" ") as [string, ...string[]];
    const [solids, faces, volume, area, ...box] = rest.map(Number) as [number, number, number, number, ...number[]];
    if (box.length !== 6 || !box.every(Number.isFinite)) throw new Error(`cannot read the facts "${line}"`);
    const problems = await stepOf({ solids, faces, volume, slack: 1e-6 * volume + 2e-7 * area, area, box })(readFileSync(`${folder}/${name}`))
      .catch((e: Error) => [`cannot be read: ${e.message}`]);
    if (problems.length) { faulty++; console.log(`FAIL ${name} ${problems.join(", ")}`); }
  }
  console.log(`${lines.length} files, ${faulty} faulty`);
  return lines.length === 0 ? 1 : faulty;
}

if (process.argv[1]?.endsWith("/step.ts") && process.argv[2] === "--facts") {
  if (await checkFacts(process.argv[3]!)) process.exitCode = 1;
} else if (process.argv[1]?.endsWith("/step.ts")) {
  let failed = process.argv.length < 3;
  for (const pair of process.argv.slice(2)) {
    const [step, stls] = pair.split("=") as [string, string], start = performance.now();
    const { problems, facts } = await compareStep(readFileSync(step), stls.split(",").map((stl) => readFileSync(stl)));
    console.log(`${problems.length ? "FAIL" : "ok  "} ${step}: ${facts}, read in ${((performance.now() - start) / 1000).toFixed(1)} s`);
    for (const problem of problems) { console.log(`       ${problem}`); failed = true; }
  }
  process.exitCode = failed ? 1 : 0;
}
