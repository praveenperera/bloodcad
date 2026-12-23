// reads 3MF and STL files without any code from this library
import { readFileSync } from "node:fs";
import { inflateRawSync } from "node:zlib";

export type Point = [number, number, number];
export type Mesh = { points: Point[]; triangles: [number, number, number][] };
export type Material = { name: string; color: string };
/** Triangles that name a base material of their own, or carry the brush strokes of OrcaSlicer, by their number */
export type Faces = Map<number, { material?: Material; brush?: string }>;
/** An object, with the base material that it names */
export type ThreeMfObject = { name: string; material?: Material; mesh?: Mesh; faces: Faces; components: { id: string; transform: number[] }[] };
export type ThreeMf = {
  names: string[];
  parts: Map<string, string>;
  unit?: string;
  metadata: Map<string, string>;
  /** The base materials of each list, by its number */
  materials: Map<string, Material[]>;
  objects: Map<string, ThreeMfObject>;
  items: { id: string; transform: number[] }[];
};

/** Reads every entry of a ZIP archive, by the list at its end */
export const readZip = (path: string): Map<string, Buffer> => parseZip(readFileSync(path), path);
/** Reads every entry of a ZIP archive from memory. `path` is for messages */
export function parseZip(data: Buffer, path: string): Map<string, Buffer> {
  const end = data.lastIndexOf(Buffer.from([0x50, 0x4b, 5, 6]));
  if (end < 0) throw new Error(`${path} is not a ZIP archive`);
  const entries = new Map<string, Buffer>();
  let at = data.readUInt32LE(end + 16);
  for (let i = 0; i < data.readUInt16LE(end + 10); i++) {
    if (data.readUInt32LE(at) !== 0x02014b50) throw new Error(`${path} has a broken list of entries`);
    const [method, size, plain] = [data.readUInt16LE(at + 10), data.readUInt32LE(at + 20), data.readUInt32LE(at + 24)];
    const [nameLength, extra, comment] = [data.readUInt16LE(at + 28), data.readUInt16LE(at + 30), data.readUInt16LE(at + 32)];
    const name = data.toString("utf8", at + 46, at + 46 + nameLength);
    const local = data.readUInt32LE(at + 42);
    const start = local + 30 + data.readUInt16LE(local + 26) + data.readUInt16LE(local + 28);
    const raw = data.subarray(start, start + size);
    const bytes = method === 0 ? raw : inflateRawSync(raw);
    if (bytes.length !== plain || entries.has(name)) throw new Error(`${path}: ${name} is broken or there twice`);
    entries.set(name, bytes);
    at += 46 + nameLength + extra + comment;
  }
  return entries;
}

type Tag = { name: string; attributes: Record<string, string>; close: boolean; open: boolean; text: string };
/** Splits the XML that this library writes, and fails for tags that do not nest */
export function tags(xml: string): Tag[] {
  const found: Tag[] = [];
  const stack: string[] = [];
  const body = xml.replace(/^<\?xml version="1.0" encoding="UTF-8"\?>\s*/, "");
  let last = 0;
  for (const match of body.matchAll(/<(\/?)([\w:]+)((?:\s+[\w:]+="[^"<]*")*)\s*(\/?)>([^<]*)/g)) {
    if (match.index !== last) throw new Error(`XML is broken near ${body.slice(last, last + 40)}`);
    last = match.index + match[0].length;
    const [, close, name, list, single, text] = match;
    if (close && stack.pop() !== name) throw new Error(`</${name}> closes nothing`);
    if (!close && !single) stack.push(name);
    const attributes = Object.fromEntries([...list.matchAll(/([\w:]+)="([^"]*)"/g)].map((a) => [a[1], a[2]]));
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
  const values = text === undefined ? still : text.split(" ").map(number);
  if (values.length !== 12) throw new Error("a transform needs 12 numbers");
  return values;
};

/** Reads a 3MF file. Positions are rounded to single precision, as in slicers */
export const read3mf = (path: string): ThreeMf => parse3mf(readFileSync(path), path);
/** Reads a 3MF file from memory. `path` is for messages */
export function parse3mf(data: Buffer, path: string): ThreeMf {
  const entries = parseZip(data, path);
  const text = new Map([...entries].map(([name, bytes]) => [name, bytes.toString("utf8")]));
  const relation = tags(text.get("_rels/.rels") ?? "").find((t) => t.attributes.Type === "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel");
  const model = text.get(relation?.attributes.Target?.slice(1) ?? "");
  if (!model) throw new Error(`${path} has no model`);
  const types = tags(text.get("[Content_Types].xml") ?? "").filter((t) => t.name === "Default" && t.open).map((t) => t.attributes.Extension);
  for (const name of entries.keys()) if (name !== "[Content_Types].xml" && !types.includes(name.split(".").pop()!)) throw new Error(`${name} has no content type`);
  const result: ThreeMf = { names: [...entries.keys()], parts: text, metadata: new Map(), materials: new Map(), objects: new Map(), items: [] };
  let object: ThreeMfObject | undefined, list: Material[] | undefined;
  for (const { name, attributes: a, open, text } of tags(model)) {
    if (!open) continue;
    if (name === "model") result.unit = a.unit;
    if (name === "metadata") result.metadata.set(a.name, text);
    if (name === "basematerials" || name === "object") {
      if (result.objects.has(a.id) || result.materials.has(a.id)) throw new Error(`number ${a.id} is there twice`);
    }
    if (name === "basematerials") result.materials.set(a.id, (list = []));
    if (name === "base") list!.push({ name: a.name, color: a.displaycolor });
    if (name === "object") {
      // the standard asks for a list that comes first
      const material = a.pid === undefined ? undefined : result.materials.get(a.pid)?.[number(a.pindex)];
      if (a.pid !== undefined && !material) throw new Error(`object ${a.id} has a material that does not exist`);
      result.objects.set(a.id, (object = { name: a.name, material, faces: new Map(), components: [] }));
    }
    if (name === "mesh") object!.mesh = { points: [], triangles: [] };
    if (name === "vertex") object!.mesh!.points.push([a.x, a.y, a.z].map((x) => Math.fround(number(x))) as Point);
    if (name === "triangle") {
      const material = a.pid === undefined ? undefined : result.materials.get(a.pid)?.[number(a.p1)];
      // the standard wants a material for the whole object too, for the triangles without one
      if (a.pid !== undefined && !(material && object!.material)) throw new Error(`a triangle names a material that does not exist, or its object has none`);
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
