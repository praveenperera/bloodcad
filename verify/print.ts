// checks 3MF files against the parts.json that they came from, with a reader of its own
// node print.ts PARTS_JSON FOLDER [PART=VOLUME...]
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { measure, placed, read3mf, readStl, type Mesh, type ThreeMf } from "./threemf.ts";

const [partsPath, folder, ...known] = process.argv.slice(2);
if (!partsPath || !folder) throw new Error("usage: node print.ts PARTS_JSON FOLDER [PART=VOLUME...]");
type Part = { id: string; mesh: string; sha256: string; print_transform: number[]; assembly_transform: number[] };
const source: { model?: string; bed_mm: { width: number; depth: number }; parts: Part[]; plates: { number: number; name: string; parts: string[] }[] } = JSON.parse(readFileSync(partsPath, "utf8"));
const middle = [source.bed_mm.width / 2, source.bed_mm.depth / 2, 0];

let failed = false;
const check = (good: boolean, what: string) => { console.log(`${good ? "ok  " : "FAIL"} ${what}`); failed ||= !good; };
const same = (a: number[], b: number[], by: number) => a.length === b.length && a.every((x, i) => Math.abs(x - b[i]) <= by);
const show = (box: number[]) => box.map((x) => +x.toFixed(3)).join(" ");

const stl = new Map(source.parts.map((part) => {
  const path = join(dirname(partsPath), part.mesh);
  check(createHash("sha256").update(readFileSync(path)).digest("hex") === part.sha256, `${part.mesh} has the stated hash`);
  return [part.id, readStl(path)];
}));
const part = (id: string) => source.parts.find((p) => p.id === id)!;
const volume = new Map(known.map((entry) => { const [id, value] = entry.split("="); return [id, Number(value)]; }));
const corners = (mesh: Mesh) => mesh.triangles.map((t) => t.map((i) => mesh.points[i].join()).join(" ")).join("\n");
const near = (a: number, b: number) => Math.abs(a / b - 1) < 1e-9;

function checkMeshes(what: string, file: ThreeMf) {
  const all = [...file.parts.values()].join("");
  check(file.unit === "millimeter", `${what}: its unit is the millimeter`);
  check(file.metadata.get("Application") === "BloodCAD" && !/Bambu|Orca|Prusa|Slic3r/i.test(all.replaceAll(/<metadata name="orca_published\w*">/g, "")), `${what}: claims no other program`);
  for (const { name, mesh } of file.objects.values()) {
    if (!mesh) continue;
    const [got, want] = [measure(mesh), measure(stl.get(name)!)];
    check(got.bad === 0 && mesh.triangles.length === stl.get(name)!.triangles.length, `${what}: ${name} has ${mesh.triangles.length} triangles, each edge joins two`);
    check(corners(mesh) === corners(stl.get(name)!) && near(got.volume, want.volume), `${what}: ${name} has every triangle of its STL file, ${got.volume.toFixed(4)} mm3 in ${show(got.box)}`);
    if (volume.has(name)) check(near(got.volume, volume.get(name)!), `${what}: ${name} has the exact volume ${volume.get(name)}`);
  }
}
/** Requires the name in the list that OrcaSlicer reads, for the object and for its parts */
function checkNames(what: string, file: ThreeMf, id: string, parts: string[]) {
  const text = file.parts.get("Metadata/model_settings.config") ?? "";
  const entry = text.split("<object ").find((o) => o.startsWith(`id="${id}">`)) ?? "";
  const names = [...entry.matchAll(/<metadata key="name" value="([^"]*)"\/>/g)].map((m) => m[1]);
  check(names.join() === [file.objects.get(id)!.name, ...parts].join(), `${what}: the names for OrcaSlicer are ${names.join(", ")}`);
}

