// reads where each filament goes in sliced G-code, and finds places of a body that its own filament leaves out
import type { Point } from "../threemf.ts";

/** A straight line of plastic, with the number of its filament from 1. One over air can be thicker than its layer */
type Line = { from: [number, number]; to: [number, number]; width: number; height: number; overAir: boolean; slot: number };
/** A layer of one object. Others on the plate can have layers of another height, or at other heights */
export type Layer = { top: number; height: number; lines: Line[] };

const overAir = /^(Bridge|Internal Bridge|Overhang wall)$/;
// supports and brims are no part of a body, and ironing goes over a layer that is there, with much thinner lines
const besideTheBody = /^(Support|Brim|Ironing|Custom$)/;

const words = { x: / X(-?[\d.]+)/, y: / Y(-?[\d.]+)/, e: / E(-?[\d.]+)/ };

/**
 * Reads the layers of every object on a plate, by its number there from 0. OrcaSlicer writes the object, width and height of
 * the lines as comments. Supports are no part of a body, and layers that only have those are left out
 */
export function readObjects(gcode: string): Map<number, Layer[]> {
  const objects = new Map<number, Map<number, Line[]>>();
  let [x, y, e, top, width, height, slot, feature] = [0, 0, 0, 0, 0, 0, 1, ""], object: number | undefined;
  for (const line of gcode.split("\n")) {
    if (line.startsWith(";")) {
      const [, what, value] = /^;(Z:|HEIGHT:|WIDTH:|TYPE:)(.*)/.exec(line) ?? [];
      const starts = /^; printing object .* id:(\d+) copy \d+$/.exec(line);
      if (what === "Z:") top = +value;
      else if (what === "WIDTH:") width = +value;
      else if (what === "TYPE:") feature = value;
      else if (what === "HEIGHT:") height = +value;
      else if (starts) object = +starts[1];
      else if (line.startsWith("; stop printing object ")) object = undefined;
      continue;
    }
    const tool = /^T(\d+)/.exec(line);
    if (tool) slot = +tool[1] + 1;
    const word = (letter: RegExp) => { const found = letter.exec(line); return found ? +found[1] : undefined; };
    if (line.startsWith("G92")) e = word(words.e) ?? e;
    if (/^G[23] /.test(line)) throw new Error("the G-code has arcs, which this does not read");
    if (!/^G[01] /.test(line)) continue;
    const [toX, toY, toE] = [word(words.x) ?? x, word(words.y) ?? y, word(words.e) ?? e];
    if (object !== undefined && toE > e && (toX !== x || toY !== y) && !besideTheBody.test(feature)) {
      if (!(top > 0 && height > 0)) throw new Error("the G-code has lines without a height");
      if (!objects.has(object)) objects.set(object, new Map());
      const layers = objects.get(object)!;
      if (!layers.has(top)) layers.set(top, []);
      layers.get(top)!.push({ from: [x, y], to: [toX, toY], width, height, overAir: overAir.test(feature), slot });
    }
    [x, y, e] = [toX, toY, toE];
  }
  if (!objects.size) throw new Error("the G-code does not tell which object its lines belong to");
  // the settings are at the end
  const usual = +(/^; layer_height = ([\d.]+)$/m.exec(gcode)?.[1] ?? 0.2);
  return new Map([...objects].map(([number, layers]) => [number, withHeights(layers, usual)]));
}

/** The height of a layer is that of its lines. Lines over air can be thicker, so where there are no others the next layer tells it */
function withHeights(lines: Map<number, Line[]>, usual: number): Layer[] {
  let next = usual;
  return [...lines].sort(([a], [b]) => b - a).map(([top, mine]): Layer => {
    const height = mine.reduce((least, { height, overAir }) => overAir ? least : Math.min(least, height), Infinity);
    return { top, lines: mine, height: next = height < Infinity ? height : next };
  }).reverse();
}

