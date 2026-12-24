// draws meshes as PNG files, for a judge who cannot open a model
import { writeFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";
import type { Triangles } from "../ladder/mesh.ts";
import { cross, dot, sub, unit, type Vec } from "../ladder/vec.ts";

/** A mesh with a color. `within` cuts off what is too large to show, such as a desk */
export type Shown = { mesh: Triangles; color: Vec; within?: { low: Vec; high: Vec } };

const SIZE = 900, MARGIN = 0.06;

/** Draws meshes as seen from a direction, without perspective */
export function draw(path: string, shown: Shown[], from: Vec): void {
  const back = unit(from), right = unit(cross([0, 0, 1], back)), up = cross(back, right), light = unit([back[0] + 0.5 * right[0] + 0.8 * up[0], back[1] + 0.5 * right[1] + 0.8 * up[1], back[2] + 0.5 * right[2] + 0.8 * up[2]]);
  const box = [Infinity, Infinity, -Infinity, -Infinity];
  const grow = (p: Vec) => { const x = dot(p, right), y = dot(p, up); box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y); };
  for (const { mesh, within } of shown) {
    if (within) { for (let k = 0; k < 8; k++) grow([0, 1, 2].map((a) => (k >> a & 1 ? within.high[a] : within.low[a])) as Vec); continue; }
    for (let i = 0; i < mesh.length; i += 3) grow([mesh[i], mesh[i + 1], mesh[i + 2]]);
  }
  const wide = Math.max(box[2] - box[0], box[3] - box[1]) * (1 + 2 * MARGIN), scale = SIZE / wide, left = (box[0] + box[2]) / 2 - wide / 2, top = (box[1] + box[3]) / 2 + wide / 2;
  const depth = new Float64Array(SIZE * SIZE).fill(-Infinity), face = new Int32Array(SIZE * SIZE).fill(-1), pixels = Buffer.alloc(SIZE * SIZE * 3, 255);
  for (const { mesh, color, within } of shown) for (let i = 0; i < mesh.length; i += 9) {
    const p = [0, 3, 6].map((j): Vec => [mesh[i + j], mesh[i + j + 1], mesh[i + j + 2]]), normal = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    if (Math.hypot(...normal) < 1e-12) continue;
    const [a, b, c] = p.map((q) => [(dot(q, right) - left) * scale, (top - dot(q, up)) * scale, dot(q, back)]);
    const area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if (Math.abs(area) < 1e-9) continue;
    const shade = 0.35 + 0.65 * Math.max(0, dot(unit(normal), light)), id = Math.round(unit(normal)[0] * 9) * 400 + Math.round(unit(normal)[1] * 9) * 20 + Math.round(unit(normal)[2] * 9);
    for (let y = Math.max(0, Math.floor(Math.min(a[1], b[1], c[1]))); y <= Math.min(SIZE - 1, Math.max(a[1], b[1], c[1])); y++) for (let x = Math.max(0, Math.floor(Math.min(a[0], b[0], c[0]))); x <= Math.min(SIZE - 1, Math.max(a[0], b[0], c[0])); x++) {
      const [px, py] = [x + 0.5, y + 0.5], v = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area, w = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
      if (v < 0 || w < 0 || v + w > 1) continue;
      const z = a[2] + v * (b[2] - a[2]) + w * (c[2] - a[2]), at = y * SIZE + x;
      if (z <= depth[at]) continue;
      if (within && [0, 1, 2].some((k) => { const q = p[0][k] + v * (p[1][k] - p[0][k]) + w * (p[2][k] - p[0][k]); return q < within.low[k] || q > within.high[k]; })) continue;
      depth[at] = z; face[at] = id;
      for (let k = 0; k < 3; k++) pixels[at * 3 + k] = Math.round(color[k] * shade);
    }
  }
  // a dark line where the surface bends or something else begins makes edges readable
  const edge = 1.5 / scale + 0.3;
  for (let y = 1; y < SIZE; y++) for (let x = 1; x < SIZE; x++) {
    const at = y * SIZE + x;
    if ([at - 1, at - SIZE].some((o) => (face[at] < 0) !== (face[o] < 0) || (Math.abs(depth[at] - depth[o]) > edge * 3 && depth[at] > -Infinity && depth[o] > -Infinity) || (face[at] !== face[o] && Math.abs(pixels[at * 3] - pixels[o * 3]) > 25))) for (let k = 0; k < 3; k++) pixels[at * 3 + k] = Math.round(pixels[at * 3 + k] * 0.45);
  }
  writeFileSync(path, png(pixels));
}

function png(pixels: Buffer): Buffer {
  const rows = Buffer.alloc(SIZE * (SIZE * 3 + 1));
  for (let y = 0; y < SIZE; y++) pixels.copy(rows, y * (SIZE * 3 + 1) + 1, y * SIZE * 3, (y + 1) * SIZE * 3);
  const chunk = (name: string, data: Buffer) => { const body = Buffer.concat([Buffer.from(name), data]), out = Buffer.alloc(body.length + 8); out.writeUInt32BE(data.length, 0); body.copy(out, 4); out.writeUInt32BE(crc32(body), body.length + 4); return out; };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(SIZE, 0); head.writeUInt32BE(SIZE, 4); head[8] = 8; head[9] = 2;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", head), chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}
