// asks what a loose body can do between bodies that stand still: how much room it has, whether it stays, and whether it gets out
import { gapBetween, type Closest } from "../ladder/gap.ts";
import { boundsOf, corner, surfacePoints, Tree, type Triangles } from "../ladder/mesh.ts";
import type { Step } from "./places.ts";
import { add, cross, dot, length, place, scale, shift, sub, then, turn, unit, type Move, type Vec } from "../ladder/vec.ts";

/** A body with its middle of mass, and how far its material lies from there on average */
export class Body {
  readonly tree: Tree;
  readonly middle: Vec;
  readonly reach: number;
  readonly size: number;
  readonly triangles: Triangles;
  /** Where it was closest to other bodies, which is the first place to look at after a small move */
  readonly closest = new WeakMap<Tree, Closest>();
  constructor(triangles: Triangles, middle?: Vec) {
    this.triangles = triangles;
    this.tree = new Tree(triangles);
    const { low, high } = boundsOf(triangles);
    this.middle = middle ?? middleOf(triangles);
    this.size = length(sub(high, low));
    this.reach = this.size / Math.sqrt(12);
  }
}

/** The middle of the mass of a closed mesh */
export function middleOf(t: Triangles): Vec {
  const base = corner(t, 0, 0);
  let sum: Vec = [0, 0, 0], whole = 0;
  for (let i = 0; i < t.length / 9; i++) {
    const [a, b, c] = [0, 1, 2].map((j) => sub(corner(t, i, j), base)), v = dot(a, cross(b, c)) / 6;
    sum = add(sum, scale(add(a, add(b, c)), v / 4));
    whole += v;
  }
  return Math.abs(whole) < 1e-9 ? base : add(base, scale(sum, 1 / whole));
}

/** The way back */
export const undo = (m: Move): Move => {
  const column = (i: number): Vec => [m[0][i], m[1][i], m[2][i]], rows = [column(0), column(1), column(2)] as [Vec, Vec, Vec];
  return [...rows, scale([dot(rows[0], m[3]), dot(rows[1], m[3]), dot(rows[2], m[3])], -1)];
};

/** Everything that stands still around a loose body */
export type Still = { tree: Tree }[];

/** A box around a moved body, as the box around its moved box */
function boxAt({ tree: { boxes } }: Body, move: Move): number[] {
  const middle = place(move, [0, 1, 2].map((k) => (boxes[k] + boxes[k + 3]) / 2) as unknown as Vec), half = [0, 1, 2].map((k) => (boxes[k + 3] - boxes[k]) / 2);
  const reach = [0, 1, 2].map((k) => Math.abs(move[k][0]) * half[0] + Math.abs(move[k][1]) * half[1] + Math.abs(move[k][2]) * half[2]);
  return [...reach.map((r, k) => middle[k] - r), ...reach.map((r, k) => middle[k] + r)];
}
/** How far two boxes are apart. The bodies in them are at least as far */
const apart = (a: ArrayLike<number>, b: ArrayLike<number>): number => Math.hypot(...[0, 1, 2].map((k) => Math.max(0, a[k] - b[k + 3], b[k] - a[k + 3])));

/** How far a moved body is from all that stands still, up to `most`. It is 0 if it touches or overlaps something */
export function roomAt(body: Body, move: Move, still: Still, most: number, enough = 0): number {
  let least = most;
  // moving a tree costs as much as it has triangles, so the smaller one moves
  let own: Tree | undefined, back: Move | undefined;
  const around = boxAt(body, move);
  for (const { tree } of still) {
    if (least <= enough) break;
    if (apart(around, tree.boxes) >= least) continue;
    const small = body.triangles.length <= tree.triangles.length;
    const there = small ? (own ??= body.tree.moved(move)) : tree.moved((back ??= undo(move)));
    let closest = body.closest.get(tree);
    if (!closest) body.closest.set(tree, closest = []);
    least = Math.min(least, small ? gapBetween(there, tree, least, enough, closest) : gapBetween(body.tree, there, least, enough, closest));
  }
  return least;
}

/** Straight and slanted ways to all sides */
export const WAYS: Vec[] = [-1, 0, 1].flatMap((x) => [-1, 0, 1].flatMap((y) => [-1, 0, 1].map((z): Vec => [x, y, z]))).filter((v) => v.some((x) => x)).map(unit);