/** The length of filament in lines of these features that end in each of some rectangles on the bed, in mm */
export function filamentIn(gcode: string, feature: RegExp, places: { low: Point; high: Point }[]): number[] {
  const found = places.map(() => 0);
  let [x, y, e, type] = [0, 0, 0, ""];
  for (const line of gcode.split("\n")) {
    if (line.startsWith(";TYPE:")) type = line.slice(6);
    const word = (letter: string) => { const at = new RegExp(` ${letter}(-?[\\d.]+)`).exec(line); return at ? +at[1] : undefined; };
    if (line.startsWith("G92")) e = word("E") ?? e;
    if (!/^G[0-3] /.test(line)) continue;
    const [toX, toY, toE] = [word("X") ?? x, word("Y") ?? y, word("E") ?? e];
    if (toE > e && feature.test(type)) places.forEach(({ low, high }, i) => { if (toX > low[0] && toX < high[0] && toY > low[1] && toY < high[1]) found[i] += toE - e; });
    [x, y, e] = [toX, toY, toE];
  }
  return found;
}

/** Size of a cell of the grid that a layer is drawn into, in mm */
const CELL = 0.05;
/** A face this close to the middle of a layer counts for the slicer or not, by rounding, in mm */
const LEVEL = 1e-3;

/** A body as triangles where it stands on its plate. `paint` has the slots of its painted faces, which may reach any place */
export type Placed = { name: string; slot: number; paint: number[]; triangles: Point[][] };

/** Moves an object up onto its raft, which counts as supports. So the object starts with the first layer that has lines */
function onRaft(bodies: Placed[], start: number): Placed[] {
  const lift = start - bodies.reduce((low, { triangles }) => triangles.reduce((least, t) => Math.min(least, ...t.map(([, , z]) => z)), low), Infinity);
  return bodies.map((body) => ({ ...body, triangles: body.triangles.map((t) => t.map(([x, y, z]): Point => [x, y, z + lift])) }));
}

/**
 * Finds where rows of cells enter and leave a body at a height. While the heights rise from one call to the next, only the
 * triangles around each one are looked at. The result holds until the next call
 */
export function rowsThrough(triangles: Point[][], y0: number, rows: number): (z: number) => number[][] {
  const lowest = triangles.map((t) => Math.min(t[0][2], t[1][2], t[2][2])), waiting = [...triangles.keys()].sort((a, b) => lowest[a] - lowest[b]);
  const crossings: number[][] = Array.from({ length: rows }, () => []);
  let here: Point[][] = [], met = 0, last = -Infinity;
  return (z) => {
    // layers of very different heights can have their middles in another order
    if (z < last) [here, met] = [[], 0];
    last = z;
    for (const row of crossings) row.length = 0;
    here = here.filter((t) => t[0][2] > z || t[1][2] > z || t[2][2] > z);
    while (met < waiting.length && lowest[waiting[met]] <= z) here.push(triangles[waiting[met++]]);
    for (const t of here) {
      if (t[0][2] > z === t[1][2] > z && t[1][2] > z === t[2][2] > z) continue;
      // the plane passes one corner on its way to each of the other two
      const alone = t[0][2] > z === t[1][2] > z ? 2 : t[0][2] > z === t[2][2] > z ? 1 : 0;
      const from = t[alone], p = t[(alone + 1) % 3], q = t[(alone + 2) % 3], toP = (z - from[2]) / (p[2] - from[2]), toQ = (z - from[2]) / (q[2] - from[2]);
      let [ax, ay, bx, by] = [from[0] + toP * (p[0] - from[0]), from[1] + toP * (p[1] - from[1]), from[0] + toQ * (q[0] - from[0]), from[1] + toQ * (q[1] - from[1])];
      if (ay > by) [ax, ay, bx, by] = [bx, by, ax, ay];
      for (let row = Math.max(0, Math.ceil((ay - y0) / CELL - 0.5)); row < rows; row++) {
        const y = y0 + (row + 0.5) * CELL;
        if (y >= by) break;
        if (y >= ay) crossings[row].push(ax + ((y - ay) / (by - ay)) * (bx - ax));
      }
    }
    for (const row of crossings) row.sort((p, q) => p - q);
    return crossings;
  };
}

