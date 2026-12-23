// reads where each filament goes in sliced G-code, and finds places of a body that its own filament leaves out
import type { Point } from "../threemf.ts";

/** A straight line of plastic, with the number of its filament from 1. One over air can be thicker than its layer */
type Line = { from: [number, number]; to: [number, number]; width: number; height: number; overAir: boolean; slot: number };
/** All lines that end at a height, from every object on the plate. `usual` is the layer height in the settings */
export type Plate = { top: number; usual: number; lines: Line[] }[];
/** A layer of one object. Others can have layers of another height */
type Layer = { top: number; height: number; lines: Line[] };


const overAir = /^(Bridge|Internal Bridge|Overhang wall)$/;

/**
 * Reads the lines of every layer without those of supports, which are no part of a body. OrcaSlicer writes the width and
 * height of the lines as comments. Supports have layers of their own between those of the parts, and these are left out
 */
export function readLayers(gcode: string): Plate {
  const layers: Plate = [];
  let [x, y, e, width, height, slot, feature] = [0, 0, 0, 0, 0, 1, ""], layer: Plate[number] | undefined;
  // the settings are at the end
  const usual = +(/^; layer_height = ([\d.]+)$/m.exec(gcode)?.[1] ?? 0.2);
  for (const line of gcode.split("\n")) {
    const comment = /^;(LAYER_CHANGE|Z:|HEIGHT:|WIDTH:|TYPE:)(.*)/.exec(line);
    if (comment) {
      const [, what, value] = comment;
      if (what === "LAYER_CHANGE") layers.push(layer = { top: 0, usual, lines: [] });
      else if (what === "WIDTH:") width = +value;
      else if (what === "TYPE:") feature = value;
      else if (layer && what === "Z:") layer.top = +value;
      else if (what === "HEIGHT:") height = +value;
      continue;
    }
    const tool = /^T(\d+)/.exec(line);
    if (tool) slot = +tool[1] + 1;
    const word = (letter: string) => { const found = new RegExp(` ${letter}(-?[\\d.]+)`).exec(line); return found ? +found[1] : undefined; };
    if (line.startsWith("G92")) e = word("E") ?? e;
    if (/^G[23] /.test(line)) throw new Error("the G-code has arcs, which this does not read");
    if (!/^G[01] /.test(line)) continue;
    const [toX, toY, toE] = [word("X") ?? x, word("Y") ?? y, word("E") ?? e];
    if (layer && toE > e && (toX !== x || toY !== y) && feature !== "Custom" && !feature.startsWith("Support")) {
      // the height at the start of a layer only reaches down to the last supports, so only the lines tell it
      layer.lines.push({ from: [x, y], to: [toX, toY], width, height, overAir: overAir.test(feature), slot });
    }
    [x, y, e] = [toX, toY, toE];
  }
  const printed = layers.filter(({ lines }) => lines.length);
  if (!printed.length || printed.some(({ top, lines }) => !(top > 0 && lines.every(({ height }) => height > 0)))) throw new Error("the G-code has no layers with a height");
  return printed;
}

/** Size of a cell of the grid that a layer is drawn into, in mm */
const CELL = 0.05;
/** A face this close to the middle of a layer counts for the slicer or not, by rounding, in mm */
const LEVEL = 1e-3;

/** A body as triangles where it stands on its plate. `paint` has the slots of its painted faces, which may reach any place */
export type Placed = { name: string; slot: number; paint: number[]; triangles: Point[][] };

/** How far beyond its box an object may print, in mm */
const BESIDE = 1;

/**
 * The layers of one object. Others on the plate can have theirs at other heights, as one on a raft does. A raft counts as
 * supports, so the object starts with the first layer that has lines, and moves up there
 */
function ofObject(bodies: Placed[], plate: Plate, raft: boolean): { bodies: Placed[]; layers: Layer[] } {
  const [low, high] = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
  for (const { triangles } of bodies) for (const t of triangles) for (const p of t) p.forEach((x, axis) => { low[axis] = Math.min(low[axis], x); high[axis] = Math.max(high[axis], x); });
  const here = (p: [number, number]) => p.every((x, axis) => x > low[axis] - BESIDE && x < high[axis] + BESIDE);
  const layers = plate.map(({ top, usual, lines }): Layer & { usual: number } => {
    const mine = lines.filter(({ from, to }) => here(from) && here(to));
    return { top, usual, lines: mine, height: mine.reduce((least, { height, overAir }) => overAir ? least : Math.min(least, height), Infinity) };
  }).filter(({ lines }) => lines.length);
  // with nothing but lines over air, the next layer of the object tells the height
  layers.forEach((layer, i) => { if (layer.height === Infinity) layer.height = layers.slice(i).find(({ height }) => height < Infinity)?.height ?? layer.usual; });
  if (!raft || !layers.length) return { bodies, layers };
  const start = layers[0].top - layers[0].height, lift = start - low[2];
  return {
    layers, bodies: bodies.map((body) => ({ ...body, triangles: body.triangles.map((t) => t.map(([x, y, z]): Point => [x, y, z + lift])) })),
  };
}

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