/**
 * The most room that a body finds all around it within `near` mm of a place, up to `most`, and where. A thing that is said to
 * lie on a floor touches it, so only a small step away shows whether it fits
 */
export function roomiest(body: Body, at: Move, still: Still, most: number, near: number): { room: number; move: Move } {
  const looks = (by: Vec) => { const move = then(at, shift(...by)); return { by, room: length(by) <= near + 1e-9 ? roomAt(body, move, still, most, Math.max(0, best.room)) : 0, move }; };
  let best: { by: Vec; room: number; move: Move } = { by: [0, 0, 0], room: -1, move: at };
  best = looks([0, 0, 0]);
  for (const far of [0.1, 0.25, 0.5, 1, 2, 4]) {
    if (best.room >= most || far > near) break;
    for (const way of WAYS) { const next = looks(scale(way, far)); if (next.room > best.room) best = next; }
  }
  for (let step = near / 4; step > 0.01 && best.room < most; ) {
    const next = WAYS.map((way) => looks(add(best.by, scale(way, step)))).reduce((a, b) => (b.room > a.room ? b : a));
    if (next.room > best.room + 1e-4) best = next; else step /= 2;
  }
  return best;
}

/** How deep a body reaches into others, in mm, from the places of each surface that lie in the other one */
export function biteOf(body: Body, move: Move, still: Still): number {
  let deep = 0;
  const own = body.tree.moved(move);
  const look = (from: Tree, into: Tree) => {
    const { low, high } = boundsOf(into.triangles);
    const ask = (p: Vec) => {
      if (p.some((x, k) => x < low[k] || x > high[k]) || into.depth(p) <= 0) return;
      let least = Infinity;
      for (const way of WAYS) {
        const inside = into.stretches(p, add(p, scale(way, 10)))[0];
        // a place on the surface itself is no deeper than nothing
        least = Math.min(least, inside.depth > 0 ? inside.to : 0);
      }
      deep = Math.max(deep, Math.min(10, least));
    };
    for (const { point } of surfacePoints(from.triangles, 3000)) ask(point);
    const count = from.triangles.length / 9, every = Math.max(1, Math.floor(count / 3000));
    for (let i = 0; i < count; i += every) ask(corner(from.triangles, i, 0));
  };
  for (const { tree } of still) if (gapBetween(own, tree, 1e-3) === 0) { look(own, tree); look(tree, own); }
  return deep;
}

/** A body that lies on another one keeps this distance, because the measure cannot tell touching from overlapping */
const FILM = 0.01;
/** How far a body goes straight on until it meets something, or `most`. What touches another one does not move at all */
function slideOf(body: Body, from: Move, still: Still, way: Vec, most: number): number {
  let far = 0, look = 0.1;
  while (far < most) {
    // to look far ahead costs much where many places are close, so it does that only while the way is free
    const room = roomAt(body, then(from, shift(...scale(way, far))), still, look);
    if (room <= FILM) break;
    look = room >= look ? Math.min(2 * look, most + 2 * FILM) : Math.max(0.1, 2 * room);
    // no place of it gets closer to another one by more than it moves
    far += Math.max(room - FILM, FILM / 2);
  }
  return Math.min(far, most);
}

/**
 * How far a body can be pulled straight in one of these ways, up to `most`. It starts a little beside its place if there is
 * more room, because bodies that only touch are not locked
 */
export function pullOf(body: Body, at: Move, still: Still, ways: Vec[], most: number): number {
  const start = roomiest(body, at, still, 0.3, 0.6).move;
  let far = 0;
  for (const way of ways) { far = Math.max(far, slideOf(body, start, still, way, most)); if (far >= most) break; }
  return far;
}

/** Up to this much room on each side, two surfaces hold each other by friction */
export const SNUG = 0.12;
/**
 * How much of its surface rubs along other bodies when a body starts to move, in mm². `first` is that movement. What it only
 * rests on does not count, and neither does what hardly moves, such as the pin of a hinge
 */
