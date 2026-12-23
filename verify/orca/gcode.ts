// reads where each filament goes in sliced G-code, and finds places of a body that its own filament leaves out
import type { Point } from "../threemf.ts";

/** A straight line of plastic, with the number of its filament from 1 */
type Line = { from: [number, number]; to: [number, number]; width: number; slot: number };
export type Layer = { top: number; height: number; lines: Line[] };

/** Reads the lines of every layer. OrcaSlicer writes their width and the height of the layer as comments */
export function readLayers(gcode: string): Layer[] {
  const layers: Layer[] = [];
  let [x, y, e, width, slot, feature] = [0, 0, 0, 0, 1, ""], layer: Layer | undefined;
  for (const line of gcode.split("\n")) {
    const comment = /^;(LAYER_CHANGE|Z:|HEIGHT:|WIDTH:|TYPE:)(.*)/.exec(line);
    if (comment) {
      const [, what, value] = comment;
      if (what === "LAYER_CHANGE") layers.push(layer = { top: 0, height: 0, lines: [] });
      else if (what === "WIDTH:") width = +value;
      else if (what === "TYPE:") feature = value;
      else if (layer && what === "Z:") layer.top = +value;
      // lines such as bridges have a height of their own, and the first one is that of the layer
      else if (layer && what === "HEIGHT:") layer.height ||= +value;
      continue;
    }
    const tool = /^T(\d+)/.exec(line);
    if (tool) slot = +tool[1] + 1;
    const word = (letter: string) => { const found = new RegExp(` ${letter}(-?[\\d.]+)`).exec(line); return found ? +found[1] : undefined; };
    if (line.startsWith("G92")) e = word("E") ?? e;
    if (/^G[23] /.test(line)) throw new Error("the G-code has arcs, which this does not read");
    if (!/^G[01] /.test(line)) continue;
    const [toX, toY, toE] = [word("X") ?? x, word("Y") ?? y, word("E") ?? e];
    if (toE > e && (toX !== x || toY !== y) && feature !== "Custom") layer?.lines.push({ from: [x, y], to: [toX, toY], width, slot });
    [x, y, e] = [toX, toY, toE];
  }
  const printed = layers.filter(({ lines }) => lines.length);
  if (!printed.length || printed.some(({ top, height }) => !(top > 0 && height > 0))) throw new Error("the G-code has no layers with a height");
  return printed;
}

/** Size of a cell of the grid that a layer is drawn into, in mm */
const CELL = 0.05;

/** A body as triangles where it stands on its plate. Faces of a painted one may print in other slots */
export type Placed = { name: string; slot: number; painted: boolean; triangles: Point[][] };

/** Where rows of cells enter and leave a body at a height */
function rowsAt(triangles: Point[][], z: number, y0: number, rows: number): number[][] {
  const crossings: number[][] = Array.from({ length: rows }, () => []);
  for (const t of triangles) {
    const ends = t.flatMap((a, i): [number, number][] => {
      const b = t[(i + 1) % 3], part = (z - a[2]) / (b[2] - a[2]);
      return a[2] > z === b[2] > z ? [] : [[a[0] + part * (b[0] - a[0]), a[1] + part * (b[1] - a[1])]];
    }).sort((p, q) => p[1] - q[1]);
    if (ends.length !== 2) continue;
    const [[ax, ay], [bx, by]] = ends;
    for (let row = Math.max(0, Math.ceil((ay - y0) / CELL - 0.5)); row < rows; row++) {
      const y = y0 + (row + 0.5) * CELL;
      if (y >= by) break;
      if (y >= ay) crossings[row].push(ax + ((y - ay) / (by - ay)) * (bx - ax));
    }
  }
  return crossings.map((row) => row.sort((p, q) => p - q));
}

/**
 * Lists the bodies that their own filament leaves out somewhere, by at least 1 mm² in one piece of a layer. The G-code has to be
 * filled to 100%. Gaps thinner than about 0.2 mm do not count, since they also lie between lines of a full layer
 */
