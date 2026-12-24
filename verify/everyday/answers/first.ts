// a hook, two boxes and an adapter
import { block, cone, cut, flip, join, lathe, prism, prismX, prismY, ridge, rod, slide, spin, type Shape } from "../../ladder/models/kit.ts";
import { rounded } from "../shapes.ts";
import { answer, type Made } from "./answer.ts";

const hook = answer<"tight" | "flat" | "thin" | "upright" | "broken" | "stubby" | "slack", "grips" | "springs">({
  request: "headphone-hook",
  make: (flaw) => {
    if (flaw === "springs" || flaw === "stubby") {
      // both have a bump on the lower jaw that is 1 mm too high for the desk. One jaw is long enough to give way, and one is not
      const [long, thick] = flaw === "springs" ? [55, 5] : [11, 16], tip = 4 - long;
      const outline: [number, number][] = [[-long, -28], [tip - 2, -25.4], [tip, -24], [tip + 2, -24], [tip + 6, -25.4], [0, -25.4], [0, 0], [-long, 0], [-long, 5], [6, 5], [6, -54], [54, -54], [54, -42], [60, -42], [60, -60], [0, -60], [0, -25.4 - thick], [-long, -25.4 - thick]];
      return { pieces: { hook: prism(outline, 0, 30) }, places: "desk:\nhook: turn x 90, move 0 15 0, out move 80 0 0\nheadphones: move 30 0 -54, out move 0 0 14, move 150 0 0" };
    }
    const slot = flaw === "tight" ? 23.6 : flaw === "grips" ? 24.9 : flaw === "slack" ? 30 : 25.6, rim = flaw === "flat" ? 0 : 12, thick = flaw === "thin" ? 1.2 : 6;
    const outline: [number, number][] = [[-45, -slot], [0, -slot], [0, 0], [-45, 0], [-45, thick], [thick, thick], [thick, -54], [54, -54], [54, -54 + rim], [60, -54 + rim], [60, -54 - thick], [0, -54 - thick], [0, -slot - thick], [-45, -slot - thick]];
    const shape = prism(rim ? outline : outline.filter((_, i) => i !== 8), 0, 30);
    const places = "headphones: move 30 0 -54, out move 0 0 14, move 150 0 0";
    return flaw === "upright" ? { pieces: { hook: prismY(outline, -30, 0) }, places: `desk:\nhook: move 0 15 0, out move 80 0 0\n${places}` }
      : { pieces: { hook: flaw === "broken" ? cut(shape, block([-10, -45, -5], [20, -44, 40])) : shape }, places: `desk:\nhook: turn x 90, move 0 15 0, out move 80 0 0\n${places}` };
  },
  shapes: { grips: "the slot is a little narrower than the desk, so it springs open and grips", springs: "a bump on the long lower jaw is 1 mm too high for the desk, so the jaw bends and holds on" },
  flaws: {
    tight: { what: "the slot is 1.4 mm narrower than the desk", caughtBy: ["opens: goes on the desk", "fit: desk"] },
    stubby: { what: "it has the same bump, but on a jaw that is short and thick, so it breaks before it opens", caughtBy: ["opens: goes on the desk", "fit: desk"] },
    slack: { what: "the slot is 5 mm wider than the desk, so it hangs down and grips nothing", caughtBy: ["mounted: stays on the desk"] },
    flat: { what: "the arm has no rim at its end", caughtBy: ["held: keeps the headphones"] },
    thin: { what: "everything is 1.2 mm thick", caughtBy: ["carries: is strong enough"] },
    upright: { what: "it prints the way it hangs, so that both jaws start in the air", caughtBy: ["print: hook hangs on something"], sliced: true },
    broken: { what: "there is a gap of 1 mm between the clamp and the arm", caughtBy: ["mesh: hook is one piece"] },
  },
});