/** The places of a row that a line covers, as the lowest and highest x. A line has round ends */
function across({ from: [ax, ay], to: [bx, by], width }: Line, y: number): [number, number] | undefined {
  const r = width / 2, dx = bx - ax, dy = by - ay, long = Math.hypot(dx, dy), reach: number[] = [];
  for (const [x, up] of [[ax, y - ay], [bx, y - by]]) if (Math.abs(up) <= r) { const half = Math.sqrt(r * r - up * up); reach.push(x - half, x + half); }
  // the corners of the straight piece between the ends, and where the row leaves its two sides
  const corners = [[ax, ay, 1], [bx, by, 1], [bx, by, -1], [ax, ay, -1]].map(([x, up, side]) => [x - (side * r * dy) / long, up + (side * r * dx) / long]);
  corners.forEach(([x, up], i) => {
    const [nextX, nextUp] = corners[(i + 1) % 4];
    if (up > y !== nextUp > y) reach.push(x + ((y - up) / (nextUp - up)) * (nextX - x));
  });
  return reach.length ? [Math.min(...reach), Math.max(...reach)] : undefined;
}

/** Adds the layers that an object needs and the G-code skips, as nothing is printed there, up to a height */
function withSkipped(layers: Layer[], high: number, low: number): Layer[] {
  // the first layer can be higher or lower than the others
  const usual = layers[1]?.height ?? layers[0]?.height ?? 0.2, all: Layer[] = [];
  let below = low;
  const skip = (until: number) => { while (until - below > usual / 2) all.push({ top: below += usual, height: usual, lines: [] }); };
  for (const layer of layers) { skip(layer.top - layer.height); all.push(layer); below = layer.top; }
  skip(high);
  return all;
}

/** A layer as cells of a grid: the body just below and just above the height at which the slicer cuts, and where its filament goes */
type Cells = { top: number; below: Uint8Array; above: Uint8Array; printed: Uint8Array };

/**
 * Lists the bodies of one object that their own filament leaves out somewhere, by at least 1 mm² in one piece of a layer, and paint that
 * no layer has. The G-code has to be filled to 100%. Gaps thinner than about 0.2 mm do not count, since they also lie
 * between lines of a full layer, nor do gaps behind the walls, such as between the infill of two filaments
 */
