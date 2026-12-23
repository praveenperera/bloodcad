import type { Motion, Target } from "../facts.ts";
import { cap, disk, frustum, hexagon, lens, rounded, sum } from "../hand.ts";
import { FLAT, ROUND, at, bed, blocked, bodies, bounds, free, gap, holes, line, overhang, points, posts, section, starts, tunnels, volume, wall } from "../say.ts";
import { shift, type Vec } from "../vec.ts";

/** The same movement to all four sides */
const SIDEWAYS = (move: (x: number, y: number) => Motion, far: string): Record<string, Motion> =>
  Object.fromEntries(([["along x", 1, 0], ["against x", -1, 0], ["along y", 0, 1], ["against y", 0, -1]] as const).map(([name, x, y]) => [`${far} ${name}`, move(x, y)]));

/** How far a rounded bottom edge steps in at a height above its lowest point */
const inset = (radius: number, height: number) => (height >= radius ? 0 : radius - Math.sqrt(radius ** 2 - (radius - height) ** 2));

const THIN = "3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick.";

const BOX_CORNERS: [number, number][] = [[0.03, 0.03], [0.97, 0.03], [0.03, 0.97], [0.97, 0.97]];
/** The middles of the 37 holes */
const CELLS: Vec[] = [];
for (let i = -3; i <= 3; i++) for (let j = -3; j <= 3; j++) if (Math.abs(i + j) <= 3) CELLS.push([9.6 * (i + j / 2), 9.6 * j * Math.sqrt(0.75), 1.5]);
/** How far the shaft hole reaches in a direction, up to its flat side at x = 1.6 or its round */
const SHAFT = (degrees: number) => { const c = Math.cos((degrees * Math.PI) / 180); return c * 3.1 > 1.6 ? 1.6 / c : 3.1; };

/** Points around the round ends of the eight slots */
const SLOT_ENDS = (r: number): Vec[] => Array.from({ length: 8 }, (_, i) => [1, -1].flatMap((way) => [30, 90, 150].map((turn): Vec => {
  const a = (turn * Math.PI) / 180;
  return [7 * i - 24.5 + r * Math.cos(a), way * (10.75 + r * Math.sin(a)), 1];
}))).flat();
/** Points around the middle of each groove, on the side that faces the axis */
const GROOVES = (r: number): Vec[] => Array.from({ length: 12 }, (_, i) => [-30, 0, 30].map((turn): Vec => {
  const a = (30 * i * Math.PI) / 180, b = a + Math.PI + (turn * Math.PI) / 180;
  return [19.5 * Math.cos(a) + r * Math.cos(b), 19.5 * Math.sin(a) + r * Math.sin(b), 5];
})).flat();

