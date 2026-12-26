// What the page of the 3D viewer computes without a screen. `cargo test` runs it where there is a Node

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";

const file = fileURLToPath(new URL("../src/viewer/state.js", import.meta.url));
const FCAD = new Function(`${readFileSync(file, "utf8")}\nreturn FCAD;`)();

const near = (one, other) => {
  assert.equal(one.length, other.length);
  one.forEach((value, i) => assert.ok(Math.abs(value - other[i]) < 1e-6, `${one} is not ${other}`));
};

const crank = {
  kind: "motion", name: "crank", unit: "deg", from: 0, to: 90,
  movers: [{ parts: [1, 2], moves: [{ turn: { through: [10, 0, 0], axis: [0, 0, 1], ratio: 1 } }] }]
};
const order = {
  kind: "assembly", name: "Assembly order",
  steps: [
    { name: "inner", parts: [1], toward: [0, 0, -1], distance: 40 },
    { name: "lid", parts: [2], toward: [0, 0, -1], distance: 20 }
  ]
};

test("names behind the # split at the commas before they are decoded", () => {
  const own = FCAD.readHash("#hide=lid%2C%20left,base&ghost=a%26b,c%3Dd");
  assert.deepEqual(own.hide, ["lid, left", "base"]);
  assert.deepEqual(own.ghost, ["a&b", "c=d"]);
});

test("what the page writes behind the # is what it reads", () => {
  const names = ["lid, left", "base", "50%", "a&b=c#d", "größe"];
  const own = {
    mode: "plate", plate: 3, look: "front", up: "y", explode: 42.5,
    cut: { axis: 1, keeps: "+", percent: 30 }, track: { number: 2, percent: 12.5 }, hide: names, ghost: ["x,y"]
  };
  assert.deepEqual(FCAD.readHash(FCAD.writeHash(own)), own);
  assert.equal(FCAD.writeHash({ mode: "assembled", look: "iso", up: "z", explode: 0, hide: [], ghost: [] }), "");
});

test("old positions and fractions stay distinct from playback percentages", () => {
  const old = FCAD.readHash("#cut=z:12&explode=0.4&hide=lid&hide=base");
  assert.deepEqual(old, { cut: { axis: 2, at: 12 }, explode: 40, hide: ["lid", "base"] });
  const percent = FCAD.readHash("#cut=z:12%&explode=0.4%&track=1:25");
  assert.deepEqual(percent, { cut: { axis: 2, keeps: null, percent: 12 }, explode: 0.4, track: { number: 1, percent: 25 } });
  for (const state of [old, percent]) assert.deepEqual(FCAD.readHash(FCAD.writeHash(state)), state);
});

test("an address that makes no sense changes nothing", () => {
  assert.deepEqual(FCAD.readHash(""), {});
  assert.deepEqual(FCAD.readHash("#view=nowhere&cut=w:3&cut=x:much&explode=lots&up=x&track=0&what&=5"), {});
  assert.deepEqual(FCAD.readHash("#hide=100%"), { hide: ["100%"] });
  assert.deepEqual(FCAD.readHash("#cut=z&explode=900"), { cut: { axis: 2, keeps: null, percent: 50 }, explode: 100 });
});

test("a part turns around its own axis, and all pieces of it do", () => {
  const start = FCAD.placesAt(crank, 0);
  near(start[1], FCAD.identity());
  const end = FCAD.placesAt(crank, 1);
  near(FCAD.pointAt(end[1], [15, 0, 3]), [10, 5, 3]);
  assert.deepEqual(end[1], end[2]);
  assert.equal(end[0], undefined);
  assert.equal(FCAD.toldAt(crank, 0.5), "45°");
});

test("moves go one after the other", () => {
  const screw = {
    ...crank, movers: [{ parts: [0], moves: [
      { slide: { along: [1, 0, 0], ratio: 0.1 } }, { turn: { through: [0, 0, 0], axis: [0, 0, 1], ratio: 1 } }
    ] }]
  };
  near(FCAD.pointAt(FCAD.placesAt(screw, 1)[0], [1, 0, 0]), [0, 10, 0]);
});

