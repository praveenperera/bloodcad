// checks with the real OrcaSlicer that 3MF files keep their parts, and that settings in a project survive opening and slicing
// node check.ts [FILE.3mf ...]
// without a window there is no "Reload from disk", so nothing here covers a part that changes its shape
import { execFile } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { apply, read3mf, readZip, type Mesh, type Point, type ThreeMfObject } from "../threemf.ts";
import { filamentIn, leftOut, readObjects, type Findings, type Layer, type Placed } from "./gcode.ts";
import { bounds, filaments, objectSettings, readProject, type Item as Opened, type Project, type Settings } from "./project.ts";
import { move, writePortable, zip, type Item } from "./write.ts";

// width, depth and height of the bed. check.sh passes on another one
const bed = (process.env.BED ?? "256x256x256").split("x").map(Number);
if (bed.length !== 3 || !bed.every((mm) => mm >= 20 && mm <= 5000)) throw new Error(`the bed is ${process.env.BED}, where three sizes from 20 to 5000 mm belong, as in a printer profile, such as 256x256x256`);
const [width, depth, height] = bed;
// what check.sh passes on too. Most profiles print two
const walls = +(process.env.WALLS ?? 2);
if (!Number.isInteger(walls) || walls < 1 || walls > 50) throw new Error(`the number of walls is ${process.env.WALLS}, where a whole number from 1 to 50 belongs`);
// the app places plates this far apart, to the right and to the back
const pitch = [width * 1.2, depth * 1.2];
const folder = mkdtempSync("/tmp/check-");

// own settings instead of the ones that OrcaSlicer ships. No skirt or brim, so parts may fill the bed
const machine = join(folder, "machine.json"), process_ = join(folder, "process.json");
writeFileSync(machine, JSON.stringify({
  type: "machine", name: "check printer", from: "User", instantiation: "true", version: "2.5.4.0", printer_technology: "FFF",
  printable_area: [`0x0`, `${width}x0`, `${width}x${depth}`, `0x${depth}`], printable_height: `${height}`, nozzle_diameter: ["0.4"], use_relative_e_distances: "0",
}));
writeFileSync(process_, JSON.stringify({
  type: "process", name: "check", from: "User", instantiation: "true", version: "2.5.4.0", compatible_printers: ["check printer"],
  layer_height: "0.2", wall_loops: `${walls}`, sparse_infill_density: "15%", skirt_loops: "0", brim_type: "no_brim",
}));

// every place of a body gets a line, so what stays empty was left out. "Classic" walls and these widths are what most
// profiles for a nozzle of 0.4 mm use. Two filaments are enough for the samples
const filled = join(folder, "filled.json");
writeFileSync(filled, JSON.stringify({
  ...JSON.parse(readFileSync(process_, "utf8")), wall_loops: "2", sparse_infill_density: "100%", sparse_infill_pattern: "zig-zag", wall_generator: "classic", detect_thin_wall: "0",
  line_width: "0.42", outer_wall_line_width: "0.42", inner_wall_line_width: "0.45", sparse_infill_line_width: "0.45", internal_solid_infill_line_width: "0.42", top_surface_line_width: "0.42", initial_layer_line_width: "0.5",
}));
const spools = (count: number) => Array.from({ length: count }, (_, i) => {
  const path = join(folder, `filament-${i + 1}.json`);
  writeFileSync(path, JSON.stringify({ type: "filament", name: `check ${i + 1}`, from: "User", instantiation: "true", version: "2.5.4.0", filament_type: ["PLA"], filament_diameter: ["1.75"], compatible_printers: ["check printer"] }));
  return path;
}).join(";");

/** What OrcaSlicer says about a plate: grams, layers, and seconds with its own slow speeds */
type Plate = { weight: number; layer_count: number; time: number };
type Slice = { path: string; project: Project; plates: Plate[]; support: number; innerWall: number; warnings: string[]; objects: () => Map<number, Layer[]>[]; gcode: (plate: number) => string };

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
  // read only when asked for, since it is long
  const gcode = (plate: number) => readFileSync(join(out, `plate_${plate + 1}.gcode`), "utf8");
  const objects = () => plates.map((_, i) => readObjects(gcode(i)));
  const { warnings = [] }: { warnings?: { text: string }[] } = JSON.parse(readFileSync(result, "utf8"));
  return { path: exported, project, plates, objects, gcode, warnings: warnings.map(({ text }) => text), support: sum(/^Support/), innerWall: sum(/^Inner wall$/) };
}