/** Checks the parts of one plate, whose front left corner is at a place in the file */
function checkPlate(what: string, file: ThreeMf, items: ThreeMf["items"], parts: string[], corner: number[]) {
  check(items.map((item) => file.objects.get(item.id)!.name).join() === parts.join(), `${what}: holds ${parts.join(", ")} in this order`);
  for (const item of items) {
    const { name, mesh } = file.objects.get(item.id)!;
    const want = part(name).print_transform.map((x, i) => (i < 9 ? x : x + middle[i - 9] + corner[i - 9]));
    const box = measure(placed(mesh!, item.transform)).box.map((x, i) => x - corner[i % 3]);
    check(same(item.transform, want, 1e-9), `${what}: ${name} has its print transform, from the middle of the bed`);
    check(Math.abs(box[2]) < 1e-3 && box[0] >= -1e-3 && box[1] >= -1e-3 && box[3] <= 2 * middle[0] + 1e-3 && box[4] <= 2 * middle[1] + 1e-3, `${what}: ${name} lies on the bed in ${show(box)}`);
    checkNames(what, file, item.id, [name]);
  }
}

const all = `${source.model ?? "project"}.3mf`;
const project = read3mf(join(folder, all));
checkMeshes(all, project);
check(project.metadata.get("orca_published") === "1" && project.metadata.get("orca_published_keys") === "[]" && project.metadata.get("orca_published_config") === "wipe_tower_rotation_angle = 0", `${all}: asks OrcaSlicer for its plates and applies no setting`);
// the plates as OrcaSlicer reads them, with the numbers of their objects
const listed = (project.parts.get("Metadata/model_settings.config") ?? "").split("<plate>").slice(1).map((text) => {
  const values = (key: string) => [...text.matchAll(new RegExp(`key="${key}" value="([^"]*)"`, "g"))].map((m) => m[1]);
  return { number: values("plater_id").join(), name: values("plater_name").join(), objects: values("object_id") };
});
const unescaped = (text: string) => text.replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&quot;", '"').replaceAll("&amp;", "&");
check(JSON.stringify(listed.map((p) => [p.number, unescaped(p.name)])) === JSON.stringify(source.plates.map((p) => [String(p.number), p.name])), `${all}: has the plates ${listed.map((p) => `${p.number} ${p.name}`).join(", ")}`);
check(project.items.length === source.parts.length && project.objects.size === source.parts.length, `${all}: has ${source.parts.length} separate objects`);
const columns = Math.ceil(Math.sqrt(source.plates.length));
for (const [i, plate] of source.plates.entries()) {
  const corner = [(i % columns) * 1.2 * source.bed_mm.width, -Math.floor(i / columns) * 1.2 * source.bed_mm.depth, 0];
  checkPlate(`${all}, plate ${plate.number}`, project, project.items.filter((item) => listed[i]?.objects.includes(item.id)), plate.parts, corner);
}

for (const plate of source.plates) {
  const what = `plate-${plate.number}.3mf`;
  const file = read3mf(join(folder, what));
  checkMeshes(what, file);
  check(![...file.metadata.keys()].some((name) => name.startsWith("orca")) && file.objects.size === plate.parts.length, `${what}: is plain 3MF with ${plate.parts.length} objects`);
  checkPlate(what, file, file.items, plate.parts, [0, 0, 0]);
}
check(!existsSync(join(folder, `plate-${source.plates.length + 1}.3mf`)), `there are ${source.plates.length} plates`);

const file = read3mf(join(folder, "assembly.3mf"));
checkMeshes("assembly.3mf", file);
const whole = file.objects.get(file.items[0].id)!;
const order = source.plates.flatMap((plate) => plate.parts);
check(file.items.length === 1 && whole.name === "assembly" && whole.components.map((c) => file.objects.get(c.id)!.name).join() === order.join(), `assembly.3mf: one object made of ${order.join(", ")}`);
check(whole.components.every((c) => same(c.transform, part(file.objects.get(c.id)!.name).assembly_transform, 1e-9)), "assembly.3mf: each part has its assembly transform");
checkNames("assembly.3mf", file, file.items[0].id, order);
const boxes = whole.components.map((c) => measure(placed(placed(file.objects.get(c.id)!.mesh!, c.transform), file.items[0].transform)).box);
const box = [0, 1, 2, 3, 4, 5].map((i) => (i < 3 ? Math.min : Math.max)(...boxes.map((b) => b[i])));
check(Math.abs(box[2]) < 1e-3 && Math.abs(box[0] + box[3] - 2 * middle[0]) < 1e-3 && Math.abs(box[1] + box[4] - 2 * middle[1]) < 1e-3, `assembly.3mf: stands in the middle of the bed in ${show(box)}`);
process.exitCode = failed ? 1 : 0;
