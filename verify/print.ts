// checks 3MF files against the parts.json that they came from, with a reader of its own
// node print.ts PARTS_JSON FOLDER [PART=VOLUME... or PART.BODY=VOLUME...]
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { measure, placed, read3mf, readStl, type Mesh, type ThreeMf, type ThreeMfObject } from "./threemf.ts";

const [partsPath, folder, ...known] = process.argv.slice(2);
if (!partsPath || !folder) throw new Error("usage: node print.ts PARTS_JSON FOLDER [PART=VOLUME...]");
type Material = { slot: number; name?: string; color?: string };
type Faces = { material: Material; first: number; count: number };
type Body = { id: string; mesh: string; sha256: string; assembled_mesh?: string; material?: Material; faces?: Faces[] };
type Part = { id: string; mesh?: string; sha256?: string; assembled_mesh?: string; material?: Material; faces?: Faces[]; bodies?: Body[]; supports?: string; brim?: string; brim_mm?: number; print_transform: number[]; assembly_transform: number[] };
const source: { model?: string; bed_mm: { width: number; depth: number }; parts: Part[]; plates: { number: number; name: string; parts: string[] }[] } = JSON.parse(readFileSync(partsPath, "utf8"));
const middle = [source.bed_mm.width / 2, source.bed_mm.depth / 2, 0];

let failed = false;
const check = (good: boolean, what: string) => { console.log(`${good ? "ok  " : "FAIL"} ${what}`); failed ||= !good; };
const same = (a: number[], b: number[], by: number) => a.length === b.length && a.every((x, i) => Math.abs(x - b[i]) <= by);
const show = (box: number[]) => box.map((x) => +x.toFixed(3)).join(" ");

type Known = Body & { key: string; stl: Mesh };
/** Every body of a part, with the triangles of its STL file */
const bodies = new Map(source.parts.map((part): [string, Known[]] => {
  const list = part.bodies ?? [{ id: part.id, mesh: part.mesh!, sha256: part.sha256!, assembled_mesh: part.assembled_mesh, material: part.material, faces: part.faces }];
  return [part.id, list.map((body) => {
    const path = join(dirname(partsPath), body.mesh);
    check(createHash("sha256").update(readFileSync(path)).digest("hex") === body.sha256, `${body.mesh} has the stated hash`);
    const stl = readStl(path);
    // a list of another program may leave it out
    if (body.assembled_mesh) {
      const [got, want] = [readStl(join(dirname(partsPath), body.assembled_mesh)), placed(stl, part.assembly_transform)];
      const corners = (mesh: Mesh) => mesh.triangles.flatMap((t) => t.flatMap((i) => mesh.points[i]));
      // the file rounds to single precision, which is 0.0001 mm at 1 m from the origin
      check(same(corners(got), corners(want).map(Math.fround), 1e-4), `${body.assembled_mesh} is ${body.mesh} in its place in the finished object`);
    }
    return { ...body, key: list.length === 1 ? part.id : `${part.id}.${body.id}`, stl };
  })];
}));
const materials = [...bodies.values()].flat().flatMap(({ material, faces = [] }) => [...(material ? [material] : []), ...faces.map((f) => f.material)]);
const highest = Math.max(1, ...materials.map(({ slot }) => slot));
const part = (id: string) => source.parts.find((p) => p.id === id)!;
const volume = new Map(known.map((entry) => { const [id, value] = entry.split("="); return [id, Number(value)]; }));
const corners = (mesh: Mesh) => mesh.triangles.map((t) => t.map((i) => mesh.points[i].join()).join(" ")).join("\n");
const near = (a: number, b: number) => Math.abs(a / b - 1) < 1e-9;
/** The box around several boxes */
const around = (boxes: number[][]) => [0, 1, 2, 3, 4, 5].map((i) => (i < 3 ? Math.min : Math.max)(...boxes.map((b) => b[i])));
const extent = (points: Mesh["points"]) => [Math.min, Math.max].flatMap((pick) => [0, 1, 2].map((axis) => points.reduce((best, p) => pick(best, p[axis]), points[0][axis])));
const still = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const unescaped = (text: string) => text.replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&quot;", '"').replaceAll("&amp;", "&");