/** What an object has for a setting, its own or that of the whole project */
const chosen = ({ settings }: Project, item: Opened | undefined, key: string) => +(item?.settings[key] ?? settings[key] ?? 0);

/** What a person should know about a file that slices: parts that need supports, other warnings, and supports that are there */
function advice({ project, warnings, support }: Slice): string[] {
  const notes = warnings.map((text) => {
    const air = /^It seems object (.*) has (a floating cantilever|floating regions|large overhangs)\. Please re-orient the object or enable support generation\.$/.exec(text);
    return air ? `${air[1]} needs supports (in the model: supports: .Some(.Everywhere)), or has to lie another way: OrcaSlicer finds ${air[2]}, which would print in the air` : `OrcaSlicer says: ${text}`;
  });
  // OrcaSlicer counts both as supports
  const added = [["enable_support", "supports"], ["raft_layers", "rafts"]].flatMap(([key, what]) => project.items.some((item) => chosen(project, item, key) > 0) ? [what] : []);
  return support > 0 ? [...notes, `OrcaSlicer adds ${support < 10 ? support.toFixed(1) : support.toFixed(0)} mm³ of ${added.join(" and ") || "supports"}`] : notes;
}

/** Opens a portable file at the positions it gives, which the command line otherwise rearranges */
const open = (path: string) => slice(path, ["--load-settings", `${machine};${process_}`, "--arrange", "0"]);

/** The slot of a triangle that is painted all over. `print` has the same rule */
function slotOf(brush: string): number {
  const slot = Array.from({ length: 32 }, (_, i) => i + 1).find((n) => brush === (n < 3 ? `${4 * n}` : n < 18 ? `${(n - 3).toString(16).toUpperCase()}C` : `${(n - 18).toString(16).toUpperCase()}FC`));
  if (!slot) throw new Error(`a triangle with the paint ${brush} is not painted all over with one filament`);
  return slot;
}

type Piece = { name?: string; object: ThreeMfObject & { mesh: Mesh }; local: Item["transform"] };
/** An object on the bed. `label` is for messages, since other programs may leave out the name */
type Given = { id: string; name?: string; label: string; transform: Item["transform"]; whole: boolean; pieces: Piece[] };

/** Reads the objects that a portable file puts on the bed, also those that other programs write, with the meshes in them */
function readGiven(path: string): { items: Given[]; config: string; untyped: string[] } {
  const { unit = "millimeter", objects, items, parts, untyped } = read3mf(path, true), file = basename(path);
  if (unit !== "millimeter") throw new Error(`${file} is not in millimeters`);
  if (!items.length) throw new Error(`${file} has no parts`);
  const pieces = (id: string, local: Item["transform"], around: string[]): Piece[] => {
    const object = objects.get(id);
    if (!object) throw new Error(`${file} has no object ${id}`);
    if (around.includes(id)) throw new Error(`${file}: object ${id} is a part of itself`);
    const { name, mesh } = object;
    return mesh ? [{ name, object: { ...object, mesh }, local }]
      : object.components.flatMap((inner) => pieces(inner.id, within(local, inner.transform), [...around, id]));
  };
  return {
    config: parts.get("Metadata/model_settings.config") ?? "", untyped,
    items: items.map(({ id, transform }, i) => {
      const found = pieces(id, move(0, 0, 0), []), { name, mesh } = objects.get(id)!, label = name ?? `object ${i + 1}`;
      if (!found.some(({ object }) => object.mesh.triangles.length)) throw new Error(`${file}: ${label} has no triangles`);
      return { id, name, label, transform, whole: !!mesh, pieces: found };
    }),
  };
}
/** One transform for a second one inside a first */
const within = (outer: Item["transform"], inner: Item["transform"]): Item["transform"] => {
  const [origin, ...ends] = ([[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]] as Point[]).map((p) => apply(outer, apply(inner, p)));
  return [...ends.flatMap((end) => end.map((x, axis) => x - origin[axis])), ...origin];
};

