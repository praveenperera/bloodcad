// reads 3MF and STL files without any code from this library
import { readFileSync } from "node:fs";
import { inflateRawSync } from "node:zlib";

export type Point = [number, number, number];
export type Mesh = { points: Point[]; triangles: [number, number, number][] };
export type Material = { name: string; color: string };
/** Triangles that name a base material of their own, or carry the brush strokes of OrcaSlicer, by their number */
export type Faces = Map<number, { material?: Material; brush?: string }>;
/** An object, with the base material that it names. The standard does not ask for a name */
export type ThreeMfObject = { name?: string; material?: Material; mesh?: Mesh; faces: Faces; components: { id: string; transform: number[] }[] };
export type ThreeMf = {
  names: string[];
  parts: Map<string, string>;
  unit?: string;
  metadata: Map<string, string>;
  /** The base materials of each list, by its number */
  materials: Map<string, Material[]>;
  objects: Map<string, ThreeMfObject>;
  items: { id: string; transform: number[] }[];
  /** Entries without a content type, which the standard forbids and OrcaSlicer does not mind */
  untyped: string[];
};

/** Reads every entry of a ZIP archive, by the list at its end */
export const readZip = (path: string): Map<string, Buffer> => parseZip(readFileSync(path), path);
/** Reads every entry of a ZIP archive from memory. `path` is for messages */
export function parseZip(data: Buffer, path: string): Map<string, Buffer> {
  const end = data.lastIndexOf(Buffer.from([0x50, 0x4b, 5, 6]));
  if (end < 0) throw new Error(`${path} is not a ZIP archive`);
  const entries = new Map<string, Buffer>();
  const long = (place: number) => Number(data.readBigUInt64LE(place));
  let [count, at] = [data.readUInt16LE(end + 10), data.readUInt32LE(end + 16)];
  // OpenSCAD writes ZIP64 also for small files. There the fields for 4 bytes are full of ones, and the numbers are elsewhere
  if (count === 0xffff || at === 0xffffffff) {
    const wide = end >= 20 && data.readUInt32LE(end - 20) === 0x07064b50 ? long(end - 12) : data.length;
    if (wide + 56 > end || data.readUInt32LE(wide) !== 0x06064b50) throw new Error(`${path} has a broken end`);
    [count, at] = [long(wide + 32), long(wide + 48)];
  }
  for (let i = 0; i < count; i++) {
    if (at + 46 > end) throw new Error(`${path} has a broken list of entries`);
    if (data.readUInt32LE(at) !== 0x02014b50) throw new Error(`${path} has a broken list of entries`);
    const method = data.readUInt16LE(at + 10);
    const [nameLength, extra, comment] = [data.readUInt16LE(at + 28), data.readUInt16LE(at + 30), data.readUInt16LE(at + 32)];
    const name = data.toString("utf8", at + 46, at + 46 + nameLength);
    // the extra field with the number 1 has those of the sizes and the place that did not fit, in this order
    let more = at + 46 + nameLength;
    while (more < at + 46 + nameLength + extra && data.readUInt16LE(more) !== 1) more += 4 + data.readUInt16LE(more + 2);
    more += 4;
    const [plain, size, local] = [24, 20, 42].map((field) => {
      const short = data.readUInt32LE(at + field);
      if (short !== 0xffffffff) return short;
      if (more + 8 > at + 46 + nameLength + extra) throw new Error(`${path}: ${name} has no size`);
      return long((more += 8) - 8);
    });
    if (local + 30 > end) throw new Error(`${path}: ${name} is not where the list says`);
    const start = local + 30 + data.readUInt16LE(local + 26) + data.readUInt16LE(local + 28);
    const raw = data.subarray(start, start + size);
    const bytes = method === 0 ? raw : inflateRawSync(raw);
    if (bytes.length !== plain || entries.has(name)) throw new Error(`${path}: ${name} is broken or there twice`);
    entries.set(name, bytes);
    at += 46 + nameLength + extra + comment;
  }
  return entries;
}