function checkFile(what: string, file: ThreeMf) {
  const all = [...file.parts.values()].join("");
  check(file.unit === "millimeter", `${what}: its unit is the millimeter`);
  check(file.metadata.get("Application") === "BloodCAD" && !/Bambu|Orca|Prusa|Slic3r/i.test(all.replaceAll(/<metadata name="orca_published\w*">/g, "")), `${what}: claims no other program`);
}
// what OrcaSlicer 2.5.4 writes on a triangle that the brush filled, for slots 1 to 32
const brushes = ["4", "8", ..."0123456789ABCDE".split("").map((x) => `${x}C`), ..."0123456789ABCDE".split("").map((x) => `${x}FC`)];
/** Compares one mesh of a file with the STL file and the colors that it came from */
function checkBody(what: string, { mesh, material, faces: marked }: ThreeMfObject, { key, stl, material: wanted, faces = [] }: Known, forOrca = false) {
  if (!mesh) return check(false, `${what}: ${key} has a mesh`);
  const [got, want] = [measure(mesh), measure(stl)];
  check(got.bad === 0 && mesh.triangles.length === stl.triangles.length, `${what}: ${key} has ${mesh.triangles.length} triangles, each edge joins two`);
  check(corners(mesh) === corners(stl) && near(got.volume, want.volume), `${what}: ${key} has every triangle of its STL file, ${got.volume.toFixed(4)} mm3 in ${show(got.box)}`);
  if (volume.has(key)) check(near(got.volume, volume.get(key)!), `${what}: ${key} has the exact volume ${volume.get(key)}`);
  const shows = (got: { name: string; color: string } | undefined, want?: Material) =>
    want?.color ? got?.color.toUpperCase() === want.color.toUpperCase() && unescaped(got.name) === (want.name ?? `slot ${want.slot}`) : !got;
  const inFaces = faces.flatMap(({ material, first, count }) => Array.from({ length: count }, (_, i) => [first + i, material] as const));
  if (faces.length || marked.size) check(marked.size === inFaces.length && inFaces.every(([t, want]) => shows(marked.get(t)?.material, want) && marked.get(t)?.brush === (forOrca ? brushes[want.slot - 1] : undefined)), `${what}: ${key} has ${marked.size} triangles in ${faces.map((f) => f.material.color).join(", ")}${forOrca ? ", also for OrcaSlicer" : ""}`);
  check(shows(material, wanted), `${what}: ${key} has ${material ? `the material ${material.name} in ${material.color}` : "no color"}`);
}
/** Requires the names and filaments in the list that OrcaSlicer reads, for the object and for its parts, by the numbers of their meshes. 0 is no filament */
function checkMarks(what: string, file: ThreeMf, id: string, wanted: [string, number][]) {
  const object = file.objects.get(id)!;
  const meshes = object.mesh ? [id] : object.components.map((c) => c.id);
  const text = file.parts.get("Metadata/model_settings.config") ?? "";
  const entry = text.split("<object ").find((o) => o.startsWith(`id="${id}">`)) ?? "";
  const got = entry.split("<part ").map((part, i) => [i === 0 || part.startsWith(`id="${meshes[i - 1]}" `) ? "" : "another mesh as ", ...["name", "extruder"].map((key) => [...part.matchAll(new RegExp(`key="${key}" value="([^"]*)"`, "g"))].map((m) => m[1]).join())]).map(([other, name, slot]) => [other + name, slot]);
  check(JSON.stringify(got) === JSON.stringify(wanted.map(([name, slot]) => [name, slot ? `${slot}` : ""])), `${what}: OrcaSlicer reads ${got.map(([name, slot]) => (slot ? `${name} in filament ${slot}` : name)).join(", ")}`);
}
const slot = ({ material }: Known) => material?.slot ?? 0;
/** The settings of OrcaSlicer for what a part asks for */
const settingsFor = ({ supports, brim, brim_mm }: Part): string[] => [
  ...(supports ? [`enable_support=${supports === "off" ? 0 : 1}`] : []),
  ...(supports && supports !== "off" ? [`support_on_build_plate_only=${supports === "from-bed" ? 1 : 0}`] : []),
  ...(brim ? [`brim_type=${{ auto: "auto_brim", width: "outer_only", off: "no_brim" }[brim]}`] : []),
  // the files have four decimals
  ...(brim === "width" ? [`brim_width=${+brim_mm!.toFixed(4)}`] : []),
];
/** Requires these settings on an object, no other one, and none on its bodies */
function checkSettings(what: string, file: ThreeMf, id: string, wanted: string[]) {
  const entry = (file.parts.get("Metadata/model_settings.config") ?? "").split("<object ").find((o) => o.startsWith(`id="${id}">`)) ?? "";
  const got = entry.split("</object>")[0].split("<part ").map((text) => [...text.matchAll(/key="([^"]*)" value="([^"]*)"/g)].filter(([, key]) => key !== "name" && key !== "extruder").map(([, key, value]) => `${key}=${value}`));
  check(got.length > 0 && got[0].join() === wanted.join() && got.slice(1).every((own) => own.length === 0), `${what}: ${file.objects.get(id)!.name} asks OrcaSlicer for ${got.flat().join(", ") || "no setting"}`);
}

