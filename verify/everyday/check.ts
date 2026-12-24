// checks an answer to an everyday request
// node check.ts REQUEST FOLDER [--no-slice] [--json] [--more FOLDER]
import { Springy, type Detail } from "./spring.ts";
import { roomiest, biteOf, Body, driftOf, EVERY_WAY, FRICTION, middleOf, pullOf, roomAt, rubbingOf, SNUG, undo, WAYS, type Still } from "./hold.ts";
import { isGone, outOf } from "./places.ts";
import { airUnder, bedArea, LAYERS, LINES, SLIT, slits, thinWalls } from "./prints.ts";
import { strainOf, tipOf, touchOf } from "./sturdy.ts";
import { away, readScene, Unreadable, type Outcome, type Part, type Real, type Scene } from "./scene.ts";
import { gapBetween } from "../ladder/gap.ts";
import { boundsOf, moved, volumeOf, type Solid, type Tree } from "../ladder/mesh.ts";
import { place, scale, shift, STILL, then, type Move, type Vec } from "../ladder/vec.ts";
import { requestsOf } from "./requests/index.ts";
import type { Rule } from "./request.ts";
import { block, together } from "./shapes.ts";
import { sliceOf } from "./slice.ts";

const n = (x: number) => String(Number(x.toFixed(2)));
const spot = (p?: readonly number[]) => (p ? ` at ${p.map((x) => x.toFixed(0)).join(" ")}` : "");

/** A thing needs this much room on every side, as printers are off by about that much */
const ROOM = 0.1;
/** The flat facets of a round hole lie inside the circle that somebody drew by up to about this much, which is no fault of the fit */
const FACETS = 0.025;
/** Pieces that go together need less, since a tight lid is no fault */
const TIGHT = 0.05;
/** So much surface has to rub before a piece holds by friction, in mm² */
const RUBS = 10;
/** Two pieces that run into each other by more than this do not snap past each other, in mm */
const SNAPS = 3;
/**
 * A pin of a hinge may run into its knuckle by this much when it is put in, in mm. That is a fixed number, since the pin has to go
 * around the wall of the knuckle and nobody says on which way, so its strain cannot be worked out
 */
const PIN = 1;
/** What a person can push or pull with both hands, in N. That is about 25 kg */
const HAND = 250;
/** To snap past something takes a moment, and for that long plastic takes twice of what it takes for years */
const MOMENT = 2;
/** The strain is off by up to about 30%, and what may well hold passes */
const DOUBT = 1.3;
/** A rough look is enough if it is this many times below or above a limit, as it is off by up to 30% */
const CLEAR = 2;
/** How hard printed plastic is to stretch, in N/mm² */
const STIFF = 3000;
/** How much more play a part has on the smallest screw than on the largest, in mm */
const SMALLER = 1;
/** Where a piece that rests on others may still settle to, in mm */
const SETTLE = 2;
/** The places in the file may be off by this much */
const NEAR = 1;
/** Plastic of 0.4 mm lines weighs about this much with a normal amount of infill, in g/mm³ */
const GRAMS = 0.0008;

type Item = Part | Real;
/** The tree of something at its place, or where a move takes it from there */
const treeOf = (item: Item, move: Move = STILL, size: "least" | "most" = "least"): Tree => {
  const all = item.kind === "piece" ? move : then(item.line.place, move), body = item.kind === "piece" ? item.body : item[size];
  return all === STILL ? body.tree : body.tree.moved(all);
};