/** Places the objects of a portable file on their plates, by the number of the plate from 0 */
function placedObjects(path: string): { plate: number; name?: string; bodies: Placed[] }[] {
  const { items, config } = readGiven(path), slots = filaments(config);
  const all = items.map(({ id, name, label, transform, whole, pieces }) => {
    const { object: own = 0, parts: inner = [] } = slots.get(id) ?? {};
    const bodies = pieces.map(({ name: body, object: { mesh, faces }, local }, i): Placed => ({
      name: whole ? label : `${label}, ${body ?? `body ${i + 1}`}`, slot: (whole ? own : inner[i] || own) || 1,
      paint: [...new Set([...faces.values()].flatMap(({ brush }) => brush === undefined ? [] : [slotOf(brush)]))], triangles: mesh.triangles.map((t) => t.map((i) => apply(transform, apply(local, mesh.points[i])))),
    }));
    const { low } = bounds(bodies.flatMap(({ triangles }) => triangles.flat()));
    return { name, corner: [0, 1].map((axis) => Math.floor(low[axis] / pitch[axis])), bodies };
  });
  // plates go along rows, from the back to the front
  const corners = [...new Set(all.map(({ corner: [x, y] }) => `${-y},${x}`))].map((c) => c.split(",").map(Number)).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  return all.map(({ name, corner: [x, y], bodies }) => ({
    name,
    plate: corners.findIndex((c) => c[0] === -y && c[1] === x),
    bodies: bodies.map((body) => ({ ...body, triangles: body.triangles.map((t) => t.map(([px, py, pz]): Point => [px - x * pitch[0], py - y * pitch[1], pz])) })),
  }));
}

/** Slices a file with as many filaments as it needs, and finds the bodies that theirs leaves out */
async function slotFindings(path: string): Promise<Findings> {
  const placed = placedObjects(path), count = Math.max(...placed.flatMap(({ bodies }) => bodies.flatMap(({ slot, paint }) => [slot, ...paint])));
  const { project, objects } = await slice(path, ["--load-settings", `${machine};${filled}`, "--load-filaments", spools(count), "--arrange", "0"]);
  const found = objects().flatMap((printed, i) => {
    // the G-code numbers the objects of a plate in the order of the file. An object that names no plate has 0
    const wanted = placed.filter(({ plate }) => plate === i), opened = project.items.filter(({ plate }) => (plate || i + 1) === i + 1);
    const names = (list: { name?: string }[]) => list.map(({ name = "an object without a name" }) => name).join(", ");
    // OrcaSlicer makes up a name for an object without one
    if (wanted.length !== opened.length || wanted.some(({ name }, k) => name !== undefined && name !== opened[k].name)) throw new Error(`plate ${i + 1} has ${names(opened)}, expected ${names(wanted)}`);
    return wanted.map(({ bodies }, k) => leftOut(bodies, printed.get(k) ?? [], chosen(project, opened[k], "raft_layers") > 0));
  });
  return { problems: found.flatMap(({ problems }) => problems), notes: found.flatMap(({ notes }) => notes) };
}
/** The same for a file in which nothing is worth a note */
const slotProblems = async (path: string): Promise<string[]> => { const { problems, notes } = await slotFindings(path); return [...problems, ...notes]; };

/** Plastic, layers and time of each plate, in words */
const plateLines = (plates: Plate[]): string[] => plates.map(({ weight, layer_count, time }, i) => {
  const minutes = Math.round(time / 60);
  return `plate ${i + 1}: ${weight.toFixed(1)} g of PLA in ${layer_count} layers, ${Math.floor(minutes / 60)} h ${minutes % 60} min at made-up slow speeds, with ${walls} ${walls === 1 ? "wall" : "walls"} and 15% infill`;
});

const text = (p: Point) => p.map((x) => +x.toFixed(3)).join(" x ");
const near = (a: Point, b: Point) => a.every((x, i) => Math.abs(x - b[i]) < 0.01);

/** A part as it stands in a file: its name if it has one that OrcaSlicer keeps, its filament and the corners of the box around it */
type Box = { name?: string; low: Point; high: Point; filament?: number; strokes?: Map<string, Pick<Box, "low" | "high">>; bodies?: Box[] };

