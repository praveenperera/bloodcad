// loads the voxel engine of brepjs and compares meshes that both libraries made on a grid
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { initVoxel } from "brepjs/quick";
import { exact, farthest, inspect, readStl, spread, type Triangle, type Vec } from "./mesh.ts";

// brepjs leaves this engine out of its npm packages, but keeps the compiled files next to its source
const RELEASE = "https://raw.githubusercontent.com/andymai/brepjs/brepjs-v20.32.3/packages/brepjs-voxel-wasm/pkg";
const FILES = {
  "index.js": "67d9f84e5d560033e7567172d8bc5933e66317923a768d48159211b856b258cd",
  "index_bg.wasm": "c514226a65151d057aa228a33054865ec0cbb623b03bf0a1594291e7015663cd",
} as const;
const FOLDER = new URL("../build/voxel-engine/", import.meta.url);

/** Reads a file of the engine, after a download the first time. A file with another content is never used */
async function engineFile(name: keyof typeof FILES): Promise<Buffer> {
  const place = new URL(name, FOLDER);
  const right = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex") === FILES[name];
  if (existsSync(place)) {
    const kept = readFileSync(place);
    if (right(kept)) return kept;
  }
  const answer = await fetch(`${RELEASE}/${name}`);
  if (!answer.ok) throw new Error(`could not download ${name} of the brepjs voxel engine: ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  if (!right(bytes)) throw new Error(`${name} of the brepjs voxel engine is not the expected file`);
  mkdirSync(FOLDER, { recursive: true });
  writeFileSync(place, bytes);
  return bytes;
}

let started: Promise<void> | undefined;
/** Starts the engine once, for all cases that need it */
export const startEngine = () => started ??= (async () => {
  const wasm = await engineFile("index_bg.wasm");
  // node only reads a file as a module next to a package that says so
  writeFileSync(new URL("package.json", FOLDER), '{ "type": "module" }\n');
  await engineFile("index.js");
  const engine = await import(pathToFileURL(new URL("index.js", FOLDER).pathname).href);
  await engine.default({ module_or_path: wasm });
  initVoxel(engine);
})();

type Mesh = { vertices: Float32Array; triangles: Uint32Array };
const cornersOf = ({ vertices, triangles }: Mesh): Triangle[] => {
  const corner = (i: number): Vec => [vertices[3 * i]!, vertices[3 * i + 1]!, vertices[3 * i + 2]!];
  return Array.from({ length: triangles.length / 3 }, (_, t) => [0, 1, 2].map((k) => corner(triangles[3 * t + k]!)) as Triangle);
};

/** How much two meshes of one shape may differ */
export type Room = {
  /** The most that a place may lie away from the other surface, in mm */
  surface: number;
  /** The shares by which volume and area may differ. Rounded edges cost more area than volume */
  volume: number;
  area: number;
};

/** Points for the distance in each direction. Meshes from a grid have many triangles, and each one is tried */
const SAMPLES = 150;

/** Another mesh of the same shape, and how close ours must come to it */
type Reference = { triangles: Triangle[]; what: string; room: Room };

/** Checks an STL file against other meshes of the same shape. Ours must be closed */
function compare(bytes: Buffer, references: Reference[]): string[] {
  const mine = readStl(bytes), got = inspect(mine), points = spread(mine, SAMPLES);
  const problems = (["open", "crowded", "turned", "flat"] as const).flatMap((fault) => got[fault] > 0 ? [`has ${got[fault]} ${fault}`] : []);
  for (const { triangles: theirs, what, room } of references) {
    const want = inspect(theirs);
    for (const fact of ["volume", "area"] as const) {
      if (!(Math.abs(got[fact] / want[fact] - 1) <= room[fact])) problems.push(`${fact} is ${got[fact]}, expected ${want[fact]} from ${what}`);
    }
    got.box.forEach((x, i) => {
      if (!(Math.abs(x - want.box[i]!) <= room.surface)) problems.push(`bound ${i} is ${x}, expected ${want.box[i]} from ${what}`);
    });
    // the voxel engine lets surfaces share edges where they come close, and such a mesh has no meaningful count
    if (want.open + want.crowded === 0) for (const fact of ["surfaces", "euler"] as const) {
      if (got[fact] !== want[fact]) problems.push(`${fact} is ${got[fact]}, expected ${want[fact]} from ${what}`);
    }
    const out = farthest(points, theirs), back = farthest(spread(theirs, SAMPLES), mine);
    if (!(out <= room.surface)) problems.push(`has a place ${out.toFixed(4)} mm away from ${what}`);
    if (!(back <= room.surface)) problems.push(`leaves out a place of ${what} by ${back.toFixed(4)} mm`);
  }
  return problems;
}

/**
 * Compares an STL file with a mesh that the voxel engine made and, if brepjs can build the shape without a grid, with that too.
 * BloodCAD and the engine both round edges, so the exact shape is the stricter test
 */
export const likeGrid = (make: () => Mesh, room: Room, shape?: { make: () => unknown; room: Room }) =>
  async (bytes: Buffer): Promise<string[]> => {
    await startEngine();
    const references = [{ triangles: cornersOf(make()), what: "the voxel engine", room }];
    if (shape) references.push({ triangles: (await exact(shape.make(), 0.1)).fine, what: "the exact shape", room: shape.room });
    return compare(bytes, references);
  };
