// checks with the real OrcaSlicer that 3MF files keep their parts, and that settings in a project survive opening and slicing
// node check.ts [FILE.3mf ...]
// without a window there is no "Reload from disk", so nothing here covers a part that changes its shape
import { execFile } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { apply, read3mf, readZip, type Mesh, type Point } from "../threemf.ts";
import { bounds, readProject, type Project, type Settings } from "./project.ts";
import { move, writePortable, zip, type Item } from "./write.ts";

const bed = 256;
// the app places plates this far apart
const pitch = bed * 1.2;
const folder = mkdtempSync("/tmp/check-");

// own settings instead of the ones that OrcaSlicer ships. No skirt or brim, so parts may fill the bed
const machine = join(folder, "machine.json"), process_ = join(folder, "process.json");
writeFileSync(machine, JSON.stringify({
  type: "machine", name: "check printer", from: "User", instantiation: "true", version: "2.5.4.0", printer_technology: "FFF",
  printable_area: [`0x0`, `${bed}x0`, `${bed}x${bed}`, `0x${bed}`], printable_height: `${bed}`, nozzle_diameter: ["0.4"], use_relative_e_distances: "0",
}));
writeFileSync(process_, JSON.stringify({
  type: "process", name: "check", from: "User", instantiation: "true", version: "2.5.4.0", compatible_printers: ["check printer"],
  layer_height: "0.2", wall_loops: "2", sparse_infill_density: "15%", skirt_loops: "0", brim_type: "no_brim",
}));

type Slice = { path: string; project: Project; support: number; innerWall: number };

/** Opens a file in OrcaSlicer, slices every plate and reads the project that it exports */
async function slice(path: string, options: string[] = []): Promise<Slice> {
  const out = mkdtempSync(join(folder, "slice-"));
  const log = await new Promise<string>((done) =>
    execFile("/orca/AppRun", [...options, "--slice", "0", "--outputdir", out, "--export-statistics", "--export-3mf", "out.3mf", path],
      { cwd: out, maxBuffer: 1 << 26, timeout: 120_000 }, (error, stdout, stderr) => done(`${error?.message ?? ""}\n${stdout}${stderr}`)));
  const exported = join(out, "out.3mf"), result = join(out, "result.json");
  if (!existsSync(exported)) {
    const reason = existsSync(result) ? JSON.parse(readFileSync(result, "utf8")).error_string : log.trim().slice(-400);
    throw new Error(`OrcaSlicer did not slice ${basename(path)}: ${reason}`);
  }
  const project = readProject(exported);
  const plates = Array.from({ length: project.plates }, (_, i) => JSON.parse(readFileSync(join(out, `plate_${i + 1}.statistics.json`), "utf8")).summary);
  const sum = (feature: RegExp) => plates.reduce((total, { features }) =>
    total + Object.entries<{ volume: number }>(features).reduce((part, [name, { volume }]) => part + (feature.test(name) ? volume : 0), 0), 0);
  return { path: exported, project, support: sum(/^Support/), innerWall: sum(/^Inner wall$/) };
}

/** Opens a portable file at the positions it gives, which the command line otherwise rearranges */
const open = (path: string) => slice(path, ["--load-settings", `${machine};${process_}`, "--arrange", "0"]);

const text = (p: Point) => p.map((x) => +x.toFixed(3)).join(" x ");
const near = (a: Point, b: Point) => a.every((x, i) => Math.abs(x - b[i]) < 0.01);

/** A part as it stands in a file: its name and the corners of the box around it */
type Box = { name: string; low: Point; high: Point };

/** Reads the parts that a portable file puts on the bed */
function readParts(path: string): Box[] {
  const { unit, objects, items } = read3mf(path);
  if (unit !== "millimeter") throw new Error(`${basename(path)} is not in millimeters`);
  if (!items.length) throw new Error(`${basename(path)} has no parts`);
  return items.map(({ id, transform }) => {
    const object = objects.get(id);
    if (!object?.name || !object.mesh) throw new Error(`${basename(path)}: object ${id} needs a name and a mesh of its own, so use a file with plates and not an assembly`);
    return { name: object.name, ...bounds(object.mesh.points.map((p) => apply(transform, p))) };
  });
}

