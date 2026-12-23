// reference models that come from a formula alone, for shapes that the geometry kernel cannot make or makes too slowly
import type { Triangles } from "../mesh.ts";
import type { Vec } from "../vec.ts";

/** A mesh that knows its shape as a formula, so it can be made for any distance between flat pieces and true surface */
export type Formula = { mesh: (off: number) => Triangles };
export const isFormula = (shape: any): shape is Formula => typeof shape?.mesh === "function";

/** Collects triangles, seen from outside counterclockwise. Corners are rounded the way that an STL file stores them */
export class Net {
  private readonly numbers: number[] = [];
  triangle(a: Vec, b: Vec, c: Vec): void {
    const flat = [...a, ...b, ...c].map((x) => (Math.abs(x) < 1e-9 ? 0 : Math.fround(x)));
    const same = (i: number, j: number) => [0, 1, 2].every((k) => flat[3 * i + k] === flat[3 * j + k]);
    if (!same(0, 1) && !same(1, 2) && !same(2, 0)) this.numbers.push(...flat);
  }
  quad(a: Vec, b: Vec, c: Vec, d: Vec): void { this.triangle(a, b, c); this.triangle(a, c, d); }
  /** The wall between two rings with the same number of places. From outside, the first ring runs to the right and the second one lies above it */
  wall(below: Vec[], above: Vec[]): void {
    below.forEach((a, i) => { const j = (i + 1) % below.length; this.quad(a, below[j], above[j], above[i]); });
  }
  /** Walls between each ring and the next */
  tube(rings: Vec[][]): void { rings.slice(1).forEach((above, i) => this.wall(rings[i], above)); }
  /** A strip between two lines that both go up. `rise` tells how far up a place is, and the lines may have different numbers of places */
  strip(left: Vec[], right: Vec[], rise: (p: Vec) => number): void {
    let i = 0, j = 0;
    while (i + 1 < left.length || j + 1 < right.length) {
      if (j + 1 === right.length || (i + 1 < left.length && rise(left[i + 1]) <= rise(right[j + 1]))) { this.triangle(left[i], right[j], left[i + 1]); i++; }
      else { this.triangle(left[i], right[j], right[j + 1]); j++; }
    }
  }
  /** A flat face that bulges everywhere, counterclockwise from outside. Its first corner sees all others */
  fan(ring: Vec[]): void { ring.slice(2).forEach((p, i) => this.triangle(ring[0], ring[i + 1], p)); }
  /** A flat face with holes. The outline runs counterclockwise in the two numbers that `flat` gives for a place, and the holes run either way */
  face(outline: Vec[], holes: Vec[][], flat: (p: Vec) => [number, number]): void {
    const area = (ring: Vec[]) => ring.reduce((sum, p, i) => { const [a, b] = flat(p), [c, d] = flat(ring[(i + 1) % ring.length]); return sum + a * d - b * c; }, 0);
    const side = (a: Vec, b: Vec, c: Vec) => { const [p, q, r] = [flat(a), flat(b), flat(c)]; return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]); };
    const across = (p: Vec) => flat(p)[0];
    let ring = [...outline];
    // the hole that reaches farthest to the right comes first. A cut from there to the ring makes one outline of both
    for (const hole of holes.map((h) => (area(h) > 0 ? [...h].reverse() : h)).sort((a, b) => Math.max(...b.map(across)) - Math.max(...a.map(across)))) {
      const from = hole.reduce((best, p, i) => (across(p) > across(hole[best]) ? i : best), 0), start = hole[from];
      const clear = (k: number) => {
        const end = ring[k], next = ring[(k + 1) % ring.length], before = ring[(k + ring.length - 1) % ring.length];
        if (side(before, end, next) >= 0 ? side(before, end, start) <= 0 || side(end, next, start) <= 0 : side(before, end, start) <= 0 && side(end, next, start) <= 0) return false;
        return [ring, hole].every((loop) => loop.every((a, i) => { const b = loop[(i + 1) % loop.length]; return [a, b].some((p) => p === start || p === end) || side(start, end, a) * side(start, end, b) > 0 || side(a, b, start) * side(a, b, end) > 0; }));
      };
      const far = (p: Vec) => { const [a, b] = flat(p), [c, d] = flat(start); return Math.hypot(a - c, b - d); };
      const at = ring.map((p, k) => ({ k, far: far(p) })).sort((a, b) => a.far - b.far).find(({ k }) => clear(k))?.k;
      if (at === undefined) throw new Error("a hole of a flat face has no free way to its outline");
      ring = [...ring.slice(0, at + 1), ...hole.slice(from), ...hole.slice(0, from + 1), ...ring.slice(at)];
    }
    // cuts off one corner after the other, always the one with the widest angle, so that few slivers are left
    while (ring.length > 3) {
      let best = -1, wide = -1;
      ring.forEach((b, i) => {
        const a = ring[(i + ring.length - 1) % ring.length], c = ring[(i + 1) % ring.length], twice = side(a, b, c);
        if (twice <= 1e-12) return;
        const [p, q, r] = [flat(a), flat(b), flat(c)], score = twice / Math.max((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2, (r[0] - q[0]) ** 2 + (r[1] - q[1]) ** 2, (p[0] - r[0]) ** 2 + (p[1] - r[1]) ** 2);
        if (score > wide && !ring.some((d) => d !== a && d !== b && d !== c && side(a, b, d) >= 0 && side(b, c, d) >= 0 && side(c, a, d) >= 0)) { wide = score; best = i; }
      });
      if (best < 0) throw new Error("a flat face crosses itself");
      this.triangle(ring[(best + ring.length - 1) % ring.length], ring[best], ring[(best + 1) % ring.length]);
      ring.splice(best, 1);
    }
    this.triangle(ring[0], ring[1], ring[2]);
  }
  /** Takes over the faces of another net, or with `behind` the same faces seen from their other side */
  take({ numbers: n }: Net, behind = false): void { for (let i = 0; i < n.length; i += 9) this.numbers.push(...n.slice(i, i + 3), ...(behind ? [...n.slice(i + 6, i + 9), ...n.slice(i + 3, i + 6)] : n.slice(i + 3, i + 9))); }
  done(): Triangles { return Float64Array.from(this.numbers); }
}

