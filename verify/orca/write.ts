// writes small 3MF files for the check, without any code from this library
import { writeFileSync } from "node:fs";
import { crc32, deflateRawSync } from "node:zlib";
import type { Mesh, Point } from "../threemf.ts";

/** One object on the bed. An object with bodies has no mesh of its own */
export type Item = { name: string; transform: number[] } & ({ mesh: Mesh } | { bodies: { name: string; mesh: Mesh }[] });

export const move = (x: number, y: number, z: number) => [1, 0, 0, 0, 1, 0, 0, 0, 1, x, y, z];

/** Packs files into a ZIP archive without dates, so equal input gives equal bytes */
export function zip(path: string, files: Map<string, Buffer | string>): void {
  const bodies: Buffer[] = [], list: Buffer[] = [];
  let at = 0;
  for (const [name, text] of files) {
    const content = Buffer.from(text as string), packed = deflateRawSync(content), label = Buffer.from(name);
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0);
    head.writeUInt16LE(20, 4);
    head.writeUInt16LE(8, 8);
    head.writeUInt16LE(0x21, 12);
    head.writeUInt32LE(crc32(content), 14);
    head.writeUInt32LE(packed.length, 18);
    head.writeUInt32LE(content.length, 22);
    head.writeUInt16LE(label.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(20, 4);
    head.copy(entry, 6, 4, 30);
    entry.writeUInt32LE(at, 42);
    bodies.push(head, label, packed);
    list.push(entry, label);
    at += head.length + label.length + packed.length;
  }
  const directory = Buffer.concat(list), tail = Buffer.alloc(22);
  tail.writeUInt32LE(0x06054b50, 0);
  tail.writeUInt16LE(files.size, 8);
  tail.writeUInt16LE(files.size, 10);
  tail.writeUInt32LE(directory.length, 12);
  tail.writeUInt32LE(at, 16);
  writeFileSync(path, Buffer.concat([...bodies, directory, tail]));
}

/** Writes a portable 3MF file: core specification only, no slicer data. Extra files and metadata go in as they are */
// objects count from 1 in the order of the items, and the bodies come after all of them
export function writePortable(path: string, items: Item[], extra: { files?: Record<string, string>; metadata?: Record<string, string> } = {}): void {
  const object = (id: number, name: string, inside: string) => `<object id="${id}" type="model" name="${name}">${inside}</object>`;
  const shape = (mesh: Mesh) => `<mesh><vertices>${
    mesh.points.map(([x, y, z]) => `<vertex x="${x}" y="${y}" z="${z}"/>`).join("")}</vertices><triangles>${
    mesh.triangles.map(([a, b, c]) => `<triangle v1="${a}" v2="${b}" v3="${c}"/>`).join("")}</triangles></mesh>`;
  // a reader needs every object before the one that uses it
  const bodies: string[] = [];
  const whole = items.map((item, i) => object(i + 1, item.name, "mesh" in item ? shape(item.mesh) : `<components>${item.bodies.map(({ name, mesh }) => {
    bodies.push(object(items.length + bodies.length + 1, name, shape(mesh)));
    return `<component objectid="${items.length + bodies.length}"/>`;
  }).join("")}</components>`));
  const objects = [...bodies, ...whole];
  const build = items.map(({ transform }, i) => `<item objectid="${i + 1}" transform="${transform.join(" ")}"/>`);
  const metadata = Object.entries(extra.metadata ?? {}).map(([key, value]) => `<metadata name="${key}">${value}</metadata>`);
  const xml = '<?xml version="1.0" encoding="UTF-8"?>\n';
  zip(path, new Map([
    ["[Content_Types].xml", `${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/><Default Extension="config" ContentType="text/xml"/></Types>`],
    ["_rels/.rels", `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>`],
    ["3D/3dmodel.model", `${xml}<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">${metadata.join("")}<resources>${objects.join("")}</resources><build>${build.join("")}</build></model>`],
    ...Object.entries(extra.files ?? {}),
  ]));
}
