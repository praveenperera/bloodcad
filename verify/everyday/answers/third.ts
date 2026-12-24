// answers to the rest: a knob, a pin, a jar, organizers and signs
import { block, common, cone, cut, join, lathe, prism, prismY, prismX, ridge, rod, slide, spin, type Shape } from "../../ladder/models/kit.ts";
import { answer } from "./answer.ts";

const knob = answer<"round" | "through" | "thick" | "small">({
  request: "drawer-knob",
  make: (flaw) => {
    const wide = flaw === "small" ? 9.5 : 15, half = flaw === "round" ? 4.2 : 3.65, high = flaw === "thick" ? 3 : 3.6;
    const body = lathe([[0, 0], [9, 0], [9, 12], [wide, 12 + wide - 9], [wide, 24], [0, 24]]);
    const pocket = flaw === "through" ? block([-half, -4.3, -1], [half, 4.3, 5 + high]) : block([-half, -4.3, 5], [half, 20, 5 + high]);
    return { pieces: { knob: cut(body, rod(2.3, 15, [0, 0, -1]), pocket) }, places: `knob: turn x 90\nnut: move 0 0 5.2, turn x 90, out move ${flaw === "through" ? "0 40 0" : "0 0 40"}\ndrawer:` };
  },
  flaws: {
    round: { what: "the slot for the nut is so wide that the nut turns in it", caughtBy: ["own: the nut does not turn along"] },
    through: { what: "the nut goes in from the back, and comes out again when somebody pulls", caughtBy: ["own: the nut stays when the knob is pulled"] },
    thick: { what: "the slot is thinner than the nut", caughtBy: ["fit: nut", "way: nut"] },
    small: { what: "the knob is only 19 mm wide", caughtBy: ["own: a hand can grip it"] },
  },
});

const pin = answer<"thick" | "plain" | "short" | "upright" | "flush">({
  request: "shelf-pin",
  make: (flaw) => {
    const r = flaw === "thick" ? 2.5 : 2.35, long = flaw === "short" ? 1 : flaw === "flush" ? 11 : 10, sides = [block([-20, 1.9, -5], [20, 5, 5]), block([-20, -5, -5], [20, -1.9, 5])];
    const peg = cut(rod(r, long + 1, [-long, 0, 0], [1, 0, 0]), ...sides);
    // the arm goes down along the side of the cabinet, which takes the weight off the peg
    const arm = flaw === "plain" ? cut(rod(r, 13, [0, 0, 0], [1, 0, 0]), ...sides) : slide(spin(prism([[0, r], [13, r], [13, r - 4], [5.5, r - 12], [5.5, -24], [0, -24]].reverse() as [number, number][], 0, 7.9), 90, [1, 0, 0]), 0, 6, 0);
    const whole = flaw === "flush" ? peg : join(peg, arm);
    return { pieces: { pin: flaw === "upright" ? spin(whole, -90, [0, 1, 0]) : spin(whole, 90, [1, 0, 0]) }, places: `side:\npin: turn ${flaw === "upright" ? "y 90" : "x -90"}, out move 30 0 0\nshelf: move 0 0 ${r + 0.05}, out move 0 0 20` };
  },
  flaws: {
    thick: { what: "the peg is as wide as the hole", caughtBy: ["fit: side", "opens: goes into the hole"] },
    plain: { what: "a plain peg of 4.7 mm bends under books", caughtBy: ["carries: is strong enough"] },
    short: { what: "the peg goes only 1 mm into the hole", caughtBy: ["mounted: stays in the hole", "carries: is strong enough"] },
    flush: { what: "it ends in the hole, so nothing carries the shelf", caughtBy: ["own: holds the shelf", "print: pin sticks to the bed"] },
    upright: { what: "it prints standing on its peg, so that the arm starts in the air", caughtBy: ["print: pin hangs on something", "print: pin sticks to the bed"] },
  },
});

