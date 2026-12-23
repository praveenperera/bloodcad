// lists what OrcaSlicer says about the parts of the ladder, each turned the way that its request says. `blood run orca.main -- ladder` runs it
// no warning is no proof: a bar that hangs from a post gets none. So this also lets it place supports, and tells where
import { execFile } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { join } from "node:path";
import { readDelivery } from "./facts.ts";
import { targetOf, targets } from "./ladder.ts";
import { boundsOf, moved, writeStl, type Triangles } from "./mesh.ts";
import { shift } from "./vec.ts";

const BED = 256;
const folder = mkdtempSync(join(tmpdir(), "slice-"));
const settings = (name: string, content: object) => { writeFileSync(join(folder, name), JSON.stringify({ from: "User", instantiation: "true", version: "2.5.4.0", ...content })); return join(folder, name); };
const machine = settings("machine.json", {
  type: "machine", name: "check printer", printer_technology: "FFF", nozzle_diameter: ["0.4"], use_relative_e_distances: "0",
  printable_area: ["0x0", `${BED}x0`, `${BED}x${BED}`, `0x${BED}`], printable_height: `${BED}`,
});
const process_ = (name: string, more: object) => settings(`${name}.json`, {
  type: "process", name: "check", compatible_printers: ["check printer"], layer_height: "0.2", wall_loops: "2",
  sparse_infill_density: "15%", skirt_loops: "0", brim_type: "no_brim", ...more,
});
// OrcaSlicer counts the angle from the bed, so 40° is the limit of the ladder. Bridges may stay without supports there
const automatic = { enable_support: "1", support_type: "normal(auto)" };
const ways = {
  plain: process_("plain", {}),
  ladder: process_("ladder", { ...automatic, support_threshold_angle: "40", bridge_no_support: "1" }),
  usual: process_("usual", { ...automatic, support_threshold_angle: "30" }),
};

type Slice = { warnings: string[]; support: number; from: number; to: number };

/** Slices a mesh that lies the way it prints, in the middle of the bed */
async function slice(name: string, mesh: Triangles, way: string): Promise<Slice> {
  const out = mkdtempSync(join(folder, "out-")), file = join(out, `${name}.stl`), { low, high } = boundsOf(mesh);
  writeStl(file, moved(mesh, shift((BED - low[0] - high[0]) / 2, (BED - low[1] - high[1]) / 2, -low[2])));
  const log = await new Promise<string>((done) => execFile("/orca/AppRun",
    ["--load-settings", `${machine};${way}`, "--arrange", "0", "--slice", "0", "--outputdir", out, "--export-statistics", file],
    { cwd: out, maxBuffer: 1 << 26, timeout: 300_000 }, (error, stdout, stderr) => done(`${error?.message ?? ""}\n${stdout}${stderr}`)));
  const result = join(out, "result.json"), numbers = join(out, "plate_1.statistics.json");
  if (!existsSync(numbers)) throw new Error(existsSync(result) ? JSON.parse(readFileSync(result, "utf8")).error_string : log.trim().slice(-300));
  const { summary, layers } = JSON.parse(readFileSync(numbers, "utf8")), { warnings } = JSON.parse(readFileSync(result, "utf8"));
  const heights = layers.filter((l: any) => Object.keys(l.features).some((f) => f.startsWith("Support"))).map((l: any) => l.z);
  rmSync(out, { recursive: true });
  return {
    warnings: (warnings ?? []).map((w: any) => w.text),
    support: Object.entries<any>(summary.features).reduce((sum, [f, { volume }]) => sum + (f.startsWith("Support") ? volume : 0), 0),
    from: Math.min(...heights), to: Math.max(...heights),
  };
}

const [parts, ...chosen] = process.argv.slice(2);
const jobs = (chosen.length ? chosen.map(targetOf) : targets.filter((t) => existsSync(join(parts, t.id)))).flatMap((target) => {
  const { printed } = readDelivery(target, join(parts, target.id));
  return target.files.map((file) => ({ target, file, mesh: printed.get(file)! }));
});
if (jobs.length === 0) throw new Error("the folder has no part of the ladder");

/** A bar on one post. If this gets no warning, the silence about other parts means nothing */
const box = ([a, b, c]: number[], [d, e, f]: number[]) => [[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]]
  .flatMap((t) => t.flatMap((i) => [i & 1 ? d : a, i & 2 ? e : b, i & 4 ? f : c]));
const table = await slice("table", Float64Array.from([...box([-5, -5, 0], [5, 5, 20]), ...box([-40, -20, 20], [40, 20, 24])]), ways.plain);
if (table.warnings.length === 0) throw new Error("OrcaSlicer does not warn about a table on one leg");

const said = ({ support, from, to }: Slice) => (support ? `${support.toFixed(0)} mm³ from ${from.toFixed(1)} to ${to.toFixed(1)} mm` : "none");
const left = [...jobs];
await Promise.all(Array.from({ length: Math.min(4, cpus().length) }, async () => {
  for (let job = left.shift(); job; job = left.shift()) {
    const { target, file, mesh } = job, name = `${target.id}, ${file}`;
    const free = target.facts.some((f) => f.kind === "overhang" && f.file === file);
    try {
      const [plain, ladder, usual] = [await slice(file, mesh, ways.plain), await slice(file, mesh, ways.ladder), await slice(file, mesh, ways.usual)];
      console.log(`${name}: ${target.supports?.[file] ? `needs supports ${target.supports[file]}` : free ? "asks for no supports" : "says nothing about supports"}. ${plain.warnings.join(" ") || "No warning."}\n    supports by the limit of the ladder: ${said(ladder)}. By the usual setting: ${said(usual)}`);
    } catch (error) { process.exitCode = 1; console.log(`FAIL ${name}: ${(error as Error).message}`); }
  }
}));