/** Reads the parts that a portable file puts on the bed */
function readParts(path: string): Box[] {
  const { items, config } = readGiven(path), chosen = filaments(config);
  return items.map(({ id, name, transform, whole, pieces }) => {
    const filament = chosen.get(id)?.object;
    const bodies = pieces.map(({ name: body, object: { mesh, faces }, local }, i): Box => {
      const place = (triangles: Mesh["triangles"]) => bounds([...new Set(triangles.flat())].map((i) => apply(transform, apply(local, mesh.points[i]))));
      // the box around the triangles of each brush
      const brushes = [...new Set([...faces.values()].flatMap(({ brush }) => brush ?? []))];
      const strokes = new Map(brushes.map((brush) => [brush, place(mesh.triangles.filter((_, i) => faces.get(i)?.brush === brush))]));
      // OrcaSlicer takes the names of bodies from its own settings only
      return { name: config ? body : undefined, filament: chosen.get(id)?.parts[i], strokes, ...place(mesh.triangles) };
    });
    return whole ? { ...bodies[0], name, filament } : { name, filament, bodies, ...bounds(bodies.flatMap(({ low, high }) => [low, high])) };
  });
}

/** Lists every way in which a project differs from the parts that a file should hold */
function partProblems(wanted: Box[], { items, plates }: Project): string[] {
  const problems: string[] = [], left = [...items];
  const spots = new Set(wanted.map(({ low }) => `${Math.floor(low[0] / pitch[0])},${Math.floor(low[1] / pitch[1])}`));
  if (plates !== spots.size) problems.push(`${plates} plates, expected ${spots.size}`);
  for (const [i, { name: given, low, high, filament, strokes, bodies }] of wanted.entries()) {
    // both list the objects in the same order, which is all there is to go by without a name
    const here = left.indexOf(items[i]), name = given ?? `object ${i + 1}`;
    const at = here >= 0 && (given === undefined || items[i].name === given) ? here : left.findIndex((item) => item.name === given);
    if (at < 0) { problems.push(`${name} is missing`); continue; }
    const [item] = left.splice(at, 1);
    const made = item.parts.filter(({ kind }) => kind === "normal_part");
    const corner: Point = [Math.floor(low[0] / pitch[0]) * pitch[0], Math.floor(low[1] / pitch[1]) * pitch[1], 0];
    // OrcaSlicer gives the first filament to an object that names none
    if (item.filament !== (filament || 1)) problems.push(`${name} has filament ${item.filament}, expected ${filament || 1}`);
    if (made.length !== (bodies?.length ?? 1)) { problems.push(`${name} has ${made.length} bodies, expected ${bodies?.length ?? 1}`); continue; }
    (bodies ?? [{ name, low, high, strokes }] as Box[]).forEach((body, i) => {
      const part = made[i], label = bodies ? `${name}, ${body.name ?? `body ${i + 1}`}` : name;
      const size = body.high.map((x, axis) => x - body.low[axis]) as unknown as Point, got = part.high.map((x, axis) => x - part.low[axis]) as unknown as Point;
      const place = body.low.map((x, axis) => x - corner[axis]) as unknown as Point;
      if (bodies && body.name !== undefined && part.name !== body.name) problems.push(`${label} is named ${part.name}`);
      if (bodies && part.filament !== (body.filament ?? 0)) problems.push(`${label} has filament ${part.filament}, expected ${body.filament ?? 0}`);
      if (!near(got, size)) problems.push(`${label} is ${text(got)} mm, expected ${text(size)} mm`);
      else if (!near(part.low, place)) problems.push(`${label} starts at ${text(part.low)} on its plate, expected ${text(place)}`);
      const brushes = body.strokes ?? new Map<string, Pick<Box, "low" | "high">>();
      for (const brush of new Set([...brushes.keys(), ...part.strokes.keys()])) {
        const [want, got] = [brushes.get(brush), part.strokes.get(brush)];
        const spot = want && [want.low, want.high].map((p) => p.map((x, axis) => x - corner[axis]) as unknown as Point);
        if (!spot || !got || !near(got.low, spot[0]) || !near(got.high, spot[1])) problems.push(`${label} has the paint ${brush} ${got ? `from ${text(got.low)} to ${text(got.high)}` : "nowhere"}, expected ${spot ? `from ${text(spot[0])} to ${text(spot[1])}` : "nowhere"}`);
      }
    });
  }
  return [...problems, ...left.map(({ name }) => `${name} is not in the file`)];
}

type Tuned = { object: string; part?: string; settings: Settings; paint?: Record<string, number> };
// a part with settings of its own is a modifier here