export function leftOut(bodies: Placed[], layers: Layer[]): string[] {
  const problems: string[] = [];
  for (const { name, slot, painted, triangles } of bodies) {
    const [x0, y0, z0, x1, y1, z1] = [Math.min, Math.max].flatMap((most) => [0, 1, 2].map((axis) => triangles.reduce((far, t) => most(far, ...t.map((p) => p[axis])), most === Math.min ? Infinity : -Infinity)));
    const columns = Math.ceil((x1 - x0) / CELL), rows = Math.ceil((y1 - y0) / CELL);
    let [missing, all, first] = [0, 0, 0];
    for (const { top, height, lines } of layers) {
      const z = top - height / 2;
      if (z <= z0 || z >= z1) continue;
      all++;
      // 1 where the body is without its own filament
      const open = new Uint8Array(columns * rows);
      rowsAt(triangles, z, y0, rows).forEach((row, j) => {
        for (let k = 0; k + 1 < row.length; k += 2) {
          for (let i = Math.max(0, Math.ceil((row[k] - x0) / CELL - 0.5)); i < columns && x0 + (i + 0.5) * CELL < row[k + 1]; i++) open[j * columns + i] = 1;
        }
      });
      for (const line of lines) {
        if (line.slot !== slot && !painted) continue;
        const [ax, ay, bx, by] = [...line.from, ...line.to], r = line.width / 2, dx = bx - ax, dy = by - ay, long = dx * dx + dy * dy;
        const [low, high] = [Math.min(ay, by) - r, Math.max(ay, by) + r].map((y) => Math.floor((y - y0) / CELL));
        for (let j = Math.max(0, low); j <= Math.min(rows - 1, high); j++) {
          // only the piece of the line that comes close to this row, since a long slanted one crosses many cells
          const y = y0 + (j + 0.5) * CELL - ay, near = dy === 0 ? [0, 1] : [(y - r) / dy, (y + r) / dy].sort((p, q) => p - q).map((part) => Math.max(0, Math.min(1, part)));
          const [left, right] = near.map((part) => ax + part * dx).sort((p, q) => p - q);
          for (let i = Math.max(0, Math.floor((left - r - x0) / CELL)); i <= Math.min(columns - 1, Math.floor((right + r - x0) / CELL)); i++) {
            const x = x0 + (i + 0.5) * CELL - ax, along = Math.max(0, Math.min(1, (x * dx + y * dy) / long));
            if ((x - along * dx) ** 2 + (y - along * dy) ** 2 <= r * r) open[j * columns + i] = 0;
          }
        }
      }
      if (largest(open, columns, rows) * CELL * CELL >= 1) { missing++; first ||= top; }
    }
    if (all === 0) problems.push(`${name} is too low for a layer`);
    if (missing) problems.push(`${name} is left out by ${painted ? "its filaments" : `filament ${slot}`} in ${missing} of ${all} layers, first at z = ${+first.toFixed(2)}`);
  }
  return problems;
}

/** The most cells of 1 that hang together. Pieces less than three cells wide do not count */
function largest(open: Uint8Array, columns: number, rows: number): number {
  const wide = new Uint8Array(open.length), counted = new Uint8Array(open.length), waiting: number[] = [];
  for (let j = 1; j + 1 < rows; j++) for (let i = 1; i + 1 < columns; i++) {
    const at = j * columns + i;
    if (open[at] && [-1, 0, 1].every((d) => open[at + d - columns] && open[at + d] && open[at + d + columns])) wide[at] = 1;
  }
  let most = 0;
  for (let start = 0; start < wide.length; start++) {
    if (!wide[start]) continue;
    let count = 0;
    waiting.push(start);
    wide[start] = 0;
    for (let at = waiting.pop(); at !== undefined; at = waiting.pop()) {
      for (const across of [-columns, 0, columns]) for (const along of [-1, 0, 1]) {
        const cell = at + across + along;
        if (!counted[cell]) { counted[cell] = 1; count++; }
      }
      for (const next of [at - 1, at + 1, at - columns, at + columns]) if (wide[next]) { wide[next] = 0; waiting.push(next); }
    }
    most = Math.max(most, count);
  }
  return most;
}
