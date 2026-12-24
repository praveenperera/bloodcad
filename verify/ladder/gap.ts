// the smallest distance between two meshes
// most of the checker's time goes here, so it works on plain numbers instead of points
import { corner, type Tree, type Triangles } from "./mesh.ts";

/** The square of the distance between two straight edges, from (a) to (b) and from (c) to (d) */
function edgeToEdge(s: Triangles, a: number, b: number, t: Triangles, c: number, d: number): number {
  const ux = s[b] - s[a], uy = s[b + 1] - s[a + 1], uz = s[b + 2] - s[a + 2];
  const vx = t[d] - t[c], vy = t[d + 1] - t[c + 1], vz = t[d + 2] - t[c + 2];
  const rx = s[a] - t[c], ry = s[a + 1] - t[c + 1], rz = s[a + 2] - t[c + 2];
  const uu = ux * ux + uy * uy + uz * uz, vv = vx * vx + vy * vy + vz * vz, uv = ux * vx + uy * vy + uz * vz;
  const ur = ux * rx + uy * ry + uz * rz, vr = vx * rx + vy * ry + vz * rz, spread = uu * vv - uv * uv;
  let p = 0;
  if (spread > 1e-12 * uu * vv) { p = (uv * vr - ur * vv) / spread; p = p < 0 ? 0 : p > 1 ? 1 : p; }
  let q = (uv * p + vr) / vv;
  if (q < 0) { q = 0; p = -ur / uu; p = p < 0 ? 0 : p > 1 ? 1 : p; } else if (q > 1) { q = 1; p = (uv - ur) / uu; p = p < 0 ? 0 : p > 1 ? 1 : p; }
  const x = rx + ux * p - vx * q, y = ry + uy * p - vy * q, z = rz + uz * p - vz * q;
  return x * x + y * y + z * z;
}

/**
 * The square of the distance from the corners of one triangle straight to the inside of another, or 0 if an edge goes through it.
 * Distances to the edges are covered by `edgeToEdge`
 */
function cornersToFace(s: Triangles, i: number, t: Triangles, j: number): number {
  const ax = t[j], ay = t[j + 1], az = t[j + 2];
  const ex = t[j + 3] - ax, ey = t[j + 4] - ay, ez = t[j + 5] - az, fx = t[j + 6] - ax, fy = t[j + 7] - ay, fz = t[j + 8] - az;
  const nx = ey * fz - ez * fy, ny = ez * fx - ex * fz, nz = ex * fy - ey * fx, size = nx * nx + ny * ny + nz * nz;
  if (size === 0) return Infinity;
  const inside = (x: number, y: number, z: number) => {
    // how much of the way toward the second and third corner the point lies
    const u = (x * (fy * nz - fz * ny) + y * (fz * nx - fx * nz) + z * (fx * ny - fy * nx)) / size;
    const v = (x * (ny * ez - nz * ey) + y * (nz * ex - nx * ez) + z * (nx * ey - ny * ex)) / size;
    return u >= 0 && v >= 0 && u + v <= 1;
  };
  let best = Infinity;
  let px = s[i + 6] - ax, py = s[i + 7] - ay, pz = s[i + 8] - az, before = px * nx + py * ny + pz * nz;
  for (let k = 0; k < 9; k += 3) {
    const x = s[i + k] - ax, y = s[i + k + 1] - ay, z = s[i + k + 2] - az, height = x * nx + y * ny + z * nz;
    if ((before > 0 && height <= 0) || (before < 0 && height >= 0)) {
      const m = before / (before - height);
      if (inside(px + (x - px) * m, py + (y - py) * m, pz + (z - pz) * m)) return 0;
    }
    const square = (height * height) / size;
    if (square < best && inside(x, y, z)) best = square;
    px = x; py = y; pz = z; before = height;
  }
  return best;
}

/** The square of the distance between the boxes around two triangles */
function betweenHulls(s: Triangles, i: number, t: Triangles, j: number): number {
  let sum = 0;
  for (let k = 0; k < 3; k++) {
    const a = s[i + k], b = s[i + 3 + k], c = s[i + 6 + k], d = t[j + k], e = t[j + 3 + k], f = t[j + 6 + k];
    const x = Math.max(Math.min(a, b, c) - Math.max(d, e, f), Math.min(d, e, f) - Math.max(a, b, c));
    if (x > 0) sum += x * x;
  }
  return sum;
}