/** Checks the parts of one plate, whose front left corner is at a place in the file */
function checkPlate(what: string, file: ThreeMf, items: ThreeMf["items"], parts: string[], corner: number[], forOrca = false) {
  check(items.map((item) => file.objects.get(item.id)!.name).join() === parts.join(), `${what}: holds ${parts.join(", ")} in this order`);
  for (const item of items) {
    const object = file.objects.get(item.id)!, { name, components } = object, made = bodies.get(name)!;
    // an object is the mesh itself, or stands for its bodies, which must not move against each other
    const found = object.mesh ? [object] : components.map((c) => file.objects.get(c.id)!);
    check(made.length === 1 ? !!object.mesh : found.map((b) => b.name).join() === made.map((b) => b.id).join() && components.every((c) => same(c.transform, still, 0)), `${what}: ${name} is made of ${made.map((b) => b.id).join(", ")}`);
    made.forEach((body, i) => found[i] && checkBody(what, found[i], body, forOrca));
    // OrcaSlicer puts the middle of all points of a body where it was before a reload
    if (made.length > 1) check(new Set(found.map((b) => extent(b.mesh!.points).join())).size === 1, `${what}: the bodies of ${name} have one middle, so a reload keeps them together`);
    const want = part(name).print_transform.map((x, i) => (i < 9 ? x : x + middle[i - 9] + corner[i - 9]));
    const box = around(found.map((b) => measure(placed(b.mesh!, item.transform)).box)).map((x, i) => x - corner[i % 3]);
    check(same(item.transform, want, 1e-9), `${what}: ${name} has its print transform, from the middle of the bed`);
    check(Math.abs(box[2]) < 1e-3 && box[0] >= -1e-3 && box[1] >= -1e-3 && box[3] <= 2 * middle[0] + 1e-3 && box[4] <= 2 * middle[1] + 1e-3, `${what}: ${name} lies on the bed in ${show(box)}`);
    checkSettings(what, file, item.id, settingsFor(part(name)));
    checkMarks(what, file, item.id, made.length === 1 ? [[name, slot(made[0])], [made[0].id, 0]] : [[name, 0], ...made.map((b): [string, number] => [b.id, slot(b)])]);
  }
}