export function leftOut(object: Placed[], plate: Plate, raft = false): string[] {
  const { bodies, layers } = ofObject(object, plate, raft);
  const problems: string[] = [], used = new Set(layers.flatMap(({ lines }) => [...new Set(lines.map(({ slot }) => slot))]));
  // nothing of the object is missing in the place of its raft
  const start = raft && layers.length ? layers[0].top - layers[0].height : 0;
  for (const { name, slot, paint, triangles } of bodies) {
    const own = new Set([slot, ...paint]);
    const [x0, y0, z0, x1, y1, z1] = [Math.min, Math.max].flatMap((most) => [0, 1, 2].map((axis) => triangles.reduce((far, t) => most(far, ...t.map((p) => p[axis])), most === Math.min ? Infinity : -Infinity)));
    const columns = Math.ceil((x1 - x0) / CELL), rows = Math.ceil((y1 - y0) / CELL), empty = new Uint8Array(columns * rows);
    // marks the cells of a row whose middle lies between two places
    const mark = (cells: Uint8Array, j: number, from: number, to: number) =>
      cells.fill(1, j * columns + Math.min(columns, Math.max(0, Math.ceil((from - x0) / CELL - 0.5))), j * columns + Math.min(columns, Math.max(0, Math.ceil((to - x0) / CELL - 0.5))));
    const section = (z: number) => {
      if (z <= z0 || z >= z1) return empty;
      const cells = new Uint8Array(empty.length);
      rowsAt(triangles, z, y0, rows).forEach((row, j) => { for (let k = 0; k + 1 < row.length; k += 2) mark(cells, j, row[k], row[k + 1]); });
      return cells;
    };
    const cells = ({ top, height, lines }: Layer): Cells => {
      const printed = new Uint8Array(empty.length), middle = top - height / 2;
      for (const line of lines) {
        const [ay, by, r] = [line.from[1], line.to[1], line.width / 2];
        if (!own.has(line.slot)) continue;
        for (let j = Math.max(0, Math.ceil((Math.min(ay, by) - r - y0) / CELL - 0.5)); j < rows; j++) {
          const reach = across(line, y0 + (j + 0.5) * CELL);
          if (reach) mark(printed, j, ...reach);
          else if (y0 + (j + 0.5) * CELL > Math.max(ay, by)) break;
        }
      }
      return { top, below: section(middle - LEVEL), above: section(middle + LEVEL), printed };
    };
    let [missing, all, first] = [0, 0, 0], last: Cells | undefined;
    const reaches = withSkipped(layers, z1 + LEVEL, start).filter(({ top, height }) => top > z0 - height && top - height < z1 + height);
    const none: Cells = { top: 0, below: empty, above: empty, printed: empty };
    let here: Cells = none, next = reaches.length ? cells(reaches[0]) : none;
    for (let n = 0; n < reaches.length; n++) {
      [last, here, next] = [here, next, n + 1 < reaches.length ? cells(reaches[n + 1]) : none];
      const inside = new Uint8Array(empty.length), open = new Uint8Array(empty.length);
      for (let i = 0; i < open.length; i++) {
        if (!here.below[i] && !here.above[i]) continue;
        const starts = !here.below[i], ends = !here.above[i];
        // what starts or ends at the cut may print in this layer or not, but it has to print once. What reaches the next cut too
        // counts there, and what only lies between two cuts counts here
        if (starts && next.below[i] && next.above[i] || ends && last.above[i]) continue;
        inside[i] = 1;
        if (!here.printed[i] && !(starts && next.below[i] && next.printed[i])) open[i] = 1;
      }
      if (inside.includes(1)) all++;
      if (largest(open, inside, columns, rows) * CELL * CELL >= 1) { missing++; first ||= here.top; }
    }
    if (all === 0) problems.push(`${name} is too low for a layer`);
    if (missing) problems.push(`${name} is left out by ${paint.length ? "its filaments" : `filament ${slot}`} in ${missing} of ${all} layers, first at z = ${+first.toFixed(2)}`);
    for (const color of new Set(paint)) if (!used.has(color)) problems.push(`${name} has faces in filament ${color}, which prints nothing`);
  }
  return problems;
}

/** The most cells without plastic that hang together and reach the edge of the body. Pieces less than three cells wide do not count */
function largest(open: Uint8Array, inside: Uint8Array, columns: number, rows: number): number {
  const wide = new Uint8Array(open.length), counted = new Uint8Array(open.length), waiting: number[] = [], starts: number[] = [];
  // nearly all cells are 0, which this skips quickly
  for (let at = open.indexOf(1); at >= 0; at = open.indexOf(1, at + 1)) {
    const i = at % columns, j = (at - i) / columns;
    if (i > 0 && j > 0 && i + 1 < columns && j + 1 < rows && [-1, 0, 1].every((d) => open[at + d - columns] && open[at + d] && open[at + d + columns])) { wide[at] = 1; starts.push(at); }
  }
  const atEdge = (at: number) => {
    const i = at % columns;
    return i === 0 || i + 1 === columns || at < columns || at + columns >= inside.length || !inside[at - 1] || !inside[at + 1] || !inside[at - columns] || !inside[at + columns];
  };
  let most = 0;
  for (const start of starts) {
    if (!wide[start]) continue;
    let [count, edge] = [0, false];
    waiting.push(start);
    wide[start] = 0;
    for (let at = waiting.pop(); at !== undefined; at = waiting.pop()) {
      for (const across of [-columns, 0, columns]) for (const along of [-1, 0, 1]) {
        const cell = at + across + along;
        if (!counted[cell]) { counted[cell] = 1; count++; edge ||= atEdge(cell); }
      }
      for (const next of [at - 1, at + 1, at - columns, at + columns]) if (wide[next]) { wide[next] = 0; waiting.push(next); }
    }
    if (edge) most = Math.max(most, count);
  }
  return most;
}