const jar = answer<"smooth" | "tight" | "small" | "thin">({
  request: "screw-jar",
  make: (flaw) => {
    const rest = flaw === "smooth" ? 44.2 : 44.4, room = flaw === "tight" ? 0.02 : 0.3, inner = flaw === "small" ? 16.5 : 18, wall = 20, bore = wall + 1.2 + room;
    const thread = { pitch: 4, height: 7, depth: 1.2, root: 3.2, crest: 0.8 };
    const body = cut(rod(wall, 42), rod(inner, 60, [0, 0, 2])), cap = cut(rod(flaw === "thin" ? bore + 0.45 : 24, 14, [0, 0, 30.4]), rod(bore, 12, [0, 0, 30.2]));
    const lid = flaw === "smooth" ? cap : join(cap, ridge({ ...thread, radius: bore, inward: true, from: 34 }));
    return { pieces: { jar: flaw === "smooth" ? body : join(body, ridge({ ...thread, radius: wall, from: 32 })), lid: slide(spin(lid, 180, [1, 0, 0]), 0, 0, 44.4) }, places: `jar:\ncontent: move 0 0 2, out move 0 0 60\nlid: turn x 180, move 0 0 ${rest}, out turn z 1080 rise 12, move 0 0 40` };
  },
  flaws: {
    smooth: { what: "the lid has no thread and only lies on the jar", caughtBy: ["own: the lid stays on"] },
    tight: { what: "the threads have no room between them", caughtBy: ["opens: the lid screws off"] },
    small: { what: "the jar is 33 mm wide inside", caughtBy: ["fit: content", "way: content"] },
    thin: { what: "the skirt of the lid is 0.45 mm thin", caughtBy: ["print: walls of lid"] },
  },
});

const coinHolder = answer<"tight" | "wide" | "flat" | "sealed" | "ledge" | "raised", "beveled" | "lettered">({
  request: "coin-holder",
  make: (flaw) => {
    const grow = flaw === "tight" ? 0.05 : 1, high = flaw === "flat" ? 3 : 42, front = flaw === "wide" ? 27 : 14;
    const spots: [number, number][] = [[-30, 25.75], [0, 23.25], [29, 24.25]], names = ["2 euro coins", "1 euro coins", "50 cent coins"];
    // the lower edge of the plate leans in by 45°, or it steps in all at once
    const [step, rise] = flaw === "beveled" ? [0.8, 0] : [1, 0.999], side = (a: number, b: number): [number, number][] => [[a + step, 0], [b - step, 0], [b - step, rise], [b, rise ? 1 : step], [b, 3], [a, 3], [a, rise ? 1 : step], [a + step, rise]].filter(([, z], i) => rise || (i !== 2 && i !== 7) || z > 0) as [number, number][];
    const plate = flaw === "beveled" || flaw === "ledge" ? common(prismX(side(-25, 25), -46, 45), prismY(side(-46, 45), -25, 25)) : block([-46, -25, 0], [45, 25, 3]);
    const shape = cut(join(block([-46, -16, flaw === "beveled" || flaw === "ledge" ? 2 : 0], [45, 16, high]), plate), ...spots.flatMap(([x, d]) => [rod((d + grow) / 2, 60, [x, 0, 3]), block([x - front / 2, -40, 3], [x + front / 2, 0, 60])]));
    const coins = spots.map(([x], i) => `${names[i]}: move ${x} 0 3.1, out move 0 0 60`).join("\n");
    if (flaw === "sealed") return { pieces: { holder: cut(block([-46, -25, 0], [45, 25, 72]), ...spots.map(([x, d]) => join(rod(d / 2 + 0.5, 52, [x, 0, 3]), cone(d / 2 + 0.5, 0, d / 2 + 0.5, [x, 0, 55])))) }, places: `${coins}\nholder:` };
    // a 222 on the back. The lower strokes of a 2 end where the next one goes up, so nothing holds that end
    const digits = (from: number, to: number) => [-38, -32, -26].flatMap((x) => [[0, 21, 4, 22], [0, 18, 1, 22], [0, 18, 4, 19], [3, 15, 4, 19], [0, 15, 4, 16]].map(([a, b, c, d]) => block([x + a, from, b], [x + c, to, d]))).reduce((all, stroke) => join(all, stroke));
    if (flaw === "lettered") return { pieces: { holder: cut(shape, digits(15.1, 20)) }, places: `holder:\n${coins}` };
    if (flaw === "raised") return { pieces: { holder: join(shape, digits(15, 18.5)) }, places: `holder:\n${coins}` };
    return { pieces: { holder: shape }, places: `holder:\n${coins}` };
  },
  shapes: { beveled: "its lower edges are beveled by 45°", lettered: "a 222 is engraved 0.9 mm deep into its upright back" },
  flaws: {
    tight: { what: "the tubes are as wide as the coins", caughtBy: ["fit: 2 euro coins", "fit: 1 euro coins", "fit: 50 cent coins", "way: *"] },
    wide: { what: "the front is open wider than the coins, so they slide out", caughtBy: ["held: *"] },
    flat: { what: "it is a bare plate, so the stacks slide off", caughtBy: ["held: *"] },
    ledge: { what: "it stands on a foot that is 1 mm smaller on every side, so its edge prints in the air", caughtBy: ["print: holder hangs on something"] },
    raised: { what: "a 222 stands 2.5 mm out of its back, so its strokes start in the air", caughtBy: ["print: holder hangs on something"] },
    sealed: { what: "the tubes are closed on top, and the file puts the holder over the coins", caughtBy: ["way: *"] },
  },
});