/** A round box with a screw lid. `rise` is how far the lid comes up in a full turn, on so many threads side by side */
function roundBox({ rise, starts }: { rise: number; starts: number }): Made {
  const wall = 28, bore = wall + 1.5, apart = rise / starts, spots = [[0, 0], ...Array.from({ length: 7 }, (_, i): [number, number] => [18.9 * Math.cos((2 * Math.PI * i) / 7), 18.9 * Math.sin((2 * Math.PI * i) / 7)])];
  const threads = (radius: number, from: number, inward: boolean) => Array.from({ length: starts }, (_, i) => spin(ridge({ radius, inward, from, pitch: rise, height: 7, depth: 1.2, root: 3.2, crest: 0.8 }), (360 * i) / starts, [0, 0, 1]));
  const box = cut(join(rod(33, 28), rod(wall, 42), ...threads(wall, 32, false)), ...spots.map(([x, y]) => rod(7.5, 60, [x, y, 2])));
  // the threads of the lid lie halfway between those of the box
  const cap = join(cut(rod(33, 27, [0, 0, 28.2]), rod(bore, 25.2, [0, 0, 28])), ...threads(bore, 32 + apart / 2, true));
  return {
    pieces: { box, lid: slide(spin(cap, 180, [1, 0, 0]), 0, 0, 55.2) },
    places: ["box:", ...spots.map(([x, y], i) => `battery ${i + 1}: move ${x.toFixed(4)} ${y.toFixed(4)} 2, out move 0 0 70`), `lid: turn x 180, move 0 0 55.2, out turn z ${(360 * 16) / rise} rise 16, move 0 0 60`].join("\n"),
  };
}

const batteries = answer<"tight" | "loose" | "thin" | "deep" | "crowded" | "steep" | "stiff" | "barred", "plug" | "screwed" | "springs">({
  request: "battery-box",
  make: (flaw) => {
    if (flaw === "screwed" || flaw === "steep") return roundBox(flaw === "steep" ? { rise: 48, starts: 6 } : { rise: 8, starts: 2 });
    const hole = flaw === "tight" ? 14.4 : flaw === "crowded" ? 14.8 : 15, apart = flaw === "crowded" ? 14.2 : 16.2, high = 54.2, spots = [-1, 1].flatMap((y) => [-1.5, -0.5, 0.5, 1.5].map((x): [number, number] => [x * apart, (y * apart) / 2]));
    const [x, y, step] = [36, 19.5, 1.8], room = flaw === "loose" ? 0.6 : flaw === "plug" ? 0.1 : 0.2, wall = flaw === "thin" ? 0.5 : step;
    // the catch is a ridge along both long sides, and the lid has a groove for it
    const wide = flaw === "stiff" ? 30 : 15, ridge = (grow: number) => [1, -1].map((side) => { const r = flaw === "barred" ? block([-15 - grow, y - step - 1, 25 - grow], [15 + grow, y - step + 5 + grow, 27 + grow]) : prismX([[y - step - 1, 24 - grow], [y - step, 24 - grow], [y - step + (flaw === "springs" || flaw === "stiff" ? 1.3 : 0.6) + grow, 25.5], [y - step, 27 + grow], [y - step - 1, 27 + grow]], -wide - grow, wide + grow); return side > 0 ? r : flip(r, [0, 1, 0]); });
    const body = join(block([-x, -y, 0], [x, y, 20]), block([-x + step, -y + step, 20], [x - step, y - step, 32]));
    const box = cut(flaw === "loose" || flaw === "plug" ? body : join(body, ...ridge(0)), ...spots.map(([a, b]) => rod(hole / 2, 60, [a, b, 1.6])));
    const inside = flaw === "deep" ? 60 : 52.6;
    const hollow = join(block([-x + wall, -y + wall, 20], [x - wall, y - wall, 33]), block([-x + step + 1, -y + step + 1, 32], [x - step - 1, y - step - 1, inside]));
    const fat = flaw === "stiff" || flaw === "barred" ? 6 : flaw === "springs" ? 0.6 : 0, cap = cut(block([-x - fat, -y - fat, 20], [x + fat, y + fat, inside + 1.6 + fat]), flaw === "thin" ? hollow : join(block([-x + step - room, -y + step - room, 20], [x - step + room, y - step + room, inside]), ...(flaw === "loose" || flaw === "plug" ? [] : ridge(0.15))));
    const top = inside + 1.6 + fat;
    return {
      pieces: { box, lid: slide(flip(cap, [0, 0, 1]), 0, 0, top) },
      places: ["box:", ...spots.map(([a, b], i) => `battery ${i + 1}: move ${a} ${b} 1.6, out move 0 0 70`), `lid: turn y 180, move 0 0 ${top}, out move 0 0 10`].join("\n"),
    };
  },
  shapes: { plug: "the lid has no catch, but it is tight enough to hold by friction", springs: "the catch is twice as high, and the thin sides of the lid give way", screwed: "it is round, and its lid has two threads that rise 8 mm in a turn" },
  flaws: {
    tight: { what: "the holes are as wide as an average battery", caughtBy: ["fit: battery *", "way: battery *"] },
    loose: { what: "the lid has no catch and much room, so it falls off", caughtBy: ["shut: the lid stays shut"] },
    crowded: { what: "the holes run into each other, so that large batteries do not fit side by side", caughtBy: ["fit: nothing in the same place"] },
    stiff: { what: "the catch is as high, but on a lid with walls of 8 mm, which nobody gets open", caughtBy: ["opens: the lid comes off"] },
    barred: { what: "flat bars of 5 mm reach from the box into the lid, right across its way", caughtBy: ["opens: the lid comes off", "print: box hangs on something", "print: lid hangs on something"] },
    steep: { what: "the thread of the lid rises 48 mm in a turn, so steep that the lid runs off by itself", caughtBy: ["shut: the lid stays shut"] },
    thin: { what: "the lid has a rim of 0.5 mm", caughtBy: ["print: walls of lid", "shut: the lid stays shut"] },
    deep: { what: "the lid is 8 mm too high, so the batteries jump out of place", caughtBy: ["held: keeps every battery*"] },
  },
});