/** The angle in degrees that a flat piece may span on a circle, to stay within `off` of it */
export const spanOf = (radius: number, off: number): number => (2 * Math.acos(1 - off / radius) * 180) / Math.PI;
/** Splits the stretches between sorted places, so that none is longer than `most` */
export function lines(places: number[], most: number): number[] {
  const sorted = [...places].sort((a, b) => a - b).filter((x, i, all) => i === 0 || x - all[i - 1] > 1e-6);
  return sorted.flatMap((x, i) => {
    if (i === sorted.length - 1) return [x];
    const count = Math.max(1, Math.ceil((sorted[i + 1] - x) / most - 1e-9));
    return Array.from({ length: count }, (_, k) => x + ((sorted[i + 1] - x) * k) / count);
  });
}

/**
 * A surface that closes in both directions, such as that of a ring, with areas that are cut in. `depths` gives how deep each cell
 * is at its four corners, and `place` where a corner lies at a depth. Cells of different depths get upright walls between them.
 * Across and up go to the right and up when the surface is seen from outside
 */
export function relief(across: number, up: number, depths: (i: number, j: number) => [number, number, number, number], place: (i: number, j: number, depth: number) => Vec): Triangles {
  const net = new Net(), cells = Array.from({ length: across }, (_, i) => Array.from({ length: up }, (_, j) => depths(i, j)));
  for (let i = 0; i < across; i++) for (let j = 0; j < up; j++) {
    const right = (i + 1) % across, above = (j + 1) % up, own = cells[i][j], beside = cells[right][j], over = cells[i][above];
    // the corners of a cell go around: lower left, lower right, upper right, upper left
    net.quad(place(i, j, own[0]), place(right, j, own[1]), place(right, above, own[2]), place(i, above, own[3]));
    net.quad(place(right, j, own[1]), place(right, j, beside[0]), place(right, above, beside[3]), place(right, above, own[2]));
    net.quad(place(i, above, own[3]), place(right, above, own[2]), place(right, above, over[1]), place(i, above, over[0]));
  }
  return net.done();
}