const divider = answer<"loose" | "short" | "one" | "footless" | "low">({
  request: "drawer-divider",
  make: (flaw) => {
    const end = flaw === "short" ? 190 : 208, [foot, high, joint] = flaw === "footless" ? [1.5, 88, 5.3] : [25, 60, 8];
    const wall = (from: number, to: number): Shape => join(block([-1.5, from, 0], [1.5, to, flaw === "low" ? 4 : high]), block([-foot, from, 0], [foot, to, 3]));
    if (flaw === "loose") return { pieces: { front: wall(-end, 0), back: wall(0, end) }, places: "drawer:\nfront:\nback: out move 0 0 100" };
    const front = join(wall(-end, 0), block([-1.5, -1, 0], [1.5, 5, high]), rod(3.5, high, [0, 6, 0]));
    const back = cut(join(wall(14, end), block([-joint, 0.4, 0], [joint, 15, high])), rod(3.8, 100, [0, 6, -5]), block([-1.8, -1, -5], [1.8, 6, 100]));
    return flaw === "one" ? { pieces: { divider: wall(-end, end) }, places: "drawer:\ndivider:" } : { pieces: { front, back }, places: "drawer:\nfront:\nback: out move 0 0 100" };
  },
  flaws: {
    loose: { what: "the pieces only touch", caughtBy: ["own: the pieces hold together"] },
    low: { what: "it is only high at the joint", caughtBy: ["own: nothing slips through"] },
    short: { what: "it ends 40 mm before the end of the drawer", caughtBy: ["own: goes from front to back"] },
    one: { what: "it is one piece, which is longer than the bed", caughtBy: ["print: divider fits the bed", "own: the pieces hold together"] },
    footless: { what: "it is a high wall of 3 mm without a foot", caughtBy: ["stands: stands by itself"] },
  },
});