/** The settings that a portable file gives its objects, such as supports and a brim */
const askedFor = (path: string, project: Project): Tuned[] => {
  const { items, config } = readGiven(path), given = objectSettings(config);
  return items.flatMap(({ id, name, label }, i) => { const settings = given.get(id) ?? {}; return Object.keys(settings).length ? [{ object: name ?? project.items[i]?.name ?? label, settings }] : []; });
};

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
const raised = ({ points, triangles }: Mesh, z: number, x = 0, y = 0): Mesh => ({ points: points.map((p): Point => [p[0] + x, p[1] + y, p[2] + z]), triangles });
/** A post with an arm on each side, so the undersides of the arms need support */
const bracket = (right: number, under = 25): Mesh => extrude(
  [[-10, 0], [10, 0], [10, under], [right, under], [right, 31], [-30, 31], [-30, under], [-10, under]], 30,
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

/**
 * Two brackets, of which only the first has its supports switched on. Their arms start in the middle of a layer, where
 * the slicer cuts. The first one can have a rib on top that is too thin to print
 */
const supported = (rib = false): string => {
  const mesh = bracket(30, 6.1), held = { name: "held", transform: move(80, 128, 0) };
  return write(`supported-${rib}`, [
    rib ? { ...held, bodies: [{ name: "bracket", mesh }, { name: "rib", mesh: raised(block(0.3, 28, 0.6), 31) }] } : { ...held, mesh },
    { name: "loose", mesh, transform: move(170, 128, 0) },
  ], { files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config><object id="1"><metadata key="name" value="held"/><metadata key="enable_support" value="1"/></object></config>` } });
};

/** Four parts that ask for supports and a brim in the ways that `print` writes, and one that asks for nothing */
const helped: [string, string[], Settings][] = [
  ["everywhere", ["supports", "brim"], { enable_support: "1", support_on_build_plate_only: "0", brim_type: "outer_only", brim_width: "3" }],
  ["bed", ["supports"], { enable_support: "1", support_on_build_plate_only: "1", brim_type: "no_brim" }],
  ["off", [], { enable_support: "0", brim_type: "no_brim" }],
  ["automatic", ["brim"], { brim_type: "auto_brim" }],
  ["quiet", [], {}],
];
const helpedPlace = (i: number): [number, number] => [45 + 80 * (i % 3), 60 + 70 * Math.floor(i / 3)];

/** What the slicer prints around each of them, with settings of the process that say something else */
async function helpers(process: Settings): Promise<string[]> {
  // a thin fin needs a brim by the rules of OrcaSlicer, and the bracket none
  const path = write(`helped-${Object.values(process).join("-")}`, helped.map(([name], i) => ({ name, mesh: name === "automatic" ? block(20, 1.6, 100) : bracket(30, 6), transform: move(...helpedPlace(i), 0) })), {
    files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config>${helped.map(([name, , settings], i) => `<object id="${i + 1}"><metadata key="name" value="${name}"/>${Object.entries(settings).map(([key, value]) => `<metadata key="${key}" value="${value}"/>`).join("")}</object>`).join("")}</config>` } });
  const own = join(mkdtempSync(join(folder, "process-")), "process.json");
  writeFileSync(own, JSON.stringify({ ...JSON.parse(readFileSync(process_, "utf8")), ...process }));
  const { project, gcode } = await slice(path, ["--load-settings", `${machine};${own}`, "--arrange", "0"]);
  const places = helped.map((_, i) => { const [x, y] = helpedPlace(i); return { low: [x - 38, y - 33, 0] as Point, high: [x + 38, y + 33, 0] as Point }; });
  const [supports, brims] = [/^Support/, /^Brim/].map((feature) => filamentIn(gcode(0), feature, places));
  return [...settingProblems(askedFor(path, project), project), ...helped.flatMap(([name, wanted], i) => {
    const got = [...(supports[i] > 1 ? ["supports"] : []), ...(brims[i] > 1 ? ["brim"] : [])];
    // the one that says nothing follows the process
    const want = name !== "quiet" ? wanted : [...(process.enable_support === "1" ? ["supports"] : []), ...(process.brim_type === "outer_only" ? ["brim"] : [])];
    return got.join() === want.join() || name === "automatic" && got.includes("brim") ? [] : [`${name} got ${got.join(" and ") || "nothing"} around it, expected ${want.join(" and ") || "nothing"}`];
  })];
}