/** Measures everything that the request asks for. A mesh with holes cannot be measured, so then the list ends early */
export function check(scene: Scene): Outcome[] {
  const { request, items, parts, reals, plates } = scene, out: Outcome[] = [];
  const say = (id: string, ok: boolean, wanted: string, measured: string) => { out.push({ id, ok, wanted, measured }); };
  const open = parts.filter((p) => p.print.openEdges > 0);
  say("mesh: closed", open.length === 0, "every edge joins two triangles", open.map((p) => `${p.name} has ${p.print.openEdges} open edges`).join(", ") || "closed");
  if (open.length) return out;
  // two bodies in one file would count as one stiff part, although nothing joins them
  if (!request.colors) for (const { name, print } of parts) { const count = clumps(print); say(`mesh: ${name} is one piece`, count === 1, "all of it hangs together", count === 1 ? "one piece" : `${count} pieces that do not touch`); }

  // the way it prints
  for (const plate of plates) {
    const { low, high } = boundsOf(plate.mesh), size = high.map((h, k) => h - low[k]);
    say(`print: ${plate.name} fits the bed`, size.every((s) => s <= 256), "at most 256 mm each way", size.map(n).join(" x "));
    if (size.some((s) => s > 600)) continue;
    const air = airUnder(new Body(plate.mesh).tree), twice = air.doubled;
    say(`mesh: ${plate.name} is clean`, twice <= 0.02, "no surfaces that overlap or are inside out", `${n(twice)} mm covered twice`);
    say(`print: ${plate.name} hangs on something`, air.area <= 3, "at most 3 mm² in the air, where a layer sticks out by more than a line over a lean of 50°, or two lines on at most 10 mm, and no bridge of 25 mm helps", `${n(air.area)} mm²${air.area ? `, first${spot(air.at)} of the print` : ""}`);
    const bed = bedArea(plate.mesh);
    say(`print: ${plate.name} sticks to the bed`, bed >= 40, "at least 40 mm² on the bed", `${n(bed)} mm²`);
    for (const part of plate.parts) {
      const thin = thinWalls(part.print);
      say(`print: walls of ${part.name}`, thin.area <= 8, `at most 8 mm² with a wall below ${LINES} mm, or a floor below ${LAYERS} mm`, thin.area ? `${n(thin.area)} mm², as thin as ${n(thin.least)}${spot(thin.at)} of the print` : "none");
    }
    const slit = request.colors ? { area: 0, least: 0, at: undefined } : slits(plate.mesh);
    say(`print: gaps of ${plate.name}`, slit.area <= 8, `at most 8 mm² with a gap below ${SLIT} mm, which sticks together`, slit.area ? `${n(slit.area)} mm², as narrow as ${n(slit.least)}${spot(slit.at)} of the print` : "none");
  }

  // the way it goes together
  const solids: Still = parts.map((p) => ({ tree: p.body.tree }));
  const rooms = new Map<string, { room: number; move: Move }>();
  for (const real of reals) {
    const wish = real.thing.room ?? ROOM, found = roomiest(real.most, real.line.place, solids, Math.max(wish, 0.3), real.thing.near ?? NEAR);
    rooms.set(real.name, found);
    const bite = found.room > 0 ? 0 : biteOf(real.most, real.line.place, solids), { squeeze } = real.thing;
    if (real.thing.springs && bite > 0) { const gives = snapOf(real, parts.map((part) => ({ item: part, at: STILL, tree: part.body.tree })), { bite, at: found.move }); say(`fit: ${real.name}`, gives.ok, SPRINGS, gives.said); continue; }
    say(`fit: ${real.name}`, squeeze === undefined ? found.room >= wish - FACETS : bite <= squeeze, squeeze === undefined ? `at least ${wish} mm of room on every side of the largest one` : `the largest one is squeezed by at most ${squeeze} mm on each side`, found.room > 0 ? `${n(found.room)} mm` : `it runs ${n(bite)} mm into the part`);
  }
  /** A screw is turned until its head sits, so the play of a small one does not count */
  const tight = (item: Item): Tree => treeOf(item, STILL, item.kind === "thing" && item.thing.into ? "most" : "least");
  const drives = (a: Item, b: Item) => a.kind === "thing" && a.thing.into?.name === b.name;
  for (const real of reals) if (real.thing.into) {
    const { name, least } = real.thing.into, into = scene.things(name)[0], tip = boundsOf(real.least.triangles).low[2];
    // how much of the middle line of the screw lies in the wall
    const deep = into.least.tree.moved(into.line.place).stretches(place(real.line.place, [0.01, 0.02, 0]), place(real.line.place, [0.01, 0.02, tip])).reduce((sum, s) => sum + (s.depth > 0 ? s.to - s.from : 0), 0);
    say(`fit: ${real.name} in the ${name}`, deep >= least, `at least ${least} mm of it are in the ${name}`, `${n(deep)} mm`);
  }
  const crowd = items.flatMap((a, i) => items.slice(i + 1).flatMap((b) => {
    if ((request.colors && a.kind === "piece" && b.kind === "piece") || drives(a, b) || drives(b, a)) return [];
    const bite = a.kind === "thing" && b.kind === "piece" || a.kind === "piece" && b.kind === "thing" ? 0 : biteOf(a.kind === "piece" ? a.body : a.least, a.kind === "piece" ? STILL : a.line.place, [{ tree: treeOf(b) }]);
    return bite > 0.05 ? [`${a.name} and ${b.name} by ${n(bite)} mm`] : [];
  }));
  // the largest ones have to fit all at once. Each may shift in its place to make room for the next
  const placed: { real: Real; tree: Tree }[] = [];
  for (const real of reals) {
    if (real.thing.fixed || real.thing.into) continue;
    const others: Still = placed, squeeze = 2 * (real.thing.squeeze ?? 0), first = rooms.get(real.name)!.move;
    let move = first, bite = biteOf(real.most, first, others);
    if (bite > 0.05 + squeeze) {
      const next = roomiest(real.most, first, [...solids, ...others], 0.1, real.thing.near ?? NEAR).move, less = biteOf(real.most, next, [...solids, ...others]);
      if (less < bite) { move = next; bite = less; }
    }
    if (bite > 0.05 + squeeze) crowd.push(`the largest ${real.name} by ${n(bite)} mm`);
    placed.push({ real, tree: real.most.tree.moved(move) });
  }
  say("fit: nothing in the same place", crowd.length === 0, "no two pieces and no two things overlap", crowd.join(", ") || "nothing does");

  /**
   * All that is there while the item with this number comes out: what is above it in place, and what is below it open or not
   * there yet. A piece below it that never comes off is in the way
   */
  const around = (index: number, size: "least" | "most" = "least", without: Item[] = []): Other[] => items.flatMap((other, i) => {
    const { out } = other.line, self = items[index];
    if (i === index || without.includes(other) || (i > index && (isGone(out) || (out.length === 0 && other.kind === "thing"))) || (self.kind === "thing" && self.thing.into?.name === other.name)) return [];
    const at = i < index ? STILL : away(other.line);
    return [{ tree: treeOf(other, at, size), item: other, at }];
  });
  for (const [i, real] of items.entries()) {
    if (real.kind !== "thing" || real.thing.fixed || real.thing.stays) continue;
    if (real.line.out.length === 0) { say(`way: ${real.name}`, false, "a way in and out", 'its line has no "out"'); continue; }
    if (real.thing.springs) {
      const start = rooms.get(real.name)!.move, still = around(i), gives = snapOf(real, still, biteAlong(real.most, start, outOf(real.line.out, 0.4), still, SNAPS));
      say(`way: ${real.name}`, gives.ok && isGone(real.line.out), `the largest one comes out, and ${SPRINGS}`, isGone(real.line.out) ? gives.said : "it is not out, as its line ends with a turn");
      continue;
    }
    const body = real.thing.leaves ? new Body(real.thing.leaves) : real.most, start = rooms.get(real.name)!.move, still = around(i);
    const met = firstMeeting(body, start, real, still), gone = isGone(real.line.out);
    say(`way: ${real.name}`, met === undefined && gone, "the largest one comes out without running into anything", met ? `it runs into something at ${met}` : gone ? "free all the way" : "it is not out, as its line ends with a turn");
  }

  // a thing above a piece in the file only comes out if that piece really comes off first
  for (const [i, part] of items.entries()) {
    if (part.kind !== "piece") continue;
    if (isGone(part.line.out)) {
      if (request.rules.some((r) => r.kind === "opens" && r.piece === part.name)) continue;
      const still = around(i, "most"), start = roomiest(part.body, STILL, still, 0.3, 0.6).move, gives = snapOf(part, still, biteAlong(part.body, start, outOf(part.line.out, 0.4), still, SNAPS));
      say(`way: ${part.name}`, gives.ok, `it comes off, and ${SPRINGS}`, gives.said);
      continue;
    }
    // what stays or hangs on a hinge does not say how it got there, so any straight way will do, from its place or from where it ends
    const own = plates.find((p) => p.parts.includes(part))!, there = items.slice(0, i).filter((other) => other.kind === "thing" || !own.parts.includes(other));
    if (!there.some((other) => other.kind === "piece")) continue;
    const still = there.map((other) => ({ tree: treeOf(other) })), starts = [STILL, away(part.line)].map((from) => roomiest(part.body, from, still, 0.3, 0.6).move);
    const fits = starts.some((start) => WAYS.some((way) => biteAlong(part.body, start, straight(way), still, PIN).bite <= PIN));
    say(`way: ${part.name}`, fits, `it can be put to its place on some straight way, and snaps over at most ${PIN} mm`, fits ? "it can" : "it is locked in, and does not print together with the rest");
  }

  for (const rule of request.rules) for (const outcome of judged(rule)) out.push(outcome);
  return out;

  /** The names of pieces that move by more than `most` mm while everything else stands still, so that nothing connects them */
  function unattached(some: Part[], floor: Still, ways: Vec[], most: number): string[] {
    return parts.length < 2 ? [] : some.filter((part) => {
      const still = [...floor, ...items.filter((i) => i !== part).map((i) => ({ tree: tight(i) }))];
      return ways.some((way) => driftOf(part.body, STILL, still, way, most + 0.5).far > most);
    }).map((p) => p.name);
  }

  function judged(rule: Rule): Outcome[] {
    const about = (ok: boolean, wanted: string, measured: string, name = ""): Outcome => ({ id: `${rule.kind === "own" ? "own" : rule.kind}: ${rule.id}${name}`, ok, wanted, measured });
    switch (rule.kind) {
      case "held": {
        const some = items.filter((i) => i.name === rule.what || (i.kind === "thing" && i.thing.name === rule.what));
        return some.map((item) => {
          const still = items.filter((i) => i !== item).map((i) => ({ tree: treeOf(i) }));
          const [body, start] = item.kind === "piece" ? [item.body, STILL] : [item.least, rooms.get(item.name)!.move];
          const ways = rule.along ? rule.ways.map((way): Vec => place([...item.line.place.slice(0, 3), [0, 0, 0]] as unknown as Move, way)) : rule.ways;
          const far = Math.max(...ways.map((way) => driftOf(body, start, still, way, rule.most + 0.5).far));
          return about(far <= rule.most, `${item.name} moves by at most ${rule.most} mm, whichever of ${rule.ways.length} ways its weight pulls`, far > rule.most ? "it falls out" : `${n(far)} mm`, item.name === rule.what ? "" : `, ${item.name}`);
        });
      }
      case "mounted": {
        const fixed = items.filter((i) => rule.on.includes(i.kind === "thing" ? i.thing.name : i.name)), loose = items.filter((i) => !fixed.includes(i));
        const body = heap(loose), far = Math.max(...rule.ways.map((way) => driftOf(body, STILL, fixed.map((i) => ({ tree: tight(i) })), way, rule.most + 0.5).far));
        // a small head may slip through a hole that stops a large one. It sinks in deeper, so that the part gets some more play
        const driven = fixed.some((i) => i.kind === "thing" && i.thing.into), small = driven && far <= rule.most ? Math.max(...rule.ways.map((way) => driftOf(body, STILL, fixed.map((i) => ({ tree: treeOf(i) })), way, rule.most + SMALLER + 0.5).far)) : 0;
        if (small > rule.most + SMALLER) return [about(false, `everything moves by at most ${rule.most + SMALLER} mm on ${rule.on.join(" and ")} with the smallest head`, "it slips over the smallest head")];
        // as one body it hides a piece that nothing connects to the others
        const alone = far > rule.most ? [] : unattached(loose.filter((i) => i.kind === "piece"), [], rule.ways, rule.most);
        return [about(far <= rule.most && alone.length === 0, `everything moves by at most ${rule.most} mm on ${rule.on.join(" and ")}, and so does each piece alone`, far > rule.most ? "it falls off" : alone.length ? `nothing holds ${alone.join(", ")}` : `${n(far)} mm`)];
      }
      case "opens": {
        const part = scene.part(rule.piece), { out: steps } = part.line;
        if (steps.length === 0) return [about(false, `${rule.piece} opens`, 'its line has no "out"')];
        const angle = steps.reduce((sum, s) => sum + Math.abs(s.degrees), 0), index = items.indexOf(part), still = around(index, "most");
        // what springs onto a thing has no room there, and that is no fault. Everything else still needs its room
        const soft = reals.filter((r) => r.thing.squeeze !== undefined || r.thing.springs), squeeze = Math.max(0, ...soft.map((r) => r.thing.squeeze ?? SNAPS)), rest = roomiest(part.body, STILL, still, 0.3, 0.6);
        const room = soft.length ? roomiest(part.body, STILL, around(index, "most", soft), 0.3, 0.6).room : rest.room, grip = rest.room > 0 ? 0 : biteOf(part.body, rest.move, still);
        const free = room >= TIGHT && grip <= squeeze, met = free ? biteAlong(part.body, rest.move, outOf(steps, 0.4), still, SNAPS) : { bite: 0, at: STILL };
        // a soft thing gives way by itself, and it is squeezed no more than it may be
        const gives = snapOf(part, still.filter(({ item }) => item.kind === "piece" || !item.thing.squeeze || met.bite > squeeze), met), ok = free && gives.ok && angle >= (rule.degrees ?? 0);
        return [about(ok, `${rule.piece} has at least ${TIGHT} mm of room and opens${rule.degrees ? ` by at least ${rule.degrees}°` : ""}, and ${SPRINGS}`,
          !free ? "it is stuck" : `${grip ? `it grips by ${n(grip)} mm` : `${n(rest.room)} mm of room`}, ${gives.said}${rule.degrees ? `, ${n(angle)}°` : ""}`)];
      }
      case "shut": {
        const part = scene.part(rule.piece), still = items.filter((i) => i !== part).map((i) => ({ tree: treeOf(i) })), rest = roomiest(part.body, STILL, still, 0.3, 0.6);
        const far = Math.max(...EVERY_WAY.map((way) => driftOf(part.body, rest.move, still, way, rule.most + 0.5, part.line.out[0]).far));
        const rubs = far > rule.most && part.line.out.length ? rubbingOf(part.body, rest.move, still, part.line.out[0].at) : 0;
        return [about(far <= rule.most || rubs >= RUBS, `${rule.piece} moves by at most ${rule.most} mm whichever way is down, or rubs along at least ${RUBS} mm² with ${SNUG} mm of room or less when it opens`, far > rule.most ? `it falls off, and ${n(rubs)} mm² rub` : `${n(far)} mm`)];
      }
      case "joined": {
        const part = scene.part(rule.piece), still = around(items.indexOf(part)), open = away(part.line);
        const lost = WAYS.filter((way) => pullOf(part.body, open, still, [way], 5) >= 5);
        return [about(lost.length === 0, `${rule.piece} is open, and nobody can pull it off straight by 5 mm in any of ${WAYS.length} ways`, lost.length ? `it comes off in ${lost.length} ways` : "it stays on")];
      }
      case "stands": {
        const body = heap([...parts, ...reals.filter((r) => rule.with.includes(r.thing.name))]), whole = scene.whole(), tip = tipOf(whole, body.middle), { low, high } = boundsOf(whole);
        const floor = new Body(block([low[0] - 50, low[1] - 50, low[2] - 5], [high[0] + 50, high[1] + 50, low[2]])).tree, alone = unattached(parts, [{ tree: floor }], [[0, 0, -1]], SETTLE);
        return [about(tip >= rule.degrees && alone.length === 0, `it can be tilted by ${rule.degrees}° before it falls over, and no piece hangs in the air`, alone.length ? `nothing holds ${alone.join(", ")}` : `${n(tip)}°`)];
      }
      case "carries": {
        const fixed = items.filter((i) => rule.on.includes(i.kind === "thing" ? i.thing.name : i.name)), whole = scene.whole();
        return scene.things(rule.thing).map((real) => {
          const load = place(real.line.place, real.least.middle), body = heap(items.filter((i) => !fixed.includes(i)));
          // under its load the part sinks onto what holds it, and there it is held
          const { move } = driftOf(body, STILL, fixed.map((i) => ({ tree: tight(i) })), [0, 0, -1], 5);
          const holders = fixed.map(tight), hold = touchOf(moved(whole, move), holders, 0.1);
          if (!hold) return about(false, `it carries ${rule.newtons} N`, `nothing of the part touches ${rule.on.join(" or ")}`);
          const parts_ = parts.map((part) => strainOf(part.body.tree, load, hold, holders, rule.newtons, upOf(part))), worst = parts_.reduce((a, b) => (b.used > a.used ? b : a));
          return about(worst.used <= 1, `${rule.newtons} N at ${real.name} take at most all of the strength that solid cuts have`, `${n(worst.used * 100)}%, weakest${spot(worst.at)}`, scene.things(rule.thing).length > 1 ? `, ${real.name}` : "");
        });
      }
      case "own": { const { ok, measured } = rule.look(scene); return [about(ok, rule.wanted, measured)]; }
    }
  }

  /** Several items as one stiff body, with the middle of their mass */
  function heap(some: Item[]): Body {
    let whole = 0, sum: Vec = [0, 0, 0];
    const meshes = some.map((item) => {
      const mesh = item.kind === "piece" ? item.body.triangles : moved(item.least.triangles, item.line.place);
      const grams = item.kind === "piece" ? volumeOf(mesh) * GRAMS : (item.thing.grams ?? 0), middle = middleOf(mesh);
      whole += grams;
      sum = sum.map((s, k) => s + middle[k] * grams) as Vec;
      return mesh;
    });
    return new Body(together(...meshes), sum.map((s) => s / whole) as Vec);
  }
}