/** Whether a face is so flat that its place changes by more than a part of a cell between the two heights around a cut */
function isFlat([a, b, c]: Point[]): boolean {
  const [ux, uy, uz, vx, vy, vz] = [b[0] - a[0], b[1] - a[1], b[2] - a[2], c[0] - a[0], c[1] - a[1], c[2] - a[2]];
  return Math.abs(ux * vy - uy * vx) * 2 * LEVEL > Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz) * (CELL / 4);
}

/** Cells of a grid over a layer, with the place of its corner */
type Grid = { cells: Uint8Array; columns: number; rows: number; x0: number; y0: number };

/** Marks the cells whose middle a line covers. It has round ends */
export function draw({ cells, columns, rows, x0, y0 }: Grid, { from: [ax, ay], to: [bx, by], width }: Pick<Line, "from" | "to" | "width">): void {
  const r = width / 2, long = Math.hypot(bx - ax, by - ay), ux = (bx - ax) / long, uy = (by - ay) / long;
  const last = Math.min(rows, Math.ceil((Math.max(ay, by) + r - y0) / CELL - 0.5));
  // there are millions of these rows, so nothing here makes an array
  for (let j = Math.max(0, Math.ceil((Math.min(ay, by) - r - y0) / CELL - 0.5)); j < last; j++) {
    const up = y0 + (j + 0.5) * CELL - ay, down = up - (by - ay);
    let low = Infinity, high = -Infinity;
    if (Math.abs(up) <= r) { const half = Math.sqrt(r * r - up * up); low = ax - half; high = ax + half; }
    if (Math.abs(down) <= r) { const half = Math.sqrt(r * r - down * down); low = Math.min(low, bx - half); high = Math.max(high, bx + half); }
    // the straight piece lies between its two sides, and between its two ends
    let [left, right] = [-Infinity, Infinity];
    if (uy !== 0) { const middle = (up * ux) / uy, half = r / Math.abs(uy); left = middle - half; right = middle + half; }
    else if (Math.abs(up) > r) continue;
    if (ux !== 0) { const start = (-up * uy) / ux, end = start + long / ux; left = Math.max(left, Math.min(start, end)); right = Math.min(right, Math.max(start, end)); }
    else if (up * uy < 0 || up * uy > long) right = -Infinity;
    if (left <= right) { low = Math.min(low, ax + left); high = Math.max(high, ax + right); }
    mark(cells, j * columns, columns, (low - x0) / CELL, (high - x0) / CELL);
  }
}