/** Lists every way in which a project differs from the parts that a file should hold */
function partProblems(wanted: Box[], { items, plates }: Project): string[] {
  const problems: string[] = [], left = [...items];
  const spots = new Set(wanted.map(({ low }) => `${Math.floor(low[0] / pitch)},${Math.floor(low[1] / pitch)}`));
  if (plates !== spots.size) problems.push(`${plates} plates, expected ${spots.size}`);
  for (const { name, low, high } of wanted) {
    const at = left.findIndex((item) => item.name === name);
    if (at < 0) { problems.push(`${name} is missing`); continue; }
    const [part] = left.splice(at, 1)[0].parts;
    const size = high.map((x, i) => x - low[i]) as unknown as Point, got = part.high.map((x, i) => x - part.low[i]) as unknown as Point;
    const place: Point = [low[0] - Math.floor(low[0] / pitch) * pitch, low[1] - Math.floor(low[1] / pitch) * pitch, low[2]];
    if (!near(got, size)) problems.push(`${name} is ${text(got)} mm, expected ${text(size)} mm`);
    else if (!near(part.low, place)) problems.push(`${name} starts at ${text(part.low)} on its plate, expected ${text(place)}`);
  }
  return [...problems, ...left.map(({ name }) => `${name} is not in the file`)];
}

type Tuned = { object: string; part?: string; settings: Settings; paint?: Record<string, number> };
// a part with settings of its own is a modifier here

/** Lists every setting and painted area that a project lost */
const settingProblems = (wanted: Tuned[], { items }: Project): string[] => wanted.flatMap(({ object, part, settings, paint }) => {
  const item = items.find(({ name }) => name === object);
  const holder = part ? item?.parts.find(({ name }) => name === part) : item;
  if (!item || !holder) return [`${part ?? object} is missing`];
  if ("kind" in holder && holder.kind !== "modifier_part") return [`${part} is a ${holder.kind}, expected a modifier`];
  return [
    ...Object.entries(settings).filter(([key, value]) => holder.settings[key] !== value)
      .map(([key, value]) => `${part ?? object}: ${key} is ${holder.settings[key] ?? "not set"}, expected ${value}`),
    ...Object.entries(paint ?? {}).filter(([kind, count]) => item.parts[0].paint[kind] !== count)
      .map(([kind, count]) => `${object}: ${kind} on ${item.parts[0].paint[kind] ?? 0} triangles, expected ${count}`),
  ];
});

/** Extrudes a counterclockwise outline of x and z along y, closed by the given triangles */
function extrude(outline: [number, number][], depth: number, cap: Point[]): Mesh {
  const n = outline.length;
  return {
    points: [-depth / 2, depth / 2].flatMap((y) => outline.map(([x, z]): Point => [x, y, z])),
    triangles: [
      ...cap, ...cap.map(([a, b, c]): Point => [a + n, c + n, b + n]),
      ...outline.flatMap((_, i): Point[] => { const j = (i + 1) % n; return [[i, i + n, j + n], [i, j + n, j]]; }),
    ],
  };
}
const block = (x: number, y: number, z: number): Mesh =>
  extrude([[-x / 2, 0], [x / 2, 0], [x / 2, z], [-x / 2, z]], y, [[0, 1, 2], [0, 2, 3]]);
/** A post with an arm on each side, so the undersides of the arms need support */
const bracket = (right: number): Mesh => extrude(
  [[-10, 0], [10, 0], [10, 25], [right, 25], [right, 31], [-30, 31], [-30, 25], [-10, 25]], 30,
  [[0, 1, 2], [0, 2, 7], [5, 6, 7], [5, 7, 2], [5, 2, 3], [5, 3, 4]]);