/** The way that is up in the printer, for a piece in use */
const upOf = ({ line }: Part): Vec => [line.place[0][2], line.place[1][2], line.place[2][2]];

/** Straight on for 60 mm */
function* straight(way: Vec): Generator<Move> { for (let far = 0.5; far <= 60; far += far < 10 ? 0.5 : 2) yield shift(...scale(way, far)); }

/** How many parts of a mesh do not even touch each other */
function clumps({ bodies }: Solid): number {
  const left = [...bodies];
  let count = 0;
  while (left.length) {
    count++;
    for (const next = [left.pop()!]; next.length; ) {
      const { tree } = next.pop()!;
      for (let i = left.length - 1; i >= 0; i--) if (gapBetween(tree, left[i].tree, 0.05) <= 0.01) next.push(...left.splice(i, 1));
    }
  }
  return count;
}

/** How deep a body runs into something on a way, in mm, and where. It stops looking when that is more than `enough` */
function biteAlong(body: Body, start: Move, way: Iterable<Move>, still: Still, enough: number): Met {
  let met: Met = { bite: 0, at: start }, last = start;
  for (const move of way) {
    const now = then(start, move);
    if (roomAt(body, now, still, 1e-3) === 0) { const deep = biteOf(body, now, still); if (deep > met.bite) met = { bite: deep, at: now, goes: then(undo(last), now) }; }
    last = now;
    if (met.bite > enough) break;
  }
  return met;
}