/** Letters of straight strokes, each as wide as `w`, as high as `h` and with strokes of `s` */
function word(text: string, w: number, h: number, s: number, gap: number, from: number, to: number): Shape[] {
  return [...text].map((letter, i) => {
    const x = i * (w + gap), mid = (h - s) / 2, bar = (y: number) => block([x, y, from], [x + w, y + s, to]), post = (a: number, y = 0, z = h) => block([x + a, y, from], [x + a + s, z, to]);
    const strokes: Record<string, () => Shape[]> = {
      S: () => [bar(0), bar(mid), bar(h - s), post(0, mid), post(w - s, 0, mid + s)], P: () => [post(0), bar(mid), bar(h - s), post(w - s, mid)],
      A: () => [post(0), post(w - s), bar(mid), bar(h - s)], E: () => [post(0), bar(0), bar(mid), bar(h - s)], L: () => [post(0), bar(0)], O: () => [post(0), post(w - s), bar(0), bar(h - s)],
      R: () => [post(0), bar(mid), bar(h - s), post(w - s, mid), prism([[x + w - s, 0], [x + w, 0], [x + w / 2 + s, mid + 0.1], [x + w / 2, mid + 0.1]], from, to)],
    };
    const [first, ...rest] = strokes[letter]();
    return join(first, ...rest);
  });
}

const tag = answer<"wrong" | "open" | "thin" | "small">({
  request: "key-tag",
  make: (flaw) => {
    const letters = word(flaw === "wrong" ? "SPAR" : "SPARE", 8, 13, flaw === "thin" ? 0.5 : 1.9, 2, 2, 3);
    const plate = cut(block([-14, -4, 0], [52, 17, 2.4]), rod(flaw === "small" ? 1.6 : 2.6, 10, [-8.5, 6.5, -1]), ...(flaw === "open" ? [block([-20, 4, -1], [-8.5, 9, 5])] : []));
    return { pieces: { tag: join(plate, ...letters) }, places: "tag: turn x 90, move 8.5 1.2 -6.5\nring: turn z 90" };
  },
  flaws: {
    wrong: { what: "a letter is missing", caughtBy: ["own: says SPARE"] },
    open: { what: "the hole is open to the side, so the ring slips out", caughtBy: ["held: stays on the ring"] },
    thin: { what: "the letters have lines of 0.5 mm", caughtBy: ["print: walls of tag"] },
    small: { what: "the hole is as wide as the wire", caughtBy: ["fit: ring"] },
  },
});

const sign = answer<"floating" | "sunk" | "one" | "narrow", "steps">({
  request: "door-sign",
  make: (flaw) => {
    const lift = flaw === "floating" ? 0.6 : flaw === "sunk" ? -1 : 0, k = flaw === "narrow" ? 0.6 : 1;
    const letters = word(flaw === "one" ? "LOO" : "LEO", 34 * k, 46 * k, 8 * k, 8 * k, 2.4 + lift, 3.6 + lift);
    const all = ([a, ...rest]: Shape[]) => join(a, ...rest);
    if (flaw === "steps") return { pieces: { plate: block([-12, -10, 0], [130, 56, 2.4]), letters: [common(all(letters), block([-20, -20, 0], [80, 200, 9])), common(all(word("LEO", 34, 46, 8, 8, 2.4, 5.6)), block([80, -20, 0], [200, 200, 9]))] }, places: "plate:\nletters:" };
    return { pieces: { plate: block([-12 * k, -10 * k, 0], [130 * k, 56 * k, 2.4]), letters }, places: "plate:\nletters:" };
  },
  shapes: { steps: "the O is much higher than the other letters" },
  flaws: {
    floating: { what: "the letters hang 0.6 mm above the plate", caughtBy: ["own: both colors make one part", "print: *"] },
    sunk: { what: "the plate has no room for the letters that reach into it", caughtBy: ["own: both colors make one part", "mesh: plate + letters is clean"] },
    one: { what: "it says LOO", caughtBy: ["own: says LEO"] },
    narrow: { what: "it is only 85 mm wide", caughtBy: ["own: about 15 cm wide"] },
  },
});

export const third = [knob, pin, jar, coinHolder, divider, tag, sign];