/** The square of the distance that a triangle surely keeps from another one, as it lies on one side of its plane. 0 if it does not */
function besidePlane(s: Triangles, i: number, t: Triangles, j: number): number {
  const ax = t[j], ay = t[j + 1], az = t[j + 2];
  const ex = t[j + 3] - ax, ey = t[j + 4] - ay, ez = t[j + 5] - az, fx = t[j + 6] - ax, fy = t[j + 7] - ay, fz = t[j + 8] - az;
  const nx = ey * fz - ez * fy, ny = ez * fx - ex * fz, nz = ex * fy - ey * fx, size = nx * nx + ny * ny + nz * nz;
  const p = (s[i] - ax) * nx + (s[i + 1] - ay) * ny + (s[i + 2] - az) * nz;
  const q = (s[i + 3] - ax) * nx + (s[i + 4] - ay) * ny + (s[i + 5] - az) * nz;
  const r = (s[i + 6] - ax) * nx + (s[i + 7] - ay) * ny + (s[i + 8] - az) * nz;
  const least = p > 0 && q > 0 && r > 0 ? Math.min(p, q, r) : p < 0 && q < 0 && r < 0 ? Math.max(p, q, r) : 0;
  return size === 0 ? 0 : (least * least) / size;
}

function betweenTriangles(s: Triangles, i: number, t: Triangles, j: number, best: number): number {
  // most pairs whose boxes meet are apart already by their planes, which is far cheaper to see than the distance
  if (besidePlane(s, i, t, j) >= best || besidePlane(t, j, s, i) >= best) return best;
  best = Math.min(best, cornersToFace(s, i, t, j));
  if (best === 0) return 0;
  best = Math.min(best, cornersToFace(t, j, s, i));
  if (best === 0) return 0;
  for (let k = 0; k < 9; k += 3) for (let l = 0; l < 9; l += 3) {
    const d = edgeToEdge(s, i + k, i + ((k + 3) % 9), t, j + l, j + ((l + 3) % 9));
    if (d < best) best = d;
  }
  return best;
}

function betweenBoxes(a: Float64Array, i: number, b: Float64Array, j: number): number {
  let sum = 0;
  for (let k = 0; k < 3; k++) {
    const x = Math.max(a[i * 6 + k] - b[j * 6 + 3 + k], b[j * 6 + k] - a[i * 6 + 3 + k]);
    if (x > 0) sum += x * x;
  }
  return sum;
}

/** The triangles that were closest before, as pairs of places in both meshes. For callers that ask again after a small move */
export type Closest = [number, number][];
/** So many pairs are kept, as a body may touch in several places by turns */
const KEPT = 8;

/**
 * The distance between two bodies: 0 if they touch or overlap, and `most` if they are further apart than that.
 * The search ends early at any distance below `enough`, for callers that only want to know about larger ones.
 * It starts with the pairs in `before`, which changes how long it takes and not what it finds
 */
export function gapBetween(a: Tree, b: Tree, most: number, enough = 0, before?: Closest): number {
  let best = most * most, closest = -1, other = -1;
  const done = enough * enough;
  if (before) for (const [x, y] of before) {
    best = betweenTriangles(a.triangles, x, b.triangles, y, best);
    if (best <= done) return Math.sqrt(best);
  }
  const visit = (i: number, j: number): void => {
    const m = a.nodes[i], n = b.nodes[j];
    if (m.second < 0 && n.second < 0) {
      for (let k = m.from; k < m.to; k++) for (let l = n.from; l < n.to; l++) {
        const x = a.order[k] * 9, y = b.order[l] * 9;
        if (betweenHulls(a.triangles, x, b.triangles, y) >= best) continue;
        const next = betweenTriangles(a.triangles, x, b.triangles, y, best);
        if (next < best) { best = next; closest = x; other = y; }
      }
      return;
    }
    const splitFirst = n.second < 0 || (m.second >= 0 && m.to - m.from >= n.to - n.from);
    let i1 = i, j1 = j, i2 = i, j2 = j;
    if (splitFirst) { i1 = i + 1; i2 = m.second; } else { j1 = j + 1; j2 = n.second; }
    let d1 = betweenBoxes(a.boxes, i1, b.boxes, j1), d2 = betweenBoxes(a.boxes, i2, b.boxes, j2);
    if (d2 < d1) { [i1, j1, d1, i2, j2, d2] = [i2, j2, d2, i1, j1, d1]; }
    if (d1 < best && best > done) visit(i1, j1);
    if (d2 < best && best > done) visit(i2, j2);
  };
  visit(0, 0);
  if (before && closest >= 0) { before.unshift([closest, other]); before.length = Math.min(before.length, KEPT); }
  if (best === 0) return 0;
  // one body inside the other never crosses its surface
  return a.depth(corner(b.triangles, 0, 0)) > 0 || b.depth(corner(a.triangles, 0, 0)) > 0 ? 0 : Math.sqrt(best);
}