/** Where a body runs into something, how deep, and its small move to there */
type Met = { bite: number; at: Move; goes?: Move };
/** Something that another item runs into, and how far it is from its place */
type Other = { tree: Tree; item: Item; at: Move };
const SPRINGS = `whatever has to spring open for that takes no more than the plastic does, and a push of at most ${HAND} N`;
/** The parts as springs, which take a while to work out */
const springs = { rough: new WeakMap<Part, Springy>(), fine: new WeakMap<Part, Springy>() };
const springOf = (part: Part, detail: Detail): Springy => {
  let spring = springs[detail].get(part);
  if (!spring) springs[detail].set(part, spring = new Springy(part.body.triangles, part.body.tree, part.print.bodies.reduce((sum, b) => sum + b.volume, 0), upOf(part), detail));
  return spring;
};
/** Whether plastic can give way where an item runs into others, for a moment if it is on its way and else for good. Things are hard, and two pieces share it by their stiffness */
function snapOf(item: Item, others: Other[], { bite, at, goes }: Met): { ok: boolean; said: string } {
  // less than what a printer is off by is no snap
  if (bite <= 0.02) return { ok: true, said: "free all the way" };
  if (bite > SNAPS) return { ok: false, said: `it runs into something by ${n(bite)} mm` };
  const body = item.kind === "piece" ? item.body : item.most, met = others.filter((o) => (item.kind === "piece" || o.item.kind === "piece") && biteOf(body, at, [o]) > 0.02);
  /** The strain as a share of what the plastic takes, and the push in N. Nothing if it cannot get out of the way */
  const bend = (detail: Detail): { used: number; push: number } | undefined => {
    const own = item.kind === "piece" ? springOf(item, detail).clear(at, met.map((o) => o.tree), goes) : undefined;
    const theirs = met.flatMap((o) => (o.item.kind === "piece" ? [springOf(o.item, detail).clear(STILL, [body.tree.moved(then(at, undo(o.at)))], goes && then(o.at, goes, undo(o.at)))] : []));
    if ([own, ...theirs].some((bent) => bent?.used === Infinity)) return undefined;
    let used = 0, force = 0;
    if (own && theirs.length === 0) { used = own.used; force = own.force; }
    for (const other of theirs) {
      // the softer one gives way more, since both push equally hard
      const share = own && own.force + other.force > 0 ? own.force / (own.force + other.force) : 1;
      used = Math.max(used, other.used * share, own ? own.used * (1 - share) : 0);
      force = Math.max(force, other.force * share);
    }
    return { used: goes ? used / MOMENT : used, push: force * STIFF * FRICTION };
  };
  const rough = bend("rough"), most = rough && Math.max(rough.used / DOUBT, rough.push / HAND);
  const bent = most !== undefined && most > 1 / CLEAR && most < CLEAR ? bend("fine") : rough;
  if (!bent) return { ok: false, said: "it runs right into something" };
  const { used, push } = bent;
  return { ok: used <= DOUBT && push <= HAND, said: `it has to give way by ${n(bite)} mm, which takes ${(used * 100).toFixed(0)}% of what the plastic does and a push of at least ${push.toFixed(0)} N` };
}