export function rubbingOf(body: Body, at: Move, still: Still, first: (part: number) => Move): number {
  const COUNT = 6000, by = first(0.001), turned = [...at.slice(0, 3), [0, 0, 0]] as unknown as Move, t = body.triangles;
  let whole = 0;
  for (let i = 0; i < t.length / 9; i++) whole += length(cross(sub(corner(t, i, 1), corner(t, i, 0)), sub(corner(t, i, 2), corner(t, i, 0)))) / 2;
  const places = [...surfacePoints(t, COUNT)].map(({ point, out }) => { const p = place(at, point), goes = sub(place(by, p), p); return { p, out: place(turned, out), goes, far: length(goes) }; });
  const most = places.reduce((far, p) => Math.max(far, p.far), 0);
  const rubs = places.filter(({ p, out, goes, far }) => far > most / 2 && Math.abs(dot(goes, out)) < far / 2 && still.some(({ tree }) => tree.depth(add(p, scale(out, SNUG))) > 0));
  return (rubs.length / COUNT) * whole;
}

/** How much a shake lifts a thing, in mm. A rim lower than this holds nothing */
const HOP = 0.4;
/** A body slides or tips only if it sinks by at least this share of its way, as plastic is not free of friction */
export const FRICTION = 0.15;
/** To tip over takes almost nothing, as nothing has to slide */
const ROLLING = 0.03;

/** How far it goes at a time, in mm. A hinge only turns in steps that are smaller than the play of its pin */
const STEPS = [1.5, 0.4, 0.12];

/** Where a small move ends, how much deeper that is, how far it went, and what it has to sink for that */
type Hop = { move: Move; gain: number; cost: number; toll: number };

/**
 * How far the places that a body rests on slide along with a small move, on average. Something that turns on the spot rubs there and
 * not at its rim, so a thread holds a lid by its slope at its own radius
 */
function slipOf(body: Body, at: Move, still: Still, way: Vec, move: Move): number | undefined {
  const turned = [...at.slice(0, 3), [0, 0, 0]] as unknown as Move;
  const below = [...surfacePoints(body.triangles, 4000)].map(({ point, out }) => ({ p: place(at, point), out: place(turned, out) })).filter(({ out }) => dot(out, way) > 0.1);
  // an edge or a corner has no surface right at the place where it rests, so then it looks around it
  for (const near of [0.06, 0.15, 0.4, 1]) {
    const rests = below.filter(({ p, out }) => { const there = add(p, scale(out, near)); return still.some(({ tree }) => tree.depth(there) > 0); });
    if (rests.length < 3) continue;
    return rests.reduce((sum, { p }) => { const by = sub(place(move, p), p); return sum + length(sub(by, scale(way, dot(by, way)))); }, 0) / rests.length;
  }
  return undefined;
}

/**
 * How far a body moves until it lies still, or `most` if it goes on. `down` is the way of its weight. `opens` is how a lid is said to
 * open, which it does first of all if nothing holds it
 */