const adapter = answer<"tight" | "loose" | "shut" | "ledge" | "window", "elbow">({
  request: "pipe-adapter",
  make: (flaw) => {
    if (flaw === "elbow") {
      // holes on their side get a roof that leans in and ends in a short bridge, so that they print
      const drop = (r: number, from: number, to: number) => prismX(Array.from({ length: 28 }, (_, i): [number, number] => { const a = ((i * 10 + 135) * Math.PI) / 180; return [r * Math.cos(a), 45 + r * Math.sin(a)]; }).concat([[r * (Math.SQRT2 - 1.03), 45 + 1.03 * r], [-r * (Math.SQRT2 - 1.03), 45 + 1.03 * r]]), from, to);
      const hole = join(rod(20.4, 26, [0, 0, -1]), cone(20.4, 14.4, 6, [0, 0, 25]), rod(14.4, 20.01, [0, 0, 25]), cone(14.4, 0, 14.4, [0, 0, 45]), drop(14.4, 0, 50), drop(16.4, 37, 80));
      return { pieces: { adapter: cut(block([-25, -25, 0], [62, 25, 72]), hole) }, places: "adapter:\nwide pipe: turn x 180, move 0 0 25, out move 0 0 -240\nnarrow pipe: turn y 90, move 37 0 45, out move 40 0 0" };
    }
    const wide = (flaw === "tight" ? 40 : flaw === "loose" ? 43 : 40.8) / 2, small = 32.8 / 2, inner = flaw === "shut" ? 9 : 14.4, slope = flaw === "ledge" ? 0.01 : wide - inner;
    const shape = lathe([[wide, 0], [24, 0], [24, 28], [19, 34], [19, 62], [small, 62], [small, 37], [inner, 37], [inner, 25 + slope], [wide, 25]]);
    return { pieces: { adapter: flaw === "window" ? cut(shape, block([0, -6, 27], [30, 6, 35])) : shape }, places: `adapter:\nwide pipe: turn x 180, move 0 0 25, out move 0 0 -240\nnarrow pipe: move 0 0 37, out move 0 0 40` };
  },
  shapes: { elbow: "it goes around a corner" },
  flaws: {
    tight: { what: "the wide socket is as wide as the pipe is said to be", caughtBy: ["fit: wide pipe", "way: wide pipe"] },
    loose: { what: "the wide socket has 3 mm too much", caughtBy: ["held: the wide pipe sits"] },
    shut: { what: "the middle is only 18 mm wide", caughtBy: ["own: water gets through"] },
    window: { what: "there is a hole of 12 mm in the side, between the two pipes", caughtBy: ["own: water stays inside"] },
    ledge: { what: "a flat ledge of 6 mm in the socket prints in the air", caughtBy: ["print: adapter hangs on something"] },
  },
});