/** Where the middle of a thing is when it runs into something on its way out, if it does */
function firstMeeting(body: Body, start: Move, real: Real, still: Still): string | undefined {
  // the line says how to leave the place in the file, and the roomiest place is close to it
  for (const move of outOf(real.line.out, 0.5)) { const now = then(start, move); if (roomAt(body, now, still, 1e-3) === 0) return place(now, body.middle).map((x) => x.toFixed(0)).join(" "); }
  return undefined;
}

if (import.meta.main) {
  const args = process.argv.slice(2), more = args.indexOf("--more"), extra = more >= 0 ? args.splice(more, 2)[1] : undefined;
  const flags = args.filter((a) => a.startsWith("--")), [id, folder, rest] = args.filter((a) => !a.startsWith("--")), strange = flags.find((f) => f !== "--json" && f !== "--no-slice");
  if (!id || !folder || rest || strange || (more >= 0 && !extra)) {
    console.error(`${strange ? `unknown option ${strange}\n` : ""}usage: node check.ts REQUEST FOLDER [--no-slice] [--json] [--more FOLDER]`);
    process.exit(2);
  }
  const requests = await requestsOf(extra), request = requests.find((r) => r.id === id), json = flags.includes("--json");
  if (!request) { console.error(`no request "${id}", only ${requests.map((r) => r.id).join(", ")}`); process.exit(2); }
  try {
    const scene = readScene(request, folder, () => readScene(requests.find((r) => r.id === request.after)!, `${folder}/../${request.after}`)), facts = check(scene);
    if (!flags.includes("--no-slice") && facts.length > 1) facts.push(...await sliceOf(scene));
    const failed = facts.filter((f) => !f.ok).length;
    if (json) console.log(JSON.stringify({ request: id, facts, sliced: !flags.includes("--no-slice") }));
    else {
      for (const f of facts) console.log(`${f.ok ? "ok  " : "FAIL"} ${f.id}\n       wanted   ${f.wanted}\n       measured ${f.measured}`);
      console.log(failed ? `${failed} of ${facts.length} facts failed` : `all ${facts.length} facts hold`);
    }
    process.exitCode = failed ? 1 : 0;
  } catch (error) {
    if (!(error instanceof Unreadable)) throw error;
    if (json) console.log(JSON.stringify({ request: id, unreadable: error.message }));
    else console.log(`unreadable: ${error.message}`);
    process.exitCode = 1;
  }
}