/** A badge of three bodies and a knob. The rest of the badge follows its object, which has the first filament */
const colored = (mark: number): string => write(`filaments-${mark}`, [
  { name: "badge", transform: move(128, 128, 0), bodies: [
    { name: "plate", mesh: block(40, 20, 3) }, { name: "mark", mesh: raised(block(10, 10, 1), 3) }, { name: "rest", mesh: raised(block(4, 4, 1), 3, 12) },
  ] },
  { name: "knob", mesh: block(20, 20, 20), transform: move(200, 128, 0) },
], { files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config><object id="1"><metadata key="name" value="badge"/>${
  [["plate", 1], ["mark", mark], ["rest", 0]].map(([name, slot], i) => `<part id="${i + 3}" subtype="normal_part"><metadata key="name" value="${name}"/>${slot ? `<metadata key="extruder" value="${slot}"/>` : ""}</part>`).join("")
}</object><object id="2"><metadata key="name" value="knob"/><metadata key="extruder" value="2"/></object></config>` } });
const coloredParts: Box[] = [
  { name: "badge", low: [108, 118, 0], high: [148, 138, 4], bodies: [
    { name: "plate", low: [108, 118, 0], high: [148, 138, 3], filament: 1 },
    { name: "mark", low: [123, 123, 3], high: [133, 133, 4], filament: 3 },
    { name: "rest", low: [138, 126, 3], high: [142, 130, 4] },
  ] },
  { name: "knob", low: [190, 118, 0], high: [210, 138, 20], filament: 2 },
];

/**
 * A plate of 20 x 40 x 2 mm with a bar 30 mm long and 0.6 mm deep in it, flush with the top or with the bed. OrcaSlicer
 * prints bodies below about 7 mm² with a line of 0.38 mm, so a short bar would not show what happens to long strokes
 */
const inlaid = (width: number, onBed: boolean, slot = 2): string => {
  const [low, side] = [onBed ? 0 : 1.4, (20 - width) / 2], bodies = [
    { name: "bar", mesh: raised(block(width, 30, 0.6), low) }, { name: "floor", mesh: raised(block(20, 40, 1.4), onBed ? 0.6 : 0) },
    ...[-1, 1].map((way) => ({ name: `side ${way}`, mesh: raised(block(side, 40, 0.6), low, (way * (width + side)) / 2) })),
  ];
  return write(`inlaid-${width}-${onBed}-${slot}`, [{ name: "sign", transform: move(128, 128, 0), bodies }], { files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config><object id="1"><metadata key="name" value="sign"/>${
    bodies.map(({ name }, i) => `<part id="${i + 2}" subtype="normal_part"><metadata key="name" value="${name}"/><metadata key="extruder" value="${name === "bar" ? slot : 1}"/></part>`).join("")}</object></config>` } });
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

const write = (name: string, items: Item[], extra?: Parameters<typeof writePortable>[2]): string => {
  const inner = join(folder, name);
  mkdirSync(inner);
  writePortable(join(inner, "parts.3mf"), items, extra);
  return join(inner, "parts.3mf");
};

/** Writes a file in the forms that other programs use: names left out or with marks, objects in objects, no unit, and paths without a slash */
function foreign(): string {
  const path = join(folder, "foreign.3mf"), xml = "<?xml version='1.0'?>\n", mesh = block(20, 20, 5);
  const model = "http://schemas.microsoft.com/3dmanufacturing", types = "application/vnd";
  const body = `<mesh><vertices>${mesh.points.map(([x, y, z]) => `<vertex x="${x}" y="${y}" z="${z}"/>`).join("")}</vertices><triangles>${mesh.triangles.map(([a, b, c]) => `<triangle v1="${a}" v2="${b}" v3="${c}"/>`).join("")}</triangles></mesh>`;
  const at = (x: number, y: number) => `transform="1 0 0 0 1 0 0 0 1 ${x} ${y} 0"`;
  zip(path, new Map([
    ["[Content_Types].xml", `${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="${types}.openxmlformats-package.relationships+xml"/><Override PartName="/3D/3dmodel.model" ContentType="${types}.ms-package.3dmanufacturing-3dmodel+xml"/></Types>`],
    ["_rels/.rels", `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="3D/3dmodel.model" Id="r" Type="${model}/2013/01/3dmodel"/></Relationships>`],
    ["3D/3dmodel.model", `${xml}<!-- no unit means millimeters --><model xmlns="${model}/core/2015/02"><resources><object id="3" type="model">${body}</object><object id="5" name='left &amp; "right"' type="model">${body}</object>` +
      `<object id="7" type="model"><components><component objectid="3" ${at(0, 0)}/><component objectid="5" ${at(0, 60)}/></components></object><object id="9" name="outer" type="model"><components><component objectid="7" ${at(5, 0)}/></components></object></resources>` +
      `<build><item objectid="3" ${at(40, 60)}/><item objectid="5" ${at(120, 60)}/><item objectid="9" ${at(190, 60)}/></build></model>`],
  ]));
  return path;
}