const sample: Item[] = [
  { name: "bracket", mesh: bracket(30), transform: move(128, 128, 0) },
  { name: "knob", mesh: block(20, 20, 20), transform: move(200, 128, 0) },
  { name: "tag", mesh: block(30, 20, 10), transform: move(70, 128, 0) },
];
// written out by hand, so an error in the functions above cannot hide itself
const sampleParts: Box[] = [
  { name: "bracket", low: [98, 113, 0], high: [158, 143, 31] },
  { name: "knob", low: [190, 118, 0], high: [210, 138, 20] },
  { name: "tag", low: [55, 118, 0], high: [85, 138, 10] },
];

/** The same marks that make OrcaSlicer open a file from another program on several plates */
const twoPlates = {
  metadata: { orca_published: "1", orca_published_keys: "[]", orca_published_config: "wipe_tower_rotation_angle = 0\n" },
  files: {
    "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config>${[1, 2].map((i) =>
      `<plate><metadata key="plater_id" value="${i}"/><metadata key="plater_name" value="plate ${i}"/><model_instance><metadata key="object_id" value="${i}"/><metadata key="instance_id" value="0"/></model_instance></plate>`).join("")}</config>`,
  },
};

const tunedSettings: Tuned[] = [
  { object: "bracket", settings: { wall_loops: "4", sparse_infill_density: "40%", enable_support: "1", support_type: "tree(manual)" }, paint: { paint_supports: 4 } },
  { object: "bracket", part: "denser", settings: { wall_loops: "3", sparse_infill_density: "80%" } },
  { object: "knob", settings: { wall_loops: "3" }, paint: { paint_seam: 2 } },
];

/** Adds to a project what a person sets in the window: settings, a modifier block and paint. Skips one bracket setting if asked */
function tune(from: string, to: string, skip?: string): void {
  const files = readZip(from);
  const change = (name: string, edit: (xml: string) => string) => {
    const before = files.get(name)!.toString("utf8"), after = edit(before);
    if (after === before) throw new Error(`could not change ${name}`);
    files.set(name, Buffer.from(after));
  };
  const lines = (settings: Settings) => Object.entries(settings).filter(([key]) => key !== skip).map(([key, value]) => `<metadata key="${key}" value="${value}"/>`).join("");
  const mesh = (object: string) => [...files.keys()].find((name) => name.startsWith(`3D/Objects/${object}_`))!;
  const paint = (object: string, kind: string, chosen: (p: Point) => boolean) => change(mesh(object), (xml) => {
    const points = [...xml.matchAll(/<vertex x="([^"]*)" y="([^"]*)" z="([^"]*)"/g)].map(([, ...p]) => p.map(Number) as unknown as Point);
    // 4 marks a whole triangle as chosen by the brush
    return xml.replace(/<triangle v1="(\d+)" v2="(\d+)" v3="(\d+)"/g, (tag, ...v) => v.slice(0, 3).every((i) => chosen(points[+i])) ? `${tag} ${kind}="4"` : tag);
  });
  const [onBracket, onBlock, onKnob] = tunedSettings.map(({ settings }) => settings);
  change("Metadata/model_settings.config", (xml) => xml
    .replace(/<object id[^>]*>\s*<metadata key="name" value="bracket"\/>[\s\S]*?(?=<\/object>)/, (object) =>
      `${object.replace(/value="bracket"\/>/, (name) => name + lines(onBracket))}<part id="90" subtype="modifier_part"><metadata key="name" value="denser"/>${lines(onBlock)}</part>`)
    .replace(/<metadata key="name" value="knob"\/>/, (name) => name + lines(onKnob)));
  change("3D/3dmodel.model", (xml) => xml.replace(/<component p:path="(\/3D\/Objects\/bracket_[^"]*)"[^>]*>/, (component, path) =>
    `${component}<component p:path="${path}" objectid="90" transform="1 0 0 0 1 0 0 0 1 -25 0 6"/>`));
  // the app keeps meshes centered, so the undersides of the arms are 9.5 mm above the middle
  paint("bracket", "paint_supports", ([, , z]) => z === 9.5);
  paint("knob", "paint_seam", ([, y]) => y === -10);
  const { points, triangles } = block(12, 12, 12);
  change(mesh("bracket"), (xml) => xml.replace("</resources>", `<object id="90" type="model"><mesh><vertices>${
    points.map(([x, y, z]) => `<vertex x="${x}" y="${y}" z="${z}"/>`).join("")}</vertices><triangles>${
    triangles.map(([a, b, c]) => `<triangle v1="${a}" v2="${b}" v3="${c}"/>`).join("")}</triangles></mesh></object></resources>`));
  zip(to, files);
}

let failed = false;
function report(what: string, problems: string[]): void {
  console.log(problems.length ? `FAIL ${what}\n${problems.map((line) => `       ${line}`).join("\n")}` : `ok   ${what}`);
  failed ||= problems.length > 0;
}
/** Runs one check, so an error in it does not hide the others */
const check = (what: string, run: () => Promise<string[]>) => run().catch((error: Error) => [error.message]).then((problems) => report(what, problems));
/** Reports a bad input that was not refused for exactly the expected reason */
const refused = (problems: string[], reason: string) =>
  problems.length === 1 && problems[0] === reason ? [] : [`expected only "${reason}", got ${problems.length ? problems.join(", ") : "no problem"}`];

const write = (name: string, items: Item[], extra?: typeof twoPlates): string => {
  const inner = join(folder, name);
  mkdirSync(inner);
  writePortable(join(inner, "parts.3mf"), items, extra);
  return join(inner, "parts.3mf");
};

const given = process.argv.slice(2);
if (given.length) {
  for (const path of given) await check(`${basename(path)}: every part has its name, size and place, and slices`, async () => partProblems(readParts(path), (await open(path)).project));
} else {
  const plain = open(write("plain", sample));
  await Promise.all([
    check("portable file: names, sizes and places of three parts are kept", async () => partProblems(sampleParts, (await plain).project)),
    check("portable file with two plates: opens on both", async () => {
      const parts = [sample[0], { ...sample[2], transform: move(70 + pitch, 128, 0) }];
      const { project } = await open(write("plates", parts, twoPlates));
      return [...partProblems([sampleParts[0], { ...sampleParts[2], low: [55 + pitch, 118, 0], high: [85 + pitch, 138, 10] }], project),
        ...project.items.filter(({ plate }, i) => plate !== i + 1).map(({ name, plate }) => `${name} is on plate ${plate}`)];
    }),
    check("project: settings, modifier and paint are kept and used", async () => {
      const before = await plain, path = join(folder, "tuned.3mf");
      tune(before.path, path);
      const after = await slice(path);
      return [...partProblems(sampleParts, after.project), ...settingProblems(tunedSettings, after.project),
        ...(before.support === 0 && after.support > 100 ? [] : [`support is ${before.support} mm3 before and ${after.support} mm3 after painting`]),
        ...(after.innerWall > before.innerWall * 1.5 ? [] : [`inner walls are ${before.innerWall} mm3 before and ${after.innerWall} mm3 with more walls`])];
    }),
    check("bad input: a wrong size is refused", async () => {
      const { project } = await open(write("size", [{ ...sample[0], mesh: bracket(30.5) }, ...sample.slice(1)]));
      return refused(partProblems(sampleParts, project), "bracket is 60.5 x 30 x 31 mm, expected 60 x 30 x 31 mm");
    }),
    check("bad input: a missing part is refused", async () => {
      const { project } = await open(write("missing", [sample[0], sample[2]]));
      return refused(partProblems(sampleParts, project), "knob is missing");
    }),
    check("bad input: a lost setting is refused", async () => {
      const path = join(folder, "lost.3mf");
      tune((await plain).path, path, "enable_support");
      return refused(settingProblems(tunedSettings, (await slice(path)).project), "bracket: enable_support is not set, expected 1");
    }),
  ]);
}
if (failed) process.exitCode = 1;