export const level2: Target[] = [
  {
    id: "lidded-box", level: 2, title: "Box with a lid that fits",
    ask: "A small box with rounded corners and a lid that presses on by hand. The lid lies flush with the outside of the box, and a rim under it reaches into the box so that it cannot slide off.",
    sizes: ["Box 80 x 60 x 40 mm outside, corners with a 5 mm radius, walls and floor 2 mm", "Inside corners with a 3 mm radius", "Lid plate 2.4 mm thick with the same outline as the box", "Rim under the lid 6 mm deep and 1.6 mm thick, 0.2 mm away from the box wall all around, open in the middle"],
    placement: "Both parts as they sit when closed: middle at x = y = 0, long side along x, underside of the box at z = 0, underside of the lid plate at z = 40.",
    does: "The lid goes on straight from above, rests on the walls, and moves less than half a millimeter sideways.",
    files: ["box", "lid"], up: { lid: [0, 0, -1] },
    facts: [
      bodies(1, "box"), bodies(1, "lid"), tunnels(0, "box"), tunnels(0, "lid"),
      bounds([-40, -30, 0], [40, 30, 40], "box"), bounds([-40, -30, 34], [40, 30, 42.4], "lid"),
      volume(rounded(80, 60, 5) * 40 - rounded(76, 56, 3) * 38, "box"),
      volume(rounded(80, 60, 5) * 2.4 + (rounded(75.6, 55.6, 2.8) - rounded(72.4, 52.4, 1.2)) * 6, "lid"),
      section("box walls", "z", 20, rounded(80, 60, 5) - rounded(76, 56, 3), 1, 1, "box"),
      section("rim", "z", 37, rounded(75.6, 55.6, 2.8) - rounded(72.4, 52.4, 1.2), 1, 1, "lid", 0.03, "3% allows inside corners of the rim that are up to 1 mm sharper or rounder, since nothing touches them."),
      line("box walls along x", [-45, 0, 20], [45, 0, 20], [2, 76, 2], 0.05, "box"), line("box walls along y", [0, -35, 20], [0, 35, 20], [2, 56, 2], 0.05, "box"), line("box floor", [5, 5, -5], [5, 5, 45], [2], 0.05, "box", FLAT, 5),
      line("rim along x", [-45, 0, 37], [45, 0, 37], [1.6, 72.4, 1.6], 0.05, "lid"), line("rim along y", [0, -35, 37], [0, 35, 37], [1.6, 52.4, 1.6], 0.05, "lid"), line("lid plate", [5, 5, 30], [5, 5, 45], [2.4], 0.05, "lid", FLAT, 10),
      gap("rim to wall", ["box", "lid"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces in the corners may cost up to 0.05 mm on each part, and more than 0.25 mm would rattle.", { lid: shift(0, 0, 1) }),
      free("lid lifts off", [["box", "lid"]], 0.04, 10, (t) => ({ lid: shift(0, 0, 0.05 + 8 * t) }), "It starts 0.05 mm above the rim, because the closed lid lies on the walls and has nowhere to drop. 0.04 mm leaves room for rounding in the file."),
      blocked("lid stays in place", ["box", "lid"], 5, {
        ...SIDEWAYS((x, y) => (t) => ({ lid: shift(0.5 * x * t, 0.5 * y * t, 0.05) }), "0.5 mm"), "0.2 mm down": (t) => ({ lid: shift(0, 0, -0.2 * t) }),
      }, "The gap is 0.2 mm, so 0.5 mm sideways always meets the wall. The closed lid rests on the box, so 0.2 mm down does too."),
      overhang(1, "Walls stand upright. 1 mm² covers slivers in the mesh.", "box"), overhang(1, "The lid prints on its flat top, with the rim standing up. 1 mm² covers slivers in the mesh.", "lid"),
      starts("box"), starts("lid"),
    ],
  },
  {
    id: "vented-shell", level: 2, title: "Rounded housing with vents",
    ask: "The lower half of a housing that is pleasant to hold: rounded upright corners, a rounded edge all around the bottom, even walls that follow the rounding inside, and a row of slots in the floor for air.",
    sizes: ["100 x 64 x 28 mm outside, open at the top", "Upright corners with a 10 mm radius, bottom edge with a 4 mm radius", "Walls and floor 2 mm everywhere, also in the roundings", "Eight slots through the floor, 2.5 mm wide and 24 mm long with round ends, 7 mm apart from middle to middle, in one row along the length"],
    placement: "Long side along x, middle at x = y = 0, underside at z = 0. The slots run along y and their row is centered.",
    does: "Lets air through the floor. No wall is thinner than 2 mm, in particular not in the rounded edge.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(8), bounds([-50, -32, 0], [50, 32, 28]),
      volume(sum(0, 28, 7000, (z) => { const e = inset(4, z); return rounded(100 - 2 * e, 64 - 2 * e, 10 - e); })
        - sum(2, 28, 6500, (z) => { const e = inset(2, z - 2); return rounded(96 - 2 * e, 60 - 2 * e, 8 - e); }) - 8 * 2 * (2.5 * 21.5 + disk(1.25))),
      section("upright walls", "z", 20, rounded(100, 64, 10) - rounded(96, 60, 8), 1, 1),
      section("floor", "z", 1, rounded(100 - 2 * inset(4, 1), 64 - 2 * inset(4, 1), 10 - inset(4, 1)) - 8 * (2.5 * 21.5 + disk(1.25)), 1, 8),
      ...[-9, 0, 9].map((y) => line(`slots at y = ${y}`, [-55, y, 1], [55, y, 1], [50 - inset(4, 1) - 25.75, ...Array.from({ length: 15 }, (_, i) => (i % 2 ? 4.5 : 2.5)), 50 - inset(4, 1) - 25.75], 0.1)),
      ...Array.from({ length: 8 }, (_, i) => line(`length of slot ${i + 1}`, [7 * i - 24.5, -40, 1], [7 * i - 24.5, 40, 1], [32 - inset(4, 1) - 12, 24, 32 - inset(4, 1) - 12], 0.1)),
      ...[0.2, 1.8].map((z) => line(`slots at z = ${z}`, [-24.5, 0, z], [24.5, 0, z], Array.from({ length: 13 }, (_, i) => (i % 2 ? 2.5 : 4.5)), 0.1)),
      points("round ends of the slots", SLOT_ENDS(1.45), SLOT_ENDS(1.05), "The points lie 0.2 mm on either side of the round ends, more than flat pieces cost."),
      line("long walls", [0, -40, 15], [0, 40, 15], [2, 60, 2]), line("short walls", [-55, 0, 15], [55, 0, 15], [2, 96, 2]), line("floor", [0, 20, -5], [0, 20, 35], [2], 0.05, "part", FLAT, 5),
      ...[1, -1].flatMap((way) => [line(`rounded long edge at y = ${32 * way}`, [0, 28 * way, 4], [0, 33 * way, -1], [2], 0.1, "part", ROUND, 2), line(`rounded end at x = ${50 * way}`, [46 * way, 0, 4], [51 * way, 0, -1], [2], 0.1, "part", ROUND, 2)]),
      ...[1, -1].flatMap((x) => [1, -1].map((y) => line(`upright corner at ${50 * x}, ${32 * y}`, [40 * x, 22 * y, 15], [49 * x, 31 * y, 15], [2], 0.1, "part", ROUND, 8))),
      points("roundings", [[48.5, 0, 1.5], [46, 28, 15]], [[49.5, 0, 0.5], [0, 31.5, 0.5], [48.5, 30.5, 15]], "Each point is at least 0.3 mm from the true surface, more than flat pieces cost."),
      wall(1.9, "The walls are 2 mm. Flat pieces may cost 0.05 mm on each side."),
      overhang(800, "The rounding on the bed hangs more than 60° from upright over the last 30° of its curve, 2.1 mm long, around 290 mm of edge. That is 610 mm², all within 0.6 mm of the bed, so it prints. Coarse flat pieces may each cover 18° and add up to 9° of the curve. No other face may hang.", "part", 60),
      starts(),
      bed(4500, "The flat underside inside the rounding is 92 x 56 mm less the slots, about 4,640 mm²."),
    ],
  },
  {
    id: "name-tag", level: 2, title: "Tag with raised lettering",
    ask: "A tag to hang on a storage box. It says BOX 8 in bold raised letters without serifs, readable from the front, with a hole at the left end for a string.",
    sizes: ["Tag 70 x 24 mm, 3 mm thick, corners with a 4 mm radius", "Letters 12 mm tall and raised 1.2 mm, strokes 1.6 to 3 mm wide, not touching each other", "Hole 5 mm across, its middle 6 mm from the left end and halfway up"],
    placement: "Long side along x, middle at x = y = 0, back at z = 0. The text reads from -x to +x with its top toward +y, and its height is centered at y = 0. It lies between x = -24 and x = 32.",
    does: "Can be read from the front and by touch, with the openings of B, O and 8 clear.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-35, -12, 0], [35, 12, 4.2]),
      { ...volume((rounded(70, 24, 4) - disk(2.5)) * 3 + 230, "part", 0.03, "The letters add between 100 and 370 mm³, which depends on the typeface. 3% allows for all of that and nothing more."), estimate: true } as Target["facts"][number],
      section("tag", "z", 1.5, rounded(70, 24, 4) - disk(2.5), 1, 1),
      { ...section("letters", "z", 3.6, 210, 4, 5, "part", 0.55, "Strokes of 1.6 to 3 mm give 95 to 325 mm² for these letters. B and 8 have two openings, O has one and X none, in any typeface that fits the request. Round letters may stand 0.4 mm above and below the straight ones."), holesInEach: [2, 1, 0, 2], reach: { y: [-6, 6, 0.4] } } as Target["facts"][number],
      { ...wall(1.5, "Strokes are at least 1.6 mm wide, and flat pieces may cost 0.05 mm on each side. The pointed ends of slanted strokes do not count, so only sides that are nearly parallel do.", [[-24.5, -7, 3.1], [32.5, 7, 4.15]]), lean: 20 } as Target["facts"][number],
      { kind: "letters", id: "letters: part", file: "part", at: 3.6, letters: [
        { name: "B", inside: [[0.05, 0.03], [0.05, 0.5], [0.05, 0.97]], outside: [[0.97, 0.03], [0.97, 0.97]] },
        { name: "O", inside: [], outside: [...BOX_CORNERS, [0.5, 0.35], [0.5, 0.5], [0.5, 0.65]] },
        { name: "X", inside: [[0.5, 0.5]], outside: [[0.05, 0.5], [0.95, 0.5], [0.5, 0.05], [0.5, 0.95]] },
        { name: "8", inside: [], outside: BOX_CORNERS },
      ], why: "Together with the openings, these places tell the letters apart in any bold typeface without serifs. A B has a straight stem on its left, where an 8 has round corners, and an X is open on all four sides. How well the text looks takes an eye." },
      line("tag thickness", [0, 9, -2], [0, 9, 8], [3], 0.05, "part", FLAT, 2), holes("string hole", 5, "z", at([0.2, 1.5, 2.8], [[-29, 0]])),
      points("rounded corners", [1, -1].flatMap((x) => [1, -1].map((y) => [33.5 * x, 10.5 * y, 1.5] as Vec)), [1, -1].flatMap((x) => [1, -1].map((y) => [34.3 * x, 11.3 * y, 1.5] as Vec)), "The points lie 0.5 mm on either side of the rounding, more than flat pieces cost."),
      points("text stays in its place", [], [[-25, 0, 3.6], [33, 0, 3.6], [0, 8, 3.6], [0, -8, 3.6]], "The points lie just outside the area given for the text."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
  {
    id: "honeycomb-grille", level: 2, title: "Round honeycomb grille",
    ask: "A round grille for a fan with a honeycomb of six-sided holes and a solid edge around them.",
    sizes: ["90 mm across, 3 mm thick", "Holes 8 mm between flat sides, with 1.6 mm of material between neighbors", "One hole in the middle and three rings around it: 6, 12 and 18 holes"],
    placement: "Middle at x = y = 0, underside at z = 0. A row of seven holes lies along the x axis, and each hole has flat sides facing +x and -x.",
    does: "Lets air through and keeps fingers out.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(37), bounds([-45, -45, 0], [45, 45, 3], "part", 0.1),
      volume((disk(45) - 37 * hexagon(8)) * 3), section("grille", "z", 1.5, disk(45) - 37 * hexagon(8), 1, 37),
      ...[0, 60, 120].flatMap((angle) => [-3, -2, -1, 0, 1, 2, 3].map((row) => HONEYCOMB(angle, row))),
      { ...holes("holes", 8, "z", at([0.2, 1.5, 2.8], CELLS)), material: 4.8, why: "A circle just inside the flat sides has to be open. A circle outside the corners, which lie 4.62 mm from the middle, has to be solid." },
      wall(1.55, "The bars are 1.6 mm thick with flat sides, so 0.05 mm is enough for rounding."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
  {
    id: "scalloped-knob", level: 2, title: "Knob with finger grooves",
    ask: "A turning knob for a shaft with one flat side. It has twelve shallow grooves around it for grip and a beveled top edge.",
    sizes: ["36 mm across, 14 mm tall", "Twelve grooves over the full height, each part of a circle with a 4 mm radius centered 19.5 mm from the axis", "Top edge of the 36 mm round beveled 1.5 mm at 45°", "Shaft hole from below, 10 mm deep with a flat end, 6.2 mm across, with a flat side 1.6 mm from the axis"],
    placement: "Axis along z through x = y = 0, underside at z = 0. One groove is centered on the +x axis and the flat side of the hole faces +x.",
    does: "Turns a 6 mm shaft with a 4.5 mm flat without slipping.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(0),
      volume(KNOB(0) * 12.5 + sum(0, 1.5, 100, (z) => KNOB(z)) - (disk(3.1) - cap(3.1, 1.6)) * 10),
      section("grooves and shaft hole", "z", 5, disk(18) - 12 * lens(18, 4, 19.5) - disk(3.1) + cap(3.1, 1.6), 1, 1),
      section("above the shaft hole", "z", 12, disk(18) - 12 * lens(18, 4, 19.5), 1, 0),
      line("through two grooves", [-20, 0, 5], [20, 0, 5], [12.4, 4.7, 13.9], 0.1), line("height", [10, 0, -2], [10, 0, 16], [14]), line("shaft hole across the flat", [0, -20, 5], [0, 20, 5], [12.4, 6.2, 12.4], 0.1),
      ...[0.2, 9.8].flatMap((z) => [line(`shaft hole across the flat at z = ${z}`, [0, -20, z], [0, 20, z], [12.4, 6.2, 12.4], 0.1), line(`shaft hole and its flat side at z = ${z}`, [-20, 0, z], [20, 0, z], [12.4, 4.7, 13.9], 0.1)]),
      line("material above the shaft", [0, 0, -2], [0, 0, 16], [4], 0.05, "part", FLAT, 12),
      ...[15, 45, 75, 105, 135, 165].map((a) => line(`beveled edge at ${a}°`, [-AT(20, a)[0], -AT(20, a)[1], 13.25], [AT(20, a)[0], AT(20, a)[1], 13.25], [34.5], 0.15, "part", "Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side.")),
      ...[15, 45, 75, 105, 135, 165].map((a) => line(`width at ${a}°`, [-AT(20, a)[0], -AT(20, a)[1], 5], AT(20, a), [18 - SHAFT(a + 180), SHAFT(a + 180) + SHAFT(a), 18 - SHAFT(a)], 0.1)),
      points("round grooves", GROOVES(4.2), GROOVES(3.8), "The points lie 0.2 mm on either side of each groove, more than flat pieces cost."),
      points("evenly spaced grooves", Array.from({ length: 12 }, (_, i) => AT(17.5, 15 + 30 * i)), Array.from({ length: 12 }, (_, i) => AT(16, 30 * i)), "The points lie 0.5 mm from the true surface, more than flat pieces cost."),
      overhang(32, "Only the ceiling of the shaft hole hangs, 26 mm². It is a 6 mm bridge."),
      starts("part", [{ what: "patch", count: 1, height: [9.9, 10.1], length: 6.4 }],
        "The ceiling of the shaft hole is a bridge 6 mm long that is held all around."),
    ],
  },
  {
    id: "hose-adapter", level: 2, title: "Adapter between two hoses",
    ask: "A straight connector that joins a wide hose to a narrow one. Each end has three barbs that let the hose slide on and hold it there. A collar in the middle stops both hoses.",
    sizes: ["56 mm long", "Wide end, z = 0 to 24: three barbs of 8 mm, each growing evenly from 19 to 21 mm across toward the collar", "Collar, z = 24 to 32: growing evenly from 21 to 29 mm across in the first 4 mm, then 29 mm for 4 mm", "Narrow end, z = 32 to 56: three barbs of 8 mm, each shrinking evenly from 15 to 13 mm across away from the collar", "Bore 15 mm across up to z = 28, narrowing evenly to 9 mm at z = 33, then 9 mm to the end"],
    placement: "Axis along z through x = y = 0, wide end at z = 0.",
    does: "Water flows through without a leak. No wall is thinner than 2 mm.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-14.5, -14.5, 0], [14.5, 14.5, 56], "part", 0.1),
      volume(3 * frustum(9.5, 10.5, 8) + frustum(10.5, 14.5, 4) + disk(14.5) * 4 + 3 * frustum(7.5, 6.5, 8) - disk(7.5) * 28 - frustum(7.5, 4.5, 5) - disk(4.5) * 23),
      section("wide end", "z", 12, disk(10) - disk(7.5), 1, 1, "part", 0.03, THIN), section("collar", "z", 30, disk(14.5) - disk(6.3), 1, 1), section("narrow end", "z", 52, disk(7) - disk(4.5), 1, 1, "part", 0.03, THIN),
      ...[0, 8, 16].flatMap((z) => [
        line(`foot of the wide barb at z = ${z}`, [-20, 0, z + 1], [20, 0, z + 1], [2.125, 15, 2.125], 0.1), line(`end of the wide barb at z = ${z}`, [-20, 0, z + 7], [20, 0, z + 7], [2.875, 15, 2.875], 0.1),
        line(`foot of the narrow barb at z = ${z + 32}`, [0, -20, z + 33], [0, 20, z + 33], [2.875, 9, 2.875], 0.1), line(`end of the narrow barb at z = ${z + 32}`, [0, -20, z + 39], [0, 20, z + 39], [2.125, 9, 2.125], 0.1),
      ]),
      ...[0, 8, 16].flatMap((z) => [
        posts(`foot of the wide barb at z = ${z}, all around`, 19.1, "z", [[0, 0, z + 0.4]]), posts(`end of the wide barb at z = ${z}, all around`, 20.9, "z", [[0, 0, z + 7.6]]),
        posts(`foot of the narrow barb at z = ${z + 32}, all around`, 14.9, "z", [[0, 0, z + 32.4]]), posts(`end of the narrow barb at z = ${z + 32}, all around`, 13.1, "z", [[0, 0, z + 39.6]]),
      ]),
      line("slope to the collar", [-20, 0, 26], [20, 0, 26], [5, 15, 5], 0.13, "part", "On a slope of 45°, flat pieces cost 0.07 mm, and 0.05 mm in the bore."), line("collar and narrowing bore", [-20, 0, 30], [20, 0, 30], [8.2, 12.6, 8.2], 0.12, "part", "Flat pieces cost 0.05 mm on the outside and 0.06 mm in the sloping bore."),
      line("height of the collar", [13, 0, -5], [13, 0, 60], [5.5], 0.08, "part", "The line starts on a slope of 45°, where flat pieces cost 0.07 mm.", 31.5), posts("collar", 29, "z", [[0, 0, 30]]), holes("bore", 15, "z", at([0.2, 2, 20, 27.8], [[0, 0]])), holes("narrow bore", 9, "z", at([33.2, 38, 54, 55.8], [[0, 0]])),
      wall(1.9, "The wall is 2 mm at the thin end of each barb, and 2.06 mm where the bore narrows. Flat pieces may cost 0.05 mm on each side."),
      overhang(100, "The two upper barbs start with a flat ledge 1 mm wide, 44 mm² each. That is a little more than two lines of plastic, which may sag a little but hold without support."),
      starts(),
    ],
  },
];

/** A line through one row of holes. The rows run in three directions */
function HONEYCOMB(angle: number, row: number): Target["facts"][number] {
  const a = (angle * Math.PI) / 180, off = 9.6 * row * Math.sqrt(0.75), count = 7 - Math.abs(row), edge = (2 * Math.sqrt(45 ** 2 - off ** 2) - count * 9.6 + 1.6) / 2;
  const at = (along: number): Vec => [along * Math.cos(a) - off * Math.sin(a), along * Math.sin(a) + off * Math.cos(a), 1.5];
  return line(`row ${row + 4} at ${angle}°`, at(-50), at(50), [edge, ...Array.from({ length: 2 * count - 1 }, (_, i) => (i % 2 ? 1.6 : 8)), edge], 0.1);
}
/** The outline of the knob, `z` above the start of its bevel. At radius r, the grooves take away the angle that lies inside their circles */
function KNOB(z: number): number {
  const groove = (r: number) => 2 * Math.acos(Math.min(1, (r * r + 19.5 ** 2 - 16) / (2 * 19.5 * r)));
  return disk(15.5) + sum(15.5, 18 - z, 2000, (r) => r * (2 * Math.PI - 12 * groove(r)));
}
function AT(r: number, degrees: number): [number, number, number] {
  const a = (degrees * Math.PI) / 180;
  return [r * Math.cos(a), r * Math.sin(a), 5];
}