export function driftOf(body: Body, at: Move, still: Still, down: Vec, most: number, opens?: Step): { far: number; move: Move } {
  const way = unit(down), side = unit(cross(way, Math.abs(way[0]) < 0.6 ? [1, 0, 0] : [0, 1, 0])), other = cross(way, side);
  const middle = (m: Move) => place(m, body.middle), start = middle(at);
  /** How far a body reaches down from its middle */
  const lowest = (m: Move) => {
    const [x, y, z] = undo(m).slice(0, 3).map((row) => dot(row as Vec, way)), t = body.triangles;
    let deep = -Infinity;
    for (let i = 0; i < t.length; i += 3) deep = Math.max(deep, x * t[i] + y * t[i + 1] + z * t[i + 2]);
    return deep - (x * body.middle[0] + y * body.middle[1] + z * body.middle[2]);
  };
  const free = (m: Move) => roomAt(body, m, still, FILM, FILM / 2) > FILM / 2;
  const fall = (from: Move, far: number) => slideOf(body, from, still, way, far);
  // what touches a wall would seem to stick to it, so it starts a hair away from it if there is room
  const begin = free(at) ? at : roomiest(body, at, still, 5 * FILM, 0.5).move;
  let now = then(begin, shift(...scale(way, fall(begin, most + 1))));
  // shaking lifts as far as there is room above
  const roomAbove = () => [HOP, HOP / 4].find((h) => free(then(now, shift(...scale(way, -h))))) ?? 0;
  let up = roomAbove();
  /** Lifts a body a little, moves it once or more often and lets it fall. Tells how much deeper it lies then, if that is worth its `toll` */
  const hop = (move: (lifted: Move) => Move, cost: number, toll: number | (() => number), times = 1): Hop | undefined => {
    let there = then(now, shift(...scale(way, -up)));
    // every stop on the way has to be free, or it would jump through walls
    for (let i = 0; i < times; i++) { there = move(there); if (!free(there)) return undefined; }
    const deep = fall(there, up + 4), landed = then(there, shift(...scale(way, deep)));
    const gain = dot(way, sub(middle(landed), middle(now))), across = length(sub(middle(landed), middle(now)));
    if (gain <= 0.004) return undefined;
    // what slides also pays for the way of its middle, and what rolls does so at its lower price
    const least = typeof toll === "number" ? toll : toll(), whole = Math.max(times * least, (least / cost) * across);
    return gain > whole ? { move: landed, gain, cost, toll: least } : undefined;
  };
  /** What a turn on the spot costs, which slides on whatever the body rests on */
  const rubs = (move: Move, size: number) => () => FRICTION * (slipOf(body, now, still, way, move) ?? size);
  let last: { by: Move; cost: number; toll: number } | undefined;
  for (let turns = 0; turns < 150; turns++) {
    const far = length(sub(middle(now), start));
    if (far >= most) return { far: most, move: now };
    let best: Hop | undefined;
    // what went well goes on, and further each time. A step of a lid on its hinge is a turn around the hinge, so this swings it on
    if (last) {
      const { by, cost, toll } = last, times = Math.min(12, Math.max(1, Math.round(1.5 / cost))) * 2;
      const next = hop((m) => then(m, by), cost, toll, times) ?? hop((m) => then(m, by), cost, toll);
      if (next) { now = next.move; up = roomAbove(); continue; }
    }
    const offer = (next: Hop | undefined) => { if (next && (!best || next.gain > best.gain)) best = next; };
    for (const size of STEPS) {
      if (opens && opens.length > 0) { const by = opens.at(Math.min(1, size / opens.length)); offer(hop((m) => then(m, by), size, opens.degrees && opens.rise ? rubs(by, size) : (opens.degrees ? ROLLING : FRICTION) * size)); }
      for (let k = 0; k < 12; k++) {
        const a = (k * Math.PI) / 6, by = add(scale(side, size * Math.cos(a)), scale(other, size * Math.sin(a)));
        offer(hop((m) => then(m, shift(...by)), size, FRICTION * size));
      }
      // it turns around its middle, and tips around its foot when it stands with its back to a wall
      const degrees = ((size / body.reach) * 180) / Math.PI, about = middle(now), foot = add(about, scale(way, lowest(now)));
      for (let k = 0; k < 16; k++) {
        const a = (k * Math.PI) / 4, axis = add(scale(side, Math.cos(a)), scale(other, Math.sin(a)));
        offer(hop((m) => then(m, turn(axis, degrees, k < 8 ? about : foot)), size, ROLLING * size));
      }
      // and it turns on the spot, as a lid does that runs down its thread
      for (const by of [turn(way, degrees, about), turn(way, -degrees, about)]) offer(hop((m) => then(m, by), size, rubs(by, size)));
      if (best) break;
    }
    if (!best) { if (!last) break; last = undefined; continue; }
    last = { by: then(undo(now), best.move), cost: best.cost, toll: best.toll };
    now = best.move;
    up = roomAbove();
  }
  return { far: length(sub(middle(now), start)), move: now };
}

/** Down, tilted by some degrees to each of `count` sides */
export const tilted = (degrees: number, count: number): Vec[] => Array.from({ length: count }, (_, k): Vec => {
  const a = (2 * Math.PI * k) / count, t = (degrees * Math.PI) / 180;
  return [Math.sin(t) * Math.cos(a), Math.sin(t) * Math.sin(a), -Math.cos(t)];
});
export const EVERY_WAY: Vec[] = [[0, 0, -1], [0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]];