test("a path goes through its places, and evenly between them, whichever way the drive goes", () => {
  const quarter = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 4, 0, 0, 1];
  const places = [{ at: 0, mat: FCAD.identity() }, { at: 10, mat: quarter }];
  const there = { ...crank, unit: "mm", from: 0, to: 10, movers: [{ parts: [0], path: { middle: [0, 0, 0], places } }] };
  const back = { ...there, from: 10, to: 0, movers: [{ parts: [0], path: { middle: [0, 0, 0], places: [...places].reverse() } }] };
  near(FCAD.placesAt(there, 1)[0], quarter);
  near(FCAD.placesAt(back, 0)[0], quarter);
  for (const track of [there, back]) {
    const mid = FCAD.placesAt(track, 0.5)[0];
    near(FCAD.pointAt(mid, [0, 0, 0]), [2, 0, 0]);
    near(FCAD.pointAt(mid, [1, 0, 0]), [2 + Math.SQRT1_2, Math.SQRT1_2, 0]);
  }
  assert.equal(FCAD.toldAt(there, 0.25), "2.5 mm");
});

test("places at one and the same value of the drive never lose a part", () => {
  const moved = (x) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, 0, 0, 1];
  const along = (from, to, ...places) =>
    ({ ...crank, unit: "mm", from, to, movers: [{ parts: [0], path: { middle: [0, 0, 0], places } }] });
  const at = (at, x) => ({ at, mat: moved(x) });
  const x = (track, time) => {
    const mat = FCAD.placesAt(track, time)[0];
    assert.ok(mat.every(Number.isFinite), `${mat}`);
    return mat[12];
  };
  const doubled = along(0, 2, at(0, 0), at(0, 1), at(1, 3), at(1, 4), at(2, 6), at(2, 7));
  near([0, 0.25, 0.5, 0.75, 1].map((time) => x(doubled, time)), [0, 2, 3, 5, 6]);
  const back = along(2, 0, at(2, 7), at(2, 6), at(1, 4), at(1, 3), at(0, 1), at(0, 0));
  [0, 0.25, 0.5, 0.75, 1].forEach((time) => x(back, time));
  // a range that is too short to tell its ends apart, and a path of one place
  near([0, 0.5, 1].map((time) => x(along(1, 1 + 1e-9, at(1, 2), at(1, 2)), time)), [2, 2, 2]);
  assert.equal(x(along(0, 1, at(0, 5)), 0.5), 5);
});

test("a drive that goes nowhere is at home only at 0", () => {
  assert.equal(FCAD.homeOf({ ...crank, from: 0, to: 0 }), 0);
  assert.equal(FCAD.homeOf({ ...crank, from: 5, to: 5 }), null);
});

test("parts go in one after the other, each along its own way", () => {
  const heights = (time) => [1, 2].map((part) => FCAD.placesAt(order, time)[part][14]);
  near(heights(0), [40, 32]);
  near(heights(0.5), [20, 26]);
  near(heights(1), [0, 20]);
  near(heights(1.5), [0, 10]);
  near(heights(2), [0, 0]);
  assert.equal(FCAD.toldAt(order, 0), "Step 1/2 · inner");
  assert.equal(FCAD.toldAt(order, 1), "Step 2/2 · lid");
  assert.equal(FCAD.toldAt(order, 2), "Assembled");
});

test("a motion comes back, a whole turn goes on, and an assembly ends", () => {
  const back = FCAD.advance(crank, 0.9, 1, 1);
  near([back.time, back.way], [0.85, -1]);
  const on = FCAD.advance({ ...crank, to: 720 }, 0.9, 1, 1);
  near([on.time, on.way], [0.15, 1]);
  assert.deepEqual(FCAD.advance(order, 1.9, 1, 1), { time: 2, way: 1, ends: true });
  assert.equal(FCAD.homeOf({ ...crank, from: -30, to: 90 }), 0.25);
  assert.equal(FCAD.homeOf({ ...crank, from: 30, to: 90 }), null);
  assert.equal(FCAD.homeOf(order), 2);
});

test("a camera for Y up turns the whole view, and a ghost shows only its creases", () => {
  assert.deepEqual(FCAD.oriented([1, 2, 3], "z"), [1, 2, 3]);
  near(FCAD.oriented([0, 0, 1], "y"), [0, 1, 0]);
  near(FCAD.oriented([0, -1, 0], "y"), [0, 0, 1]);
  // two triangles of one square share the edge from 0 to 2
  const edges = FCAD.creases([0, 1, 2, 0, 2, 3]);
  assert.equal(edges.length, 8);
  assert.ok(!edges.some((own, i) => i % 2 === 0 && own === 0 && edges[i + 1] === 2));
});