const cardBox = answer<"tight" | "stuck" | "unhinged" | "unlatched" | "close" | "locked">({
  request: "card-box",
  make: (flaw) => {
    const [x, y] = flaw === "tight" ? [42.8, 27] : [43.6, 27.7], wall = 1.6, high = 6.05, axis = y + wall + 4.6;
    // the corners inside are as round as those of a card, and the first layer is narrower, so that it may spread
    const tray = cut(join(prism(rounded(2 * (x + wall) - 0.8, 2 * (y + wall) - 0.8, 4.2), 0, 0.5), prism(rounded(2 * (x + wall), 2 * (y + wall), 4.6), 0.4, high)), prism(rounded(2 * x, 2 * y, 3), wall, 20));
    // each knuckle leans by 45° below, so that it prints without supports, and has a foot down to the bed
    const knuckle = (from: number, to: number, way: 1 | -1): Shape => {
      const r = 3.6, t = 1.5, outline: [number, number][] = [[0, -r], [way * r, 0], [way * r, t], [way * t, r], [-way * t, r], [-way * r, t], [-way * r, 0]];
      return join(prismX(outline.map(([a, b]): [number, number] => [axis + a, high + b]), from, to), block([from, Math.min(axis, axis - 4.6 * way), 0], [to, Math.max(axis, axis - 4.6 * way), high]));
    };
    const gap = flaw === "stuck" ? 0.08 : flaw === "close" ? 0.14 : 0.35, pin = flaw === "unhinged" ? 0.1 : flaw === "locked" ? 4 : 1.4;
    const cones = (grow: number) => [1, -1].map((side) => cone(1.5 + grow, 0.5 + grow, pin + grow, [side * 19.6, axis, high], [side, 0, 0]));
    const front = -y - wall, snap = (grow: number) => prismX([[front - 1, high - 1.2 - grow], [front - 0.15, high - 1.2 - grow], [front + 0.35 + grow, high - 2.2], [front - 0.15, high - 3.2 - grow], [front - 1, high - 3.2 - grow]], -8 - grow, 8 + grow);
    const box = cut(join(tray, knuckle(-34, -19.6 - gap, 1), knuckle(19.6 + gap, 34, 1)), ...cones(gap * 0.9), snap(0.15));
    // the lid is made shut and then swings open to the bed
    const shutLid = join(slide(flip(tray, [0, 0, 1]), 0, 0, 2 * high), block([-8, front - 1.75, high - 4], [8, front - 0.15, 2 * high]), block([-8, front - 1, high + 0.1], [8, front + 0.5, 2 * high]), ...(flaw === "unlatched" || flaw === "close" ? [] : [snap(0)]));
    const swung = slide(flip(flip(slide(shutLid, 0, -axis, -high), [0, 1, 0]), [0, 0, 1]), 0, axis, high);
    const lid = join(swung, knuckle(-19.6, 19.6, -1), ...cones(0));
    const swing = `at 0 ${axis} ${high}`;
    return { pieces: { box, lid }, places: `box:\ncards: move 0 0 1.6, out move 0 0 40\nlid: turn x 180 ${swing}, out turn x -180 ${swing}${flaw === "close" || flaw === "locked" ? "" : "\nprint together: box, lid"}` };
  },
  flaws: {
    tight: { what: "the tray is as large as a card", caughtBy: ["fit: cards", "way: cards", "opens: the lid swings open"] },
    stuck: { what: "the hinge has gaps of 0.08 mm, which stick together", caughtBy: ["print: gaps of box + lid", "opens: the lid swings open"] },
    unhinged: { what: "the pins of the hinge reach nowhere", caughtBy: ["joined: the lid cannot get lost", "shut: the lid stays shut"] },
    unlatched: { what: "nothing holds the lid shut", caughtBy: ["shut: the lid stays shut"] },
    close: { what: "only the hinge has little room, and nothing holds the lid shut", caughtBy: ["shut: the lid stays shut", "way: lid"] },
    locked: { what: "the pieces print apart, and then the lid does not get onto its pins", caughtBy: ["way: lid"] },
  },
});
export const first = [hook, batteries, adapter, cardBox];
