// reads what a saved OrcaSlicer project holds: objects, parts, settings, paint and plates
import { apply, readZip, unescaped, type Point } from "../threemf.ts";
import { move } from "./write.ts";

/** Settings that the project changes for one object or part, by OrcaSlicer name */
export type Settings = Record<string, string>;
export type Part = {
  name: string; kind: string; settings: Settings;
  /** Number of its filament, from 1. 0 follows the object */
  filament: number;
  /** Corners of the box around the part on the bed of its own plate */
  low: Point; high: Point;
  /** Number of painted triangles by kind of paint. A partly painted triangle counts whole */
  paint: Record<string, number>;
  /** The brush strokes of each filament with the lowest and highest corner of the triangles that have them */
  strokes: Map<string, { low: Point; high: Point }>;
};
export type Item = { name: string; plate: number; settings: Settings; filament: number; parts: Part[] };
/** `settings` are those of everything that has none of its own */
export type Project = { items: Item[]; plates: number; settings: Settings };

// names that the file uses for bookkeeping, which are not print settings
const bookkeeping = /^(name|matrix|source_.*|extruder|thumbnail.*)$/;

const attributes = (tag: string): Record<string, string> =>
  Object.fromEntries([...tag.matchAll(/([\w:]+)="([^"]*)"/g)].map(([, key, value]) => [key, unescaped(value)]));
const metadata = (xml: string): Settings =>
  Object.fromEntries([...xml.matchAll(/<metadata [^>]*>/g)].map(([tag]) => attributes(tag)).map((a) => [a.key, a.value]));
const settingsOnly = (all: Settings): Settings => Object.fromEntries(Object.entries(all).filter(([key]) => !bookkeeping.test(key)));
/** The filament of every object by its number, and of its parts in their order. 0 is none */
export function filaments(config: string): Map<string, { object: number; parts: number[] }> {
  const number = (xml: string) => Number(metadata(xml).extruder ?? 0);
  return new Map([...config.matchAll(/<object id="(\d+)"[^>]*>([\s\S]*?)<\/object>/g)].map(([, id, body]) => {
    const [own, ...parts] = body.split("<part ");
    return [id, { object: number(own), parts: parts.map(number) }];
  }));
}
/** The print settings of every object by its number */
export const objectSettings = (config: string): Map<string, Settings> =>
  new Map([...config.matchAll(/<object id="(\d+)"[^>]*>([\s\S]*?)<\/object>/g)].map(([, id, body]) => [id, settingsOnly(metadata(body.split("<part ")[0]))]));
const identity = move(0, 0, 0);

/** Corners, the kind of every painted triangle, and the corners of those in each filament */
type Mesh = { points: Point[]; painted: string[]; strokes: Map<string, Point[]> };

function meshes(xml: string): Map<string, Mesh> {
  return new Map([...xml.matchAll(/<object ([^>]*)>([\s\S]*?)<\/object>/g)].map(([, head, body]) => {
    const points = [...body.matchAll(/<vertex ([^>]*)>/g)].map(([, tag]) => { const a = attributes(tag); return [+a.x, +a.y, +a.z] as Point; });
    // points without a triangle have no place in the print
    const used = new Set([...body.matchAll(/<triangle ([^>]*)>/g)].flatMap(([, tag]) => { const a = attributes(tag); return [+a.v1, +a.v2, +a.v3]; }));
    const painted = [...body.matchAll(/<triangle [^>]*>/g)].flatMap(([tag]) => Object.keys(attributes(tag)).filter((key) => key.startsWith("paint_")));
    const strokes = new Map<string, Point[]>();
    for (const [, tag] of body.matchAll(/<triangle ([^>]*)>/g)) {
      const a = attributes(tag);
      if (a.paint_color) strokes.set(a.paint_color, [...(strokes.get(a.paint_color) ?? []), ...[a.v1, a.v2, a.v3].map((v) => points[+v])]);
    }
    return [attributes(head).id, { points: points.filter((_, i) => used.has(i)), painted, strokes }];
  }));
}

/** The lowest and highest corner of the box around some points */
export function bounds(points: readonly Point[]): { low: Point; high: Point } {
  const low: Point = [Infinity, Infinity, Infinity], high: Point = [-Infinity, -Infinity, -Infinity];
  for (const p of points) p.forEach((x, axis) => { low[axis] = Math.min(low[axis], x); high[axis] = Math.max(high[axis], x); });
  return { low, high };
}

/** Reads a project that OrcaSlicer saved. The plate size gives the distance between plates */
export function readProject(path: string): Project {
  const files = readZip(path), text = (name: string) => {
    const file = files.get(name);
    if (!file) throw new Error(`${path} has no ${name}, so it is not a saved project`);
    return file.toString("utf8");
  };
  const model = text("3D/3dmodel.model"), config = text("Metadata/model_settings.config");
  const settings = JSON.parse(text("Metadata/project_settings.config")), area: string[] = settings.printable_area;
  const [width, depth] = [0, 1].map((axis) => Math.max(...area.map((corner) => +corner.split("x")[axis])));
  const loaded = new Map<string, Map<string, Mesh>>();
  const mesh = (file: string, id: string): Mesh => {
    if (!loaded.has(file)) loaded.set(file, meshes(text(file)));
    const found = loaded.get(file)!.get(id);
    if (!found) throw new Error(`${path}: ${file} has no mesh ${id}`);
    return found;
  };
  const plates = [...config.matchAll(/<plate>([\s\S]*?)<\/plate>/g)].map(([, body]) =>
    [...body.matchAll(/<model_instance>([\s\S]*?)<\/model_instance>/g)].map(([, instance]) => metadata(instance).object_id));
  const columns = Math.ceil(Math.sqrt(plates.length));
  const components = new Map([...model.matchAll(/<object ([^>]*)>([\s\S]*?)<\/object>/g)].map(([, head, body]) =>
    [attributes(head).id, [...body.matchAll(/<component ([^>]*)>/g)].map(([, tag]) => attributes(tag))]));
  const described = new Map([...config.matchAll(/<object id="(\d+)"[^>]*>([\s\S]*?)<\/object>/g)].map(([, id, body]) => [id, body]));
  const items = [...model.matchAll(/<item ([^>]*)>/g)].map(([, tag]) => attributes(tag)).map((item): Item => {
    const id = item.objectid, body = described.get(id);
    if (!body) throw new Error(`${path} has no settings for object ${id}`);
    const plate = plates.findIndex((ids) => ids.includes(id)) + 1, own = metadata(body.split("<part ")[0]);
    const shift: Point = plate === 0 ? [0, 0, 0] : [((plate - 1) % columns) * width * 1.2, -Math.floor((plate - 1) / columns) * depth * 1.2, 0];
    const transform = item.transform.split(" ").map(Number);
    const parts = [...body.matchAll(/<part ([^>]*)>([\s\S]*?)<\/part>/g)].map(([, head, inner]): Part => {
      const { id: partId, subtype } = attributes(head), all = metadata(inner);
      const component = components.get(id)!.find((c) => c.objectid === partId)!;
      const local = component.transform?.split(" ").map(Number) ?? identity;
      const { points, painted, strokes } = mesh(component["p:path"].replace(/^\//, ""), partId);
      const place = (p: Point) => apply(transform, apply(local, p)).map((x, axis) => x - shift[axis]) as unknown as Point;
      const paint: Record<string, number> = {};
      for (const kind of painted) paint[kind] = (paint[kind] ?? 0) + 1;
      return { name: all.name, kind: subtype, settings: settingsOnly(all), filament: Number(all.extruder ?? 0), ...bounds(points.map(place)), paint, strokes: new Map([...strokes].map(([brush, list]) => [brush, bounds(list.map(place))])) };
    });
    return { name: own.name, plate, settings: settingsOnly(own), filament: Number(own.extruder ?? 0), parts };
  });
  return { items, plates: plates.length, settings };
}
