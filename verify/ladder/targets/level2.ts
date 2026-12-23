import type { Target } from "../facts.ts";
import { cap, disk, frustum, hexagon, lens, rounded, sum } from "../hand.ts";
import { bed, blocked, bodies, bounds, free, gap, line, overhang, points, section, thin, tunnels, volume } from "../say.ts";
import { shift } from "../vec.ts";

/** How far a rounded bottom edge steps in at a height above its lowest point */
const inset = (radius: number, height: number) => (height >= radius ? 0 : radius - Math.sqrt(radius ** 2 - (radius - height) ** 2));

const THIN = "3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick.";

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
      gap("rim to wall", ["box", "lid"], [0.12, 0.25], "The drawn gap is 0.2 mm. Flat pieces in the corners may cost up to 0.05 mm on each part, and more than 0.25 mm would rattle.", { lid: shift(0, 0, 1) }),
      free("lid lifts off", [["box", "lid"]], 0.04, 10, (t) => ({ lid: shift(0, 0, 0.05 + 8 * t) }), "It starts 0.05 mm above the rim, because the closed lid touches the box. 0.04 mm leaves room for rounding in the file."),
      blocked("lid stays in place", ["box", "lid"], 5, {
        "0.5 mm along x": (t) => ({ lid: shift(0.5 * t, 0, 0.05) }), "0.5 mm along y": (t) => ({ lid: shift(0, 0.5 * t, 0.05) }), "0.2 mm down": (t) => ({ lid: shift(0, 0, -0.2 * t) }),
      }, "The gap is 0.2 mm, so 0.5 mm sideways always meets the wall. The closed lid rests on the box, so 0.2 mm down does too."),
      overhang(1, "Walls stand upright. 1 mm² covers slivers in the mesh.", "box"), overhang(1, "The lid prints on its flat top, with the rim standing up. 1 mm² covers slivers in the mesh.", "lid"),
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
      line("slots", [-55, 0, 1], [55, 0, 1], [50 - inset(4, 1) - 25.75, ...Array.from({ length: 15 }, (_, i) => (i % 2 ? 4.5 : 2.5)), 50 - inset(4, 1) - 25.75], 0.1),
      line("slot length", [3.5, -40, 1], [3.5, 40, 1], [32 - inset(4, 1) - 12, 24, 32 - inset(4, 1) - 12], 0.1),
      line("rounded long edge", [0, 28, 4], [0, 33, -1], [2], 0.1), line("rounded end", [46, 0, 4], [51, 0, -1], [2], 0.1),
      line("upright corner", [40, 22, 15], [49, 31, 15], [2], 0.1),
      points("roundings", [[48.5, 0, 1.5], [46, 28, 15]], [[49.5, 0, 0.5], [0, 31.5, 0.5], [48.5, 30.5, 15]], "Each point is at least 0.3 mm from the true surface, more than flat pieces cost."),
      thin(1.8, 0.002, "The walls are 2 mm. 1.8 mm leaves room for flat pieces on both sides, and 0.2% for edges of the slots."),
      overhang(800, "The rounding on the bed hangs more than 60° from upright over the last 30° of its curve, 2.1 mm long, around 290 mm of edge. That is 610 mm², all within 0.6 mm of the bed, so it prints. Coarse flat pieces may each cover 18° and add up to 9° of the curve. No other face may hang.", "part", 60),
      bed(4500, "The flat underside inside the rounding is 92 x 56 mm less the slots, about 4,640 mm²."),
    ],
  },
  {
    id: "name-tag", level: 2, title: "Tag with raised lettering",
    ask: "A tag to hang on a storage box. It says BOX 8 in bold raised letters without serifs, readable from the front, with a hole at the left end for a string.",
    sizes: ["Tag 70 x 24 mm, 3 mm thick, corners with a 4 mm radius", "Letters 12 mm tall and raised 1.2 mm, strokes 1.6 to 3 mm wide, not touching each other", "Hole 5 mm across, its middle 6 mm from the left end"],
    placement: "Long side along x, middle at x = y = 0, back at z = 0. The text reads from -x to +x with its top toward +y, and its height is centered at y = 0. It lies between x = -24 and x = 32.",
    does: "Can be read from the front and by touch, with the openings of B, O and 8 clear.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-35, -12, 0], [35, 12, 4.2]),
      { ...volume((rounded(70, 24, 4) - disk(2.5)) * 3 + 230, "part", 0.03, "The letters add between 100 and 370 mm³, which depends on the typeface. 3% allows for all of that and nothing more."), estimate: true } as Target["facts"][number],
      section("tag", "z", 1.5, rounded(70, 24, 4) - disk(2.5), 1, 1),
      { ...section("letters", "z", 3.6, 210, 4, 5, "part", 0.55, "Strokes of 1.6 to 3 mm give 95 to 325 mm² for these letters. B and 8 have two openings, O has one and X none, in any typeface that fits the request. Round letters may stand 0.4 mm above and below the straight ones."), holesInEach: [2, 1, 0, 2], reach: { y: [-6, 6, 0.4] } } as Target["facts"][number],
      line("string hole", [-29, -15, 1.5], [-29, 15, 1.5], [9.5, 5, 9.5], 0.1),
      points("text stays in its place", [], [[-25, 0, 3.6], [33, 0, 3.6], [0, 8, 3.6], [0, -8, 3.6]], "The points lie just outside the area given for the text."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh."),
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
      line("middle row", [-50, 0, 1.5], [50, 0, 1.5], [12.2, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 12.2], 0.1),
      line("row at 60°", [-50 * 0.5, -50 * Math.sqrt(0.75), 1.5], [50 * 0.5, 50 * Math.sqrt(0.75), 1.5], [12.2, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 1.6, 8, 12.2], 0.1),
      thin(1.5, 0.002, "The bars are 1.6 mm thick. 0.2% covers samples that fall on an edge."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh."),
    ],
  },
  {
    id: "scalloped-knob", level: 2, title: "Knob with finger grooves",
    ask: "A turning knob for a shaft with one flat side. It has twelve shallow grooves around it for grip and a beveled top edge.",
    sizes: ["36 mm across, 14 mm tall", "Twelve grooves over the full height, each part of a circle with a 4 mm radius centered 19.5 mm from the axis", "Top edge of the 36 mm round beveled 1.5 mm at 45°", "Shaft hole from below, 10 mm deep, 6.2 mm across, with a flat side 1.6 mm from the axis"],
    placement: "Axis along z through x = y = 0, underside at z = 0. One groove is centered on the +x axis and the flat side of the hole faces +x.",
    does: "Turns a 6 mm shaft with a 4.5 mm flat without slipping.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(0),
      volume(KNOB(0) * 12.5 + sum(0, 1.5, 100, (z) => KNOB(z)) - (disk(3.1) - cap(3.1, 1.6)) * 10),
      section("grooves and shaft hole", "z", 5, disk(18) - 12 * lens(18, 4, 19.5) - disk(3.1) + cap(3.1, 1.6), 1, 1),
      section("above the shaft hole", "z", 12, disk(18) - 12 * lens(18, 4, 19.5), 1, 0),
      line("through two grooves", [-20, 0, 5], [20, 0, 5], [12.4, 4.7, 13.9], 0.1), line("shaft hole across the flat", [0, -20, 5], [0, 20, 5], [12.4, 6.2, 12.4], 0.1),
      line("material above the shaft", [0, 0, -2], [0, 0, 16], [4]),
      line("beveled edge", [-20 * Math.cos(Math.PI / 12), -20 * Math.sin(Math.PI / 12), 13.25], [20 * Math.cos(Math.PI / 12), 20 * Math.sin(Math.PI / 12), 13.25], [34.5], 0.1),
      points("evenly spaced grooves", Array.from({ length: 12 }, (_, i) => AT(17.5, 15 + 30 * i)), Array.from({ length: 12 }, (_, i) => AT(16, 30 * i)), "The points lie 0.5 mm from the true surface, more than flat pieces cost."),
      overhang(32, "Only the ceiling of the shaft hole hangs, 26 mm². It is a 6 mm bridge."),
    ],
  },
  {
    id: "hose-adapter", level: 2, title: "Adapter between two hoses",
    ask: "A straight connector that joins a wide hose to a narrow one. Each end has three barbs that let the hose slide on and hold it there. A collar in the middle stops both hoses.",
    sizes: ["56 mm long", "Wide end, z = 0 to 24: three barbs of 8 mm, each growing from 19 to 21 mm across toward the collar", "Collar, z = 24 to 32: from 21 to 29 mm across in the first 4 mm, then 29 mm for 4 mm", "Narrow end, z = 32 to 56: three barbs of 8 mm, each shrinking from 15 to 13 mm across away from the collar", "Bore 15 mm across up to z = 28, narrowing evenly to 9 mm at z = 34, then 9 mm to the end"],
    placement: "Axis along z through x = y = 0, wide end at z = 0.",
    does: "Water flows through without a leak. No wall is thinner than 2 mm.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-14.5, -14.5, 0], [14.5, 14.5, 56], "part", 0.1),
      volume(3 * frustum(9.5, 10.5, 8) + frustum(10.5, 14.5, 4) + disk(14.5) * 4 + 3 * frustum(7.5, 6.5, 8) - disk(7.5) * 28 - frustum(7.5, 4.5, 6) - disk(4.5) * 22),
      section("wide end", "z", 12, disk(10) - disk(7.5), 1, 1, "part", 0.03, THIN), section("collar", "z", 30, disk(14.5) - disk(6.5), 1, 1), section("narrow end", "z", 52, disk(7) - disk(4.5), 1, 1, "part", 0.03, THIN),
      line("last wide barb", [-20, 0, 23], [20, 0, 23], [2.875, 15, 2.875], 0.1), line("foot of a wide barb", [-20, 0, 17], [20, 0, 17], [2.125, 15, 2.125], 0.1), line("first narrow barb", [0, -20, 33], [0, 20, 33], [2.375, 10, 2.375], 0.1),
      thin(1.7, 0.02, "The thinnest wall is 2 mm and slopes a little. 2% covers the sharp tips of the barbs."),
      overhang(100, "The two upper barbs start with a ledge 1 mm wide, 44 mm² each. That is one line of plastic, which prints without support."),
    ],
  },
];

/** The outline of the knob, `z` above the start of its bevel. At radius r, the grooves take away the angle that lies inside their circles */
function KNOB(z: number): number {
  const groove = (r: number) => 2 * Math.acos(Math.min(1, (r * r + 19.5 ** 2 - 16) / (2 * 19.5 * r)));
  return disk(15.5) + sum(15.5, 18 - z, 2000, (r) => r * (2 * Math.PI - 12 * groove(r)));
}
function AT(r: number, degrees: number): [number, number, number] {
  const a = (degrees * Math.PI) / 180;
  return [r * Math.cos(a), r * Math.sin(a), 5];
}