const marks: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };
/** Puts back the characters that XML writes as `&amp;` and the like */
export const unescaped = (text: string): string => text.replace(/&(?:(amp|lt|gt|quot|apos)|#(\d+)|#x([\da-f]+));/gi, (_, name, decimal, hex) =>
  name ? marks[name.toLowerCase()] : String.fromCodePoint(decimal ? Number(decimal) : parseInt(hex, 16)));

type Tag = { name: string; attributes: Record<string, string>; close: boolean; open: boolean; text: string };
/** Splits plain XML, as 3MF files have it, and fails for tags that do not nest */
export function tags(xml: string): Tag[] {
  const found: Tag[] = [];
  const stack: string[] = [];
  const body = xml.replace(/^\uFEFF?<\?xml version=(["'])1\.0\1(?:\s+encoding=(["'])utf-8\2)?(?:\s+standalone=(["'])(?:yes|no)\3)?\s*\?>\s*/i, "").replace(/<!--[\s\S]*?-->\s*/g, "");
  let last = 0;
  for (const match of body.matchAll(/<(\/?)([\w:]+)((?:\s+[\w:.-]+=(?:"[^"<]*"|'[^'<]*'))*)\s*(\/?)>([^<]*)/g)) {
    if (match.index !== last) throw new Error(`XML is broken near ${body.slice(last, last + 40)}`);
    last = match.index + match[0].length;
    const [, close, name, list, single, text] = match;
    if (close && stack.pop() !== name) throw new Error(`</${name}> closes nothing`);
    if (!close && !single) stack.push(name);
    const attributes = Object.fromEntries([...list.matchAll(/([\w:.-]+)=(?:"([^"]*)"|'([^']*)')/g)].map((a) => [a[1], unescaped(a[2] ?? a[3])]));
    found.push({ name, attributes, close: !!close, open: !close, text: text.trim() });
  }
  if (last !== body.length || stack.length) throw new Error("XML ends early");
  return found;
}

const number = (text: string) => {
  const value = Number(text);
  if (text === "" || !Number.isFinite(value)) throw new Error(`"${text}" is not a number`);
  return value;
};
const still = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const transform = (text?: string) => {
  const values = text === undefined ? still : text.trim().split(/\s+/).map(number);
  if (values.length !== 12) throw new Error("a transform needs 12 numbers");
  return values;
};

/** Takes the prefix from tags of the core namespace, which a file may choose. A name of another namespace keeps or gets one */
function coreName(model: Record<string, string>): (name: string) => string {
  const own = Object.keys(model).filter((key) => /^xmlns(:|$)/.test(key) && model[key] === "http://schemas.microsoft.com/3dmanufacturing/core/2015/02").map((key) => key.slice("xmlns:".length));
  // a file that names no namespace can only mean this one
  if (own.length === 0) return (name) => name;
  return (name) => {
    const [local, prefix = ""] = name.split(":").reverse();
    return own.includes(prefix) ? local : `${prefix}:${local}`;
  };
}

/** Extensions that a file may require, as they change no shape: materials, sets of triangles, and links to other models, which are refused where they are used */
const HARMLESS = ["http://schemas.microsoft.com/3dmanufacturing/material/2015/02", "http://schemas.microsoft.com/3dmanufacturing/trianglesets/2021/07", "http://schemas.microsoft.com/3dmanufacturing/production/2015/06"];
/** What extensions of 3MF add to the shape of an object */
const SHAPES = ["beamlattice", "booleanshape", "displacementmesh", "levelset"];
/**
 * Reads a 3MF file. Positions are rounded to single precision, as in slicers. Entries without a content type and colors that are not
 * base materials are refused unless `lenient`
 */
export const read3mf = (path: string, lenient = false): ThreeMf => parse3mf(readFileSync(path), path, lenient);
/** Reads a 3MF file from memory. `path` is for messages */
export function parse3mf(data: Buffer, path: string, lenient = false): ThreeMf {
  const entries = parseZip(data, path);
  const text = new Map([...entries].map(([name, bytes]) => [name, bytes.toString("utf8")]));
  const relation = tags(text.get("_rels/.rels") ?? "").find((t) => t.attributes.Type === "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel");
  const model = text.get(relation?.attributes.Target?.replace(/^\.?\//, "") ?? "");
  if (!model) throw new Error(`${path} has no model`);
  const listed = tags(text.get("[Content_Types].xml") ?? "").filter(({ open }) => open);
  const typed = (tag: string, key: string) => new Set(listed.filter(({ name }) => name === tag).map(({ attributes }) => (attributes[key] ?? "").toLowerCase()));
  const [endings, places] = [typed("Default", "Extension"), typed("Override", "PartName")];
  const untyped = [...entries.keys()].filter((name) => name !== "[Content_Types].xml" && !endings.has(name.split(".").pop()!.toLowerCase()) && !places.has(`/${name.toLowerCase()}`));
  if (untyped.length && !lenient) throw new Error(`${untyped[0]} has no content type`);
  const result: ThreeMf = { names: [...entries.keys()], parts: text, metadata: new Map(), materials: new Map(), objects: new Map(), items: [], untyped };
  let object: ThreeMfObject | undefined, list: Material[] | undefined;
  const all = tags(model), core = coreName(all[0]?.attributes ?? {});
  for (const { name: written, attributes: a, open, text } of all) {
    if (!open) continue;
    const name = core(written);
    // to pass over a shape would be to measure another model
    const shape = name.replace(/^.*:/, "");
    if (SHAPES.includes(shape)) throw new Error(`${path} has a ${shape}, which is not read`);
    if ((name === "component" || name === "item") && Object.keys(a).some((key) => /(^|:)path$/.test(key))) throw new Error(`${path} takes object ${a.objectid} from another model in the file, which is not read`);
    if (name === "model") {
      result.unit = a.unit;
      for (const prefix of (a.requiredextensions ?? "").split(/\s+/).filter(Boolean)) {
        const extension = a[`xmlns:${prefix}`] ?? prefix;
        if (!HARMLESS.includes(extension)) throw new Error(`${path} requires the extension ${extension}, which is not read`);
      }
    }
    if (name === "metadata") result.metadata.set(a.name, text);
    if (name === "basematerials" || name === "object") {
      if (result.objects.has(a.id) || result.materials.has(a.id)) throw new Error(`number ${a.id} is there twice`);
    }
    if (name === "basematerials") result.materials.set(a.id, (list = []));
    if (name === "base") list!.push({ name: a.name, color: a.displaycolor });
    if (name === "object") {
      // the standard asks for a list that comes first
      const material = a.pid === undefined ? undefined : result.materials.get(a.pid)?.[Number(a.pindex)];
      if (a.pid !== undefined && !material && !lenient) throw new Error(`object ${a.id} has a material that does not exist`);
      result.objects.set(a.id, (object = { name: a.name || undefined, material, faces: new Map(), components: [] }));
    }
    if (name === "mesh") object!.mesh = { points: [], triangles: [] };
    if (name === "vertex") object!.mesh!.points.push([a.x, a.y, a.z].map((x) => Math.fround(number(x))) as Point);
    if (name === "triangle") {
      const material = a.pid === undefined ? undefined : result.materials.get(a.pid)?.[Number(a.p1)];
      // the standard wants a material for the whole object too, for the triangles without one
      if (a.pid !== undefined && !(material && object!.material) && !lenient) throw new Error(`a triangle names a material that does not exist, or its object has none`);
      if (material || a.paint_color) object!.faces.set(object!.mesh!.triangles.length, { material, brush: a.paint_color });
      object!.mesh!.triangles.push([number(a.v1), number(a.v2), number(a.v3)]);
    }
    if (name === "component") object!.components.push({ id: a.objectid, transform: transform(a.transform) });
    if (name === "item") result.items.push({ id: a.objectid, transform: transform(a.transform) });
  }
  return result;
}

export function readStl(path: string): Mesh {
  const data = readFileSync(path);
  const count = data.readUInt32LE(80);
  if (data.length !== 84 + count * 50) throw new Error(`${path} has the wrong length`);
  const mesh: Mesh = { points: [], triangles: [] };
  for (let i = 0; i < count; i++) {
    for (let c = 0; c < 3; c++) mesh.points.push([0, 4, 8].map((axis) => data.readFloatLE(96 + i * 50 + c * 12 + axis)) as Point);
    mesh.triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
  }
  return mesh;
}

/** Applies the 12 numbers of a 3MF transform to a point */
export const apply = (t: number[], [x, y, z]: Point): Point => [0, 1, 2].map((i) => x * t[i] + y * t[3 + i] + z * t[6 + i] + t[9 + i]) as Point;
export const placed = (mesh: Mesh, transform: number[]): Mesh => ({ ...mesh, points: mesh.points.map((p) => apply(transform, p)) });

/** Volume, box, and edges that are not used exactly once in each direction */
export function measure({ points, triangles }: Mesh) {
  const low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
  const sides = new Set<string>();
  let volume = 0, twice = 0, flat = 0;
  for (const t of triangles) {
    const [a, b, c] = t.map((i) => { if (!points[i]) throw new Error(`point ${i} does not exist`); return points[i]; });
    for (const p of [a, b, c]) p.forEach((x, i) => { low[i] = Math.min(low[i], x); high[i] = Math.max(high[i], x); });
    if (new Set(t).size < 3) flat++;
    for (let i = 0; i < 3; i++) { const side = `${t[i]} ${t[(i + 1) % 3]}`; if (sides.has(side)) twice++; sides.add(side); }
    volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
  }
  const open = [...sides].filter((side) => !sides.has(side.split(" ").reverse().join(" "))).length;
  return { volume, box: [...low, ...high], bad: open + twice + flat };
}