/** Notes about entries that break the standard. A file that cannot be read has none, since the checks tell why */
function typeless(path: string): string[] {
  try {
    return readGiven(path).untyped.map((entry) => `${entry} has no content type, which the standard asks for. OrcaSlicer does not mind`);
  } catch {
    return [];
  }
}

const given = process.argv.slice(2);
if (given.length) {
  for (const path of given) {
    const name = basename(path);
    const opened = open(path);
    // the check that waits for it tells why it failed, unless that stops earlier
    opened.catch(() => {});
    const slivers: string[] = [];
    // both slice the file, so they run at the same time
    await Promise.all([
      check(`${name}: every part has its name, size, place and filament, and slices`, async () => {
        const { project } = await opened;
        return [...partProblems(readParts(path), project), ...settingProblems(askedFor(path, project), project)];
      }),
      check(`${name}: every body is printed in its filament, with "Classic" walls`, async () => {
        const { problems, notes } = await slotFindings(path);
        slivers.push(...notes);
        return problems;
      }),
    ]);
    const [notes, plates] = await opened.then((sliced) => [advice(sliced), plateLines(sliced.plates)], () => [[], []]);
    for (const plate of plates) console.log(`     ${name}: ${plate}`);
    for (const note of [...notes, ...slivers, ...typeless(path)]) console.log(`note ${name}: ${note}`);
  }
} else {
  const plain = open(write("plain", sample));
  await Promise.all([
    check("portable file: names, sizes and places of three parts are kept", async () => partProblems(sampleParts, (await plain).project)),
    check("portable file with two plates: opens on both", async () => {
      const parts = [sample[0], { ...sample[2], transform: move(70 + pitch[0], 128, 0) }];
      const { project } = await open(write("plates", parts, twoPlates));
      return [...partProblems([sampleParts[0], { ...sampleParts[2], low: [55 + pitch[0], 118, 0], high: [85 + pitch[0], 138, 10] }], project),
        ...project.items.filter(({ plate }, i) => plate !== i + 1).map(({ name, plate }) => `${name} is on plate ${plate}`)];
    }),
    check("portable file with filaments: every part and body has its own", async () => partProblems(coloredParts, (await open(colored(3))).project)),
    check("bad input: a body in the wrong filament is refused", async () =>
      refused(partProblems(coloredParts, (await open(colored(2))).project), "badge, mark has filament 2, expected 3")),
    // the least widths of `cad.Nozzle.standard`, which the check `body-width` in kit/ uses
    check("two filaments: a bar of 0.5 mm in the top and one of 0.55 mm on the bed print in theirs", async () =>
      [...await slotProblems(inlaid(0.5, false)), ...await slotProblems(inlaid(0.55, true))]),
    check("two filaments: thinner bars are left out, so that a groove stays", async () => [
      ...refused(await slotProblems(inlaid(0.4, false)), "sign, bar is left out by filament 2 in 3 of 3 layers, first at z = 1.6"),
      ...refused(await slotProblems(inlaid(0.5, true)), "sign, bar is left out by filament 2 in 1 of 3 layers, first at z = 0.2")]),
    check("one filament: a thin rib above everything else is left out", async () => {
      const path = write("rib", [{ name: "comb", transform: move(128, 128, 0), bodies: [{ name: "plate", mesh: block(20, 40, 1.4) }, { name: "rib", mesh: raised(block(0.3, 30, 0.6), 1.4) }] }]);
      return refused(await slotProblems(path), "comb, rib is left out by filament 1 in 3 of 3 layers, first at z = 1.6");
    }),
    check("supports: parts are whole with and without them, and only the one without is told that it needs them", async () => {
      const path = supported(), [notes, problems] = await Promise.all([open(path).then(advice), slotProblems(path)]);
      const [need, added, ...more] = notes;
      return [...problems, .../^loose needs supports \(in the model: supports: \.Some\(\.Everywhere\)\), or has to lie another way: OrcaSlicer finds .+, which would print in the air$/.test(need) && /^OrcaSlicer adds \d+ mm³ of supports$/.test(added) && !more.length
        ? [] : [`expected that loose needs supports and that some are added, got ${JSON.stringify(notes)}`]];
    }),
    check("supports: a rib that is too thin is still found on a part that has them", async () =>
      refused(await slotProblems(supported(true)), "held, rib is left out by filament 1 in 3 of 3 layers, first at z = 31.2")),
    check("supports: thin sheets are whole over supports, on a raft and on the bed", async () => {
      const sheet = (name: string, y: number, high: number, low = 0): Item => ({ name, mesh: raised(block(20, 10, high), low), transform: move(128, y, 0) });
      const held = (raft: number) => `<metadata key="enable_support" value="1"/><metadata key="raft_layers" value="${raft}"/>`;
      const path = write("sheets", [
        { name: "table", transform: move(60, 128, 0), bodies: [{ name: "foot", mesh: block(4, 4, 2) }, { name: "top", mesh: raised(block(24, 12, 0.2), 2) }] },
        sheet("raft", 80, 1), sheet("bed", 170, 0.1),
      ], { files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config>${
        [["table", held(0)], ["raft", held(3)], ["bed", ""]].map(([name, settings], i) => `<object id="${i + 1}"><metadata key="name" value="${name}"/>${settings}</object>`).join("")}</config>` } });
      return slotProblems(path);
    }),
    check("objects: a part in a frame of the same name is told apart, with layers, a raft and ironing of its own", async () => {
      const beams = [[0, 1], [0, -1], [1, 0], [-1, 0]].map(([x, y], i) => ({ name: `beam ${i}`, mesh: raised(x ? block(5, 50, 2) : block(60, 5, 2), 0, 27.5 * x, 27.5 * y) }));
      const settings = [{ raft_layers: 3 }, { layer_height: 0.12, ironing_type: "top" }].map((own, i) => `<object id="${i + 1}"><metadata key="name" value="clip"/>${Object.entries(own).map(([key, value]) => `<metadata key="${key}" value="${value}"/>`).join("")}</object>`);
      const path = write("frame", [{ name: "clip", bodies: beams, transform: move(128, 128, 0) }, { name: "clip", mesh: block(15, 15, 2.4), transform: move(128, 128, 0) }],
        { files: { "Metadata/model_settings.config": `<?xml version="1.0" encoding="UTF-8"?>\n<config>${settings.join("")}</config>` } });
      const [notes, problems] = await Promise.all([open(path).then(advice), slotProblems(path)]);
      return [...problems, .../^OrcaSlicer adds \d+ mm³ of rafts$/.test(notes.join()) ? [] : [`expected only a raft, got ${JSON.stringify(notes)}`]];
    }),
    check("supports and brim: every object gets what it asks for, and the one that says nothing follows the process", async () =>
      [...await helpers({ enable_support: "0" }), ...await helpers({ enable_support: "1", brim_type: "outer_only", brim_width: "2" })]),
    check("supports and brim: a process with painted supports only adds none by itself", async () =>
      refused((await helpers({ enable_support: "0", support_type: "tree(manual)" })).slice(0, 1), "everywhere got brim around it, expected supports and brim")),
    check("paint: a cube in slot 1 with faces in slot 2 prints in both", async () => {
      const path = write("painted", [{ ...sample[1], transform: move(128, 128, 0) }]), files = readZip(path), model = "3D/3dmodel.model";
      // a brush with the code 8 is slot 2
      files.set(model, Buffer.from(files.get(model)!.toString("utf8").replaceAll("<triangle ", '<triangle paint_color="8" ')));
      zip(path, files);
      return slotProblems(path);
    }),
    check("a file of another program: objects without a name, inside each other, or with marks in the name are read", async () => {
      const path = foreign(), at = (x: number, y: number): Pick<Box, "low" | "high"> => ({ low: [x - 10, y - 10, 0], high: [x + 10, y + 10, 5] });
      const parts: Box[] = [{ ...at(40, 60) }, { name: 'left & "right"', ...at(120, 60) }, { name: "outer", low: [185, 50, 0], high: [205, 130, 5], bodies: [at(195, 60), at(195, 120)] }];
      const [{ project }, problems] = await Promise.all([open(path), slotProblems(path)]);
      return [...problems, ...partProblems(parts, project), ...partProblems(readParts(path), project), ...typeless(path),
        ...refused(partProblems([{ ...parts[0], high: [50, 70, 6] }, ...parts.slice(1)], project), "object 1 is 20 x 20 x 5 mm, expected 20 x 20 x 6 mm")];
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