/** Marks the cells of a row whose middle lies between two places, both counted in cells */
function mark(cells: Uint8Array, row: number, columns: number, from: number, to: number): void {
  const start = row + Math.max(0, Math.ceil(from - 0.5)), end = row + Math.min(columns, Math.ceil(to - 0.5));
  // most stretches are only a line wide, and starting `fill` takes longer than those
  if (end - start > 32) cells.fill(1, start, end);
  else for (let at = start; at < end; at++) cells[at] = 1;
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

/** Marks the cells of a layer where the body has to be printed, and those of them where it is not, from the layers around it */
function compare(last: Cells, here: Cells, next: Cells, inside: Uint8Array, open: Uint8Array): void {
  // cells are 0 or 1, so four of them are looked at in one step
  const fours = (cells: Uint8Array) => new Uint32Array(cells.buffer);
  const [below, above, printed, before] = [fours(here.below), fours(here.above), fours(here.printed), fours(last.above)];
  const [later, latest, after, within, without] = [fours(next.below), fours(next.above), fours(next.printed), fours(inside), fours(open)];
  for (let i = 0; i < within.length; i++) {
    // most of the box around a body is empty
    if (!(above[i] | below[i])) { within[i] = without[i] = 0; continue; }
    const starts = above[i] & ~below[i], ends = below[i] & ~above[i];
    // what starts or ends at the cut may print in this layer or not, but it has to print once. What reaches the next cut too
    // counts there, and what only lies between two cuts counts here
    within[i] = (above[i] | below[i]) & ~(starts & later[i] & latest[i] | ends & before[i]);
    without[i] = within[i] & ~printed[i] & ~(starts & later[i] & after[i]);
  }
}

/**
 * Lists the bodies of one object that their own filament leaves out somewhere, by at least 1 mm² in one piece of a layer, and paint that
 * no layer has. The G-code has to be filled to 100%. Gaps thinner than about 0.2 mm do not count, since they also lie
 * between lines of a full layer, nor do gaps behind the walls, such as between the infill of two filaments
 */
export function leftOut(object: Placed[], layers: Layer[], raft = false): string[] {
  const problems: string[] = [], used = new Set(layers.flatMap(({ lines }) => [...new Set(lines.map(({ slot }) => slot))]));
  // nothing of the object is missing in the place of its raft
  const start = raft && layers.length ? layers[0].top - layers[0].height : 0, bodies = raft ? onRaft(object, start) : object;
  for (const { name, slot, paint, triangles } of bodies) {
    const own = new Set([slot, ...paint]);
    const [x0, y0, z0, x1, y1, z1] = [Math.min, Math.max].flatMap((most) => [0, 1, 2].map((axis) => triangles.reduce((far, t) => most(far, ...t.map((p) => p[axis])), most === Math.min ? Infinity : -Infinity)));
    const columns = Math.ceil((x1 - x0) / CELL), rows = Math.ceil((y1 - y0) / CELL);
    // `compare` looks at four cells in one step
    const done: Uint8Array[] = [], grid = () => done.pop()?.fill(0) ?? new Uint8Array(Math.ceil((columns * rows) / 4) * 4);
    const empty = grid(), inside = grid(), open = grid();
    const flat = triangles.filter(isFlat).map((t) => [Math.min(t[0][2], t[1][2], t[2][2]), Math.max(t[0][2], t[1][2], t[2][2])]);
    const rowsAt = rowsThrough(triangles, y0, rows);
    const section = (z: number) => {
      if (z <= z0 || z >= z1) return empty;
      const cells = grid();
      rowsAt(z).forEach((row, j) => { for (let k = 0; k + 1 < row.length; k += 2) mark(cells, j * columns, columns, (row[k] - x0) / CELL, (row[k + 1] - x0) / CELL); });
      return cells;
    };
    const cells = ({ top, height, lines }: Layer): Cells => {
      const printed = grid(), middle = top - height / 2;
      for (const line of lines) if (own.has(line.slot)) draw({ cells: printed, columns, rows, x0, y0 }, line);
      // without a flat face there, both are the same
      const below = section(middle - LEVEL), above = flat.some(([low, high]) => low <= middle + LEVEL && high >= middle - LEVEL) ? section(middle + LEVEL) : below;
      return { top, below, above, printed };
    };
    let [missing, all, first] = [0, 0, 0], last: Cells | undefined;
    const reaches = withSkipped(layers, z1 + LEVEL, start).filter(({ top, height }) => top > z0 - height && top - height < z1 + height);
    const none: Cells = { top: 0, below: empty, above: empty, printed: empty };
    let here: Cells = none, next = reaches.length ? cells(reaches[0]) : none;
    for (let n = 0; n < reaches.length; n++) {
      // a large part has layers of many megabytes, so they are used again
      if (last) done.push(...new Set([last.below, last.above, last.printed].filter((cells) => cells !== empty)));
      [last, here] = [here, next];
      next = n + 1 < reaches.length ? cells(reaches[n + 1]) : none;
      compare(last, here, next, inside, open);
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
  const waiting: number[] = [], starts: number[] = [];
  // nearly all cells are 0, which this skips quickly
  for (let at = open.indexOf(1); at >= 0; at = open.indexOf(1, at + 1)) {
    const i = at % columns, j = (at - i) / columns;
    if (i > 0 && j > 0 && i + 1 < columns && j + 1 < rows && [-1, 0, 1].every((d) => open[at + d - columns] && open[at + d] && open[at + d + columns])) starts.push(at);
  }
  if (!starts.length) return 0;
  const wide = new Uint8Array(open.length), counted = new Uint8Array(open.length);
  for (const at of starts) wide[at] = 1;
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