const count = (parts: string[]) => parts.reduce((sum, id) => sum + (bodies.get(id)!.length === 1 ? 1 : bodies.get(id)!.length + 1), 0);
const all = `${source.model ?? "project"}.3mf`;
const project = read3mf(join(folder, all));
checkFile(all, project);
// OrcaSlicer counts the colors to see how many filaments the file needs, and does not use them
const marks: Record<string, string | undefined> = {
  orca_published: "1", orca_published_keys: "[]",
  orca_published_material_keys: highest > 1 ? `[{&quot;slot&quot;:${highest - 1}}]` : undefined,
  orca_published_config: ["wipe_tower_rotation_angle = 0", ...(highest > 1 ? [`filament_colour = ${Array(highest).fill("#FFFFFF").join(";")}`] : [])].join("\n"),
};
check(Object.entries(marks).every(([key, value]) => project.metadata.get(key) === value), `${all}: asks OrcaSlicer for its plates and ${highest > 1 ? `${highest} filaments` : "nothing else"}, and applies no setting`);
// the plates as OrcaSlicer reads them, with the numbers of their objects
const listed = (project.parts.get("Metadata/model_settings.config") ?? "").split("<plate>").slice(1).map((text) => {
  const values = (key: string) => [...text.matchAll(new RegExp(`key="${key}" value="([^"]*)"`, "g"))].map((m) => m[1]);
  return { number: values("plater_id").join(), name: values("plater_name").join(), objects: values("object_id") };
});
check(JSON.stringify(listed.map((p) => [p.number, unescaped(p.name)])) === JSON.stringify(source.plates.map((p) => [String(p.number), p.name])), `${all}: has the plates ${listed.map((p) => `${p.number} ${p.name}`).join(", ")}`);
check(project.items.length === source.parts.length && project.objects.size === count(source.parts.map((p) => p.id)), `${all}: has ${source.parts.length} separate objects`);
const columns = Math.ceil(Math.sqrt(source.plates.length));
for (const [i, plate] of source.plates.entries()) {
  const corner = [(i % columns) * 1.2 * source.bed_mm.width, -Math.floor(i / columns) * 1.2 * source.bed_mm.depth, 0];
  checkPlate(`${all}, plate ${plate.number}`, project, project.items.filter((item) => listed[i]?.objects.includes(item.id)), plate.parts, corner, true);
}

for (const plate of source.plates) {
  const what = `plate-${plate.number}.3mf`;
  const file = read3mf(join(folder, what));
  checkFile(what, file);
  check(![...file.metadata.keys()].some((name) => name.startsWith("orca")) && file.objects.size === count(plate.parts), `${what}: is plain 3MF with ${plate.parts.length} objects`);
  checkPlate(what, file, file.items, plate.parts, [0, 0, 0]);
}
check(!existsSync(join(folder, `plate-${source.plates.length + 1}.3mf`)), `there are ${source.plates.length} plates`);

const file = read3mf(join(folder, "assembly.3mf"));
checkFile("assembly.3mf", file);
const whole = file.objects.get(file.items[0].id)!;
const order = source.plates.flatMap((plate) => plate.parts.flatMap((id) => bodies.get(id)!.map((body) => ({ body, id, name: body.key }))));
const names = order.map(({ name }) => name);
check(file.items.length === 1 && whole.name === "assembly" && whole.components.map((c) => file.objects.get(c.id)!.name).join() === names.join(), `assembly.3mf: one object made of ${names.join(", ")}`);
check(whole.components.every((c, i) => same(c.transform, part(order[i].id).assembly_transform, 1e-9)), "assembly.3mf: each part has its assembly transform");
order.forEach(({ body }, i) => checkBody("assembly.3mf", file.objects.get(whole.components[i].id)!, body));
checkMarks("assembly.3mf", file, file.items[0].id, [["assembly", 0], ...order.map(({ name, body }): [string, number] => [name, slot(body)])]);
checkSettings("assembly.3mf", file, file.items[0].id, []);
const boxes = whole.components.map((c) => measure(placed(placed(file.objects.get(c.id)!.mesh!, c.transform), file.items[0].transform)).box);
const box = around(boxes);
check(Math.abs(box[2]) < 1e-3 && Math.abs(box[0] + box[3] - 2 * middle[0]) < 1e-3 && Math.abs(box[1] + box[4] - 2 * middle[1]) < 1e-3, `assembly.3mf: stands in the middle of the bed in ${show(box)}`);
process.exitCode = failed ? 1 : 0;
