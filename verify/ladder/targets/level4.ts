import type { Target } from "../facts.ts";
import { disk, frustum, rounded, sum } from "../hand.ts";
import { FLAT, ROUND, at, bed, blocked, bodies, bounds, free, gap, holes, line, overhang, points, posts, section, sharp, starts, sunk, thin, tunnels, volume } from "../say.ts";
import { shift, turn, type Vec } from "../vec.ts";

const Y: Vec = [0, 1, 0];
/** What a 2 mm rounding takes off the brace: 9 outer edges, 6 inner rims and 3 short ends, less where they meet */
const ROUND_OFF = (1 - Math.PI / 4) * 4 * (9 * 60 + 6 * 52);
/** The cut face of the wrist rest */
const REST = 70 * 18 - (1 - Math.PI / 4) * (64 + 9);
/** The area of one pocket, measured from the face of the right half. Its sides lie 0.15 mm outside the slanted sides of the key */
const POCKET = sum(0.15, 14.15, 1400, (x) => 12 + (6 * x) / 14 + 0.3 * Math.hypot(1, 3 / 14));

/** Points around the middle of each rounded corner of the duct */
const CORNERS = (r: number): Vec[] => [1, -1].flatMap((x) => [1, -1].flatMap((y) => [15, 45, 75].map((turn): Vec => {
  const a = (turn * Math.PI) / 180;
  return [x * (36 + r * Math.cos(a)), y * (16 + r * Math.sin(a)), 5];
})));
const BARRELS = [-16.2, -8.1, 0, 8.1, 16.2];
/** Points on the upper half of a circle around the axis of the hinge. The blocks of the plates join the lower half */
const ROUNDS = (radius: number, y: number): Vec[] => [15, 60, 105, 150].map((a) => [radius * Math.cos((a * Math.PI) / 180), y, 5 + radius * Math.sin((a * Math.PI) / 180)]);
/** The middle of each cone. It starts at the face of a left barrel, and the face of the right one lies 0.5 mm further */
const CONES = [-11.15, -5.05, 5.05, 11.15].map((y) => [y] as const);
/** Turns a point of one plate of the corner to the same place of all three */
const THREE = [([x, y, z]: Vec): Vec => [x, y, z], ([x, y, z]: Vec): Vec => [z, x, y], ([x, y, z]: Vec): Vec => [y, z, x]];
/** A point near each outside edge that ends at x = 60 or lies along x, at the same distance from both of its faces */
const EDGES = (d: number): Vec[] => [[30, d, d], [60 - d, d, 30], [60 - d, 30, d], [60 - d, 40, 8 - d], [60 - d, 8 - d, 40], [60 - d, 60 - d, 4]];
/** The radius of the crossbar */
const SWELL = (x: number) => { const R = (35 ** 2 + 3 ** 2) / 6; return 13 - R + Math.sqrt(R * R - x * x); };
/** Two keys of the same width, and what lies beside them in a line from edge to edge */
const KEYS = (width: number) => [width, 36 - width, width];
const GROOVE = (x: number) => 12 + (6 * x) / 14 + 0.3 * Math.hypot(1, 3 / 14);
const HALF = (file: "left" | "right", places: [number, number][]): Vec[] => places.flatMap(([y, z]) => [40, 200].map((x) => [file === "left" ? -x : x, y, z] as Vec));

export const level4: Target[] = [
  {
    id: "printed-hinge", level: 4, title: "Hinge printed in one go",
    ask: "A hinge that comes off the printer ready to use, with nothing to assemble: two plates joined by a row of barrel sections that turn on hidden cones.",
    sizes: ["Two plates 4 mm thick and 40 mm wide, reaching from 5.5 to 34 mm on each side of the hinge axis", "Five barrel sections 10 mm across and 7.6 mm long, 0.5 mm apart. The first, third and fifth belong to the left plate, the others to the right one. A block as thick as the plate joins each to its plate", "At each gap, a cone on the left plate's barrel reaches into the right plate's barrel. It is 7 mm across at its foot, 2 mm at its tip and 2.5 mm long", "The hollow around each cone has the same shape, moved back by the 0.5 mm of the gap"],
    placement: "Laid open flat as it prints: undersides at z = 0, axis along y at x = 0 and z = 5, left plate toward -x. The barrel reaches from y = -20 to 20.",
    does: "Folds by half a turn until the plates face each other, and never comes apart.",
    files: ["part"], pieces: { left: { file: "part", at: [-20, 0, 2] }, right: { file: "part", at: [20, 0, 2] } },
    facts: [
      bodies(2), tunnels(0, "left"), tunnels(0, "right"), bounds([-34, -20, 0], [34, 20, 10], "part", 0.1),
      volume(28.5 * 40 * 4 + 22.8 * BARREL() + 4 * frustum(3.5, 1, 2.5), "left"), volume(28.5 * 40 * 4 + 15.2 * BARREL() - 4 * frustum(3.5, 1, 2.5), "right"),
      line("barrel sections", [0, -25, 9], [0, 25, 9], [7.6, 0.5, 7.6, 0.5, 7.6, 0.5, 7.6, 0.5, 7.6], 0.05), line("cones along the axis", [0, -25, 5], [0, 25, 5], [10.1, 0.5, 2.6, 0.5, 12.6, 0.5, 2.6, 0.5, 10.1], 0.05),
      ...[-8.1, 8.1].map((y) => line(`plates at y = ${y}`, [-40, y, 2], [40, y, 2], [28.5, 1.5, 38], 0.08, "part", "Flat faces, and a round that the line meets at a slant.", 6)), ...[-16.2, 0, 16.2].map((y) => line(`plates at y = ${y}`, [-40, y, 2], [40, y, 2], [38, 1.5, 28.5], 0.08, "part", "Flat faces, and a round that the line meets at a slant.", 6)),
      ...[-20, 20].map((x) => line(`plate thickness at x = ${x}`, [x, 0, -5], [x, 0, 15], [4], 0.05, "part", FLAT, 5)),
      points("round barrels", BARRELS.flatMap((y) => ROUNDS(4.8, y)), BARRELS.flatMap((y) => ROUNDS(5.2, y)), "The points lie 0.2 mm on either side of the round, more than flat pieces cost."),
      points("cones in their hollows", CONES.flatMap(([y]) => [...ROUNDS(1.95, y), ...ROUNDS(3.05, y)]), CONES.flatMap(([y]) => ROUNDS(2.5, y)), "Halfway along a cone, its side is 2.25 mm from the axis and that of the hollow 2.75 mm. The points lie in the middle between them and 0.3 mm beyond each."),
      gap("joint", ["left", "right"], [0.25, 0.45], "The slanted sides of the cones are 0.35 mm apart. Below 0.25 mm most printers fuse them, and above 0.45 mm the hinge is loose."),
      free("folding", [["left", "right"]], 0.25, 24, (t) => ({ right: turn(Y, -180 * t, [0, 0, 5]) }), "The joint is round, so its room stays the same through the whole turn."),
      sunk("folding after the right plate has dropped", [["right", ["left"]]], 6, (t) => ({ right: turn(Y, -180 * t, [0, 0, 5]) })),
      blocked("stays together", ["left", "right"], 4, { "1.5 mm along x": (t) => ({ right: shift(1.5 * t, 0, 0) }), "1.5 mm against x": (t) => ({ right: shift(-1.5 * t, 0, 0) }), "1.5 mm up": (t) => ({ right: shift(0, 0, 1.5 * t) }), "1.5 mm down": (t) => ({ right: shift(0, 0, -1.5 * t) }), "1.5 mm along y": (t) => ({ right: shift(0, 1.5 * t, 0) }), "1.5 mm against y": (t) => ({ right: shift(0, -1.5 * t, 0) }) },
        "The cones have 0.5 mm of room in every direction, so 1.5 mm must meet them."),
      overhang(180, "The cones and their hollows lean 45°. Only the lowest 3.5 mm of the round barrels hang further, 0.8 mm above the bed at most, over 38 mm of barrel. That is 133 mm², and coarse flat pieces may each cover 16° of the round."),
      starts(),
    ],
  },
  {
    id: "duct-transition", level: 4, title: "Duct from square to round",
    ask: "An air duct that connects a wide rectangular outlet to a round hose. It changes smoothly from one shape to the other and also shifts to the side.",
    sizes: ["Walls 2 mm thick, measured level", "Rectangular end 80 x 40 mm outside with corners of 4 mm radius (76 x 36 mm inside with 2 mm), straight from z = 0 to 10", "Round end 50 mm across outside, its axis 20 mm further toward +x, straight from z = 80 to 100", "In between the outline changes evenly from one to the other"],
    placement: "Rectangular end on z = 0 with its middle at x = y = 0 and its long side along x. Round end around x = 20, y = 0.",
    does: "Leads air through without steps or narrow places, and prints standing up without support.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1), bounds([-40, -25, 0], [45, 25, 100], "part", 0.1),
      { ...volume(10 * (rounded(80, 40, 4) - rounded(76, 36, 2)) + 20 * (disk(25) - disk(23)) + 27000, "part", 0.06, "The straight ends are exact. In between, the wall is 2 mm thick, 70 mm tall and from 229 mm to 151 mm around, about 27,000 mm³ with its slant. 6% covers the ways to blend the two outlines and to measure the wall there."), estimate: true } as Target["facts"][number],
      section("rectangular end", "z", 5, rounded(80, 40, 4) - rounded(76, 36, 2), 1, 1), section("round end", "z", 90, disk(25) - disk(23), 1, 1, "part", 0.03, "3% covers curves cut into flat pieces, which take from both sides of a wall only 2 mm thick."),
      { ...section("halfway", "z", 45, 385, 1, 1, "part", 0.12, "Halfway, the outline is about 190 mm around, and the wall is 2 to 2.1 mm wide in a level cut. The outline lies in the middle between both ends, and 3 mm allows for different ways to blend them."), reach: { x: [-22.5, 42.5, 3], y: [-22.5, 22.5, 3] } } as Target["facts"][number],
      line("rectangular end along x", [-45, 0, 5], [45, 0, 5], [2, 76, 2]), line("rectangular end along y", [0, -25, 5], [0, 25, 5], [2, 36, 2]), posts("round end outside", 50, "z", [[20, 0, 82], [20, 0, 98]]), holes("round end inside", 46, "z", at([82, 98, 99.8], [[20, 0]])),
      points("rounded corners at the rectangular end", [...CORNERS(2.2), ...CORNERS(3.8)], [...CORNERS(1.8), ...CORNERS(4.2)], "The points lie 0.2 mm on either side of the 2 mm rounding inside and the 4 mm rounding outside, more than flat pieces cost."),
      points("clear way for the air", [], [10, 20, 30, 40, 50, 60, 70, 80].map((z) => [(20 * (z - 10)) / 70, 0, z] as Vec), "The points lie in the middle of the duct, at least 15 mm from its walls."),
      points("no bulges", [], [[-39, 0, 45], [49, 0, 45], [10, 30, 45], [10, -30, 45]], "The points lie at least 4 mm outside the outline halfway up."),
      thin(1.5, 0.02, "The wall is 2 mm. 1.5 mm allows for a wall measured level instead of straight through, and 2% covers the rims."),
      overhang(5, "The steepest side leans by about 30°. 5 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
  {
    id: "t-grip", level: 4, title: "T-shaped grip for screwdriver bits",
    ask: "A T-shaped handle that lies well in the fist. The crossbar swells a little in the middle and has round ends, and the stem grows out of it in a soft curve instead of a corner. Bits with a 1/4 inch hexagon go into the stem.",
    sizes: ["Crossbar 90 mm long. It is 26 mm across in the middle and narrows along a flat arc to 20 mm at 35 mm from the middle. Each end is half a ball with a 10 mm radius", "Stem 18 mm across, its end 50 mm below the axis of the crossbar", "Blend with an 8 mm radius all around where the stem meets the crossbar", "Bit hole with six sides, 6.5 mm between flat sides, 15 mm deep with a flat end"],
    placement: "Crossbar along x with its middle at the origin, stem along -z with its end at z = -50. Two flat sides of the bit hole face +x and -x.",
    does: "Turns a screw hard without an edge that hurts the hand.",
    files: ["part"], supports: { part: "under both arms" },
    facts: [
      bodies(1), tunnels(0), bounds([-45, -13, -50], [45, 13, 13], "part", 0.1),
      { ...volume(GRIP() + 900, "part", 0.03, "The crossbar and the stem are worked out exactly, and the blend adds 600 to 1,200 mm³. 3% allows for ways to run the blend out on the curved bar."), estimate: true } as Target["facts"][number],
      line("middle of the crossbar", [0, -20, 0], [0, 20, 0], [26], 0.1), line("crossbar near its ends", [35, -20, 0], [35, 20, 0], [20], 0.1), line("length", [-50, 0, 0], [50, 0, 0], [90], 0.1),
      line("stem", [-20, 0, -33], [20, 0, -33], [18], 0.1), posts("stem in place", 18, "z", [[0, 0, -30], [0, 0, -49]]), ...[-35, -20, 20, 35].map((x) => line(`height of the crossbar at x = ${x}`, [x, 0, -20], [x, 0, 20], [2 * SWELL(x)], 0.1)), section("stem with bit hole", "z", -45, disk(9) - (6.5 ** 2 * Math.sqrt(3)) / 2, 1, 1),
      line("depth of the bit hole", [0, 0, -52], [0, 0, 20], [48], 0.1, "part", ROUND, 17), line("between the flat sides", [-12, 0, -45], [12, 0, -45], [5.75, 6.5, 5.75], 0.1),
      { ...holes("bit hole", 6.5, "z", at([-49.8, -49, -36], [[0, 0]])), material: 3.95, why: "A circle just inside the flat sides has to be open. A circle outside the corners, which lie 3.75 mm from the axis, has to be solid." },
      points("soft curve at the stem", [[10.4, 0, -14.2], [-10.4, 0, -14.2]], [[13, 0, -16.8], [-13, 0, -16.8], [18, 0, -14]], "In the corner between bar and stem, the 8 mm blend fills 3.3 mm along the diagonal. The points lie 2 mm and 5.6 mm along it, so a blend of 5 to 12 mm passes."),
      sharp(205, "Only the end of the stem and the bit hole have edges: 57 mm around the stem, 23 mm around the hole, 90 mm along its six corners and 23 mm at its flat end. That is 193 mm. Everything the hand touches bends by less than 45° at any edge."),
      starts("part", [{ what: "patch", count: 1, height: [14.9, 15.1], length: 7.7 }, { what: "patch", count: 6, height: [36.9, 40.4], length: 32 }, { what: "edge", count: 6, height: [36.9, 40.4], length: 32 }],
        "The end of the bit hole is a bridge 7.5 mm long. The undersides of both arms rest on supports, and coarse flat pieces may meet there in edges."),
    ],
  },
  {
    id: "rounded-corner", level: 4, title: "Corner brace with soft edges",
    ask: "A strong corner piece for a box: three square plates that meet at right angles. The inside corners are filled with a wide rounding, also where all three meet, and every outside edge is rounded so that nobody gets scratched.",
    sizes: ["Three plates 60 x 60 mm, 8 mm thick, sharing one corner", "Inside edges with an 8 mm radius, meeting in a ball-shaped corner with the same radius", "All other edges with a 2 mm radius, except around the holes", "One screw hole 5 mm across straight through each plate, 38 mm from both of the other plates' outer faces"],
    placement: "Shared outer corner at the origin, plates along the planes x = 0, y = 0 and z = 0, everything toward +x, +y and +z.",
    does: "Spreads the load at the corner and has no sharp edge outside of the screw holes.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(3), bounds([0, 0, 0], [60, 60, 60], "part", 0.1),
      volume(60 ** 3 - 52 ** 3 + 3 * 44 * (1 - Math.PI / 4) * 64 + 8 ** 3 - disk(8) * 8 / 6 - ROUND_OFF - 3 * disk(2.5) * 8),
      ...THREE.flatMap((turned, i) => [line(`thickness of plate ${"xyz"[(i + 2) % 3]}`, turned([48, 25, -5]), turned([48, 25, 65]), [8], 0.05, "part", FLAT, 5), holes(`screw hole in plate ${"xyz"[(i + 2) % 3]}`, 5, turned([0, 0, 1]), at([0.2, 1, 7, 7.8], [[38, 38]]).map(turned))]),
      points("roundings inside", [[10, 10, 40], [10, 40, 10], [40, 10, 10], [10.8, 10.8, 10.8]], [[11, 11, 40], [11, 40, 11], [40, 11, 11], [12, 12, 12]], "The surface of the rounding lies at 10.34 in a plain edge and at 11.38 where three meet. The points are at least 0.5 mm away from it."),
      points("roundings outside", [...THREE.flatMap((turned) => EDGES(0.8).map(turned)), [1.2, 1.2, 1.2]], [...THREE.flatMap((turned) => EDGES(0.45).map(turned)), [0.5, 0.5, 0.5]], "In each plain edge, the surface of the rounding lies 0.59 mm from both faces. The points lie at 0.45 and 0.8 mm, so a radius of 1.6 to 2.7 mm passes. Where three edges meet, the surface lies at 0.85 mm."),
      sharp(105, "Only the six rims of the screw holes may be sharp, 94 mm together. Everything else bends by less than 45° at any edge."),
    ],
  },
  {
    id: "lattice-panel", level: 4, title: "Light panel with a lattice core",
    ask: "A stiff and light panel: two thin skins held apart by a lattice of slanted round struts, open at the sides.",
    sizes: ["48 x 48 mm, 20 mm thick, both skins 2 mm", "Between the skins, 4 x 4 cells of 12 x 12 mm that are 16 mm tall", "Each cell has four struts 2.4 mm across that run from its bottom corners through its middle to the opposite top corners", "Struts are trimmed flush at the sides of the panel"],
    placement: "One corner at the origin, panel toward +x and +y, underside at z = 0. The middle lines of the struts start at z = 2 and end at z = 18.",
    does: "Weighs less than half of a solid panel and prints without support inside.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(111, "part", "Each of the 16 crossings joins the two skins through 8 half struts. 128 half struts between 18 places leave 128 - 18 + 1 = 111 ways through."),
      bounds([0, 0, 0], [48, 48, 20]), volume(48 * 48 * 4 + 128 * STRUTS(), "part", 0.015, "1.5% covers curves cut into flat pieces, which matter on struts this thin. One strut is 1%, but a missing one changes the count of the ways through."),
      section("skin", "z", 1, 48 * 48, 1, 0), section("struts below the crossings", "z", 6, (64 * disk(1.2) * Math.sqrt(136)) / 8, 64, 0, "part", 0.03, "3% covers curves cut into flat pieces on struts 2.4 mm across."), section("struts above the crossings", "z", 14, (64 * disk(1.2) * Math.sqrt(136)) / 8, 64, 0, "part", 0.03, "3% covers curves cut into flat pieces on struts 2.4 mm across."),
      section("crossings", "z", 10, 16 * CROSSING(), 16, 0, "part", 0.04, "4% covers curves cut into flat pieces and small balls or roundings in the crossings."),
      ...[[1, 1], [-1, 1], [1, -1], [-1, -1]].map(([x, y]) => posts(`struts toward ${x > 0 ? "+" : "-"}x ${y > 0 ? "+" : "-"}y`, 2.4, [6 * x, 6 * y, 8], [0, 1, 2, 3].flatMap((i) => [0, 1, 2, 3].flatMap((j) => [-4, 4].map((z) => [12 * i + 6 + 0.75 * x * z, 12 * j + 6 + 0.75 * y * z, 10 + z] as Vec))))),
      ...[[6, 12], [24, 18], [42, 36]].map(([x, y]) => line(`skins at ${x}, ${y}`, [x, y, -5], [x, y, 25], [2, 16, 2])),
      points("struts and gaps", [[6, 6, 10], [42, 42, 10], [9, 9, 14], [27, 33, 6]], [[12, 12, 10], [6, 12, 6], [24, 18, 14], [30, 24, 10]], "The points lie on middle lines of struts, or at least 2 mm from the next strut."),
      overhang(2300, "The struts lean 47° from upright. The upper skin starts as bridges of at most 12 mm from strut to strut, 2,304 mm² less the struts."),
      starts("part", [{ what: "patch", count: 1, height: [17.9, 18.1], length: 68 }],
        "The upper skin starts all at once, as bridges of at most 12 mm from strut to strut."),
    ],
  },
  {
    id: "split-wrist-rest", level: 4, title: "Long wrist rest in two halves",
    ask: "A wrist rest as long as my keyboard. It does not fit on the printer, so it comes in two halves that push together from above and then hold like a puzzle.",
    sizes: ["440 x 70 x 18 mm when joined, split in the middle", "Upper long edge at the front (y = -35) rounded with an 8 mm radius, at the back with 3 mm", "The left half has two keys as tall as the whole part. Each reaches 14 mm out of the face and widens evenly from 12 mm to 18 mm. Their middles are 18 mm in front of and behind the middle of the part", "The right half has matching pockets, 0.15 mm larger all around, and its face is 0.15 mm away from the face of the left half"],
    placement: "Both halves joined: long side along x, middle at y = 0, underside at z = 0. The face of the left half is at x = 0 and the face of the right half at x = 0.15. The outer ends are at x = -220 and 220.",
    does: "Each half fits on a 256 mm bed. Joined, the halves cannot be pulled apart or shifted, only lifted out.",
    files: ["left", "right"],
    facts: [
      bodies(1, "left"), bodies(1, "right"), tunnels(0, "left"), tunnels(0, "right"),
      bounds([-220, -35, 0], [14, 35, 18], "left"), bounds([0.15, -35, 0], [220, 35, 18], "right"),
      volume(REST * 220 + 2 * 15 * 14 * 18, "left", 0.003, "0.3% covers curves cut into flat pieces. The keys are 2.8%."), volume(REST * 219.85 - 2 * POCKET * 18, "right", 0.003, "0.3% covers curves cut into flat pieces. The pockets are 2.8%."),
      section("left half", "x", -100, REST, 1, 0, "left", 0.003, "0.3% covers curves cut into flat pieces. The roundings are 1.2%."), section("right half", "x", 100, REST, 1, 0, "right", 0.003, "0.3% covers curves cut into flat pieces. The roundings are 1.2%."),
      ...[1, 7, 13].flatMap((x) => [line(`keys at x = ${x}`, [x, -40, 5], [x, 40, 5], KEYS(12 + (6 * x) / 14), 0.05, "left"), line(`pockets at x = ${x}`, [x, -40, 5], [x, 40, 5], [35 - 18 - GROOVE(x) / 2, GROOVE(x), 36 - GROOVE(x), GROOVE(x), 35 - 18 - GROOVE(x) / 2], 0.05, "right")]),
      ...[-18, 18].flatMap((y) => [line(`reach of the key at y = ${y}`, [-230, y, 5], [230, y, 5], [234], 0.05, "left", FLAT, 10), line(`depth of the pocket at y = ${y}`, [-230, y, 5], [230, y, 5], [220 - 14.15], 0.05, "right", FLAT, 244.15)]),
      gap("joint", ["left", "right"], [0.1, 0.18], "The drawn gap is 0.15 mm with flat faces only. Below 0.1 mm the halves do not go together, above 0.18 mm they are loose."),
      free("goes in from above", [["left", "right"]], 0.1, 8, (t) => ({ right: shift(0, 0, 20 * t) }), "All faces of the joint are upright, so the gap stays the same."),
      blocked("holds together", ["left", "right"], 4, { "1.5 mm apart": (t) => ({ right: shift(1.5 * t, 0, 0) }), "1 mm together": (t) => ({ right: shift(-t, 0, 0) }), "1 mm along y": (t) => ({ right: shift(0, t, 0) }), "1 mm against y": (t) => ({ right: shift(0, -t, 0) }) }, "The slanted sides of the keys lean 12°, so 0.15 mm of gap allows 0.72 mm of pull and 0.15 mm of any other shift."),
      ...(["left", "right"] as const).map((file) => points(`rounded edges of the ${file} half`, HALF(file, [[-32.4, 15.4], [33.9, 16.9]]), HALF(file, [[-33, 16], [34.4, 17.4]]), "At 45°, the surface lies 2.34 mm from both faces in front and 0.88 mm at the back. The points lie at least 0.3 mm away from it.", file)),
      overhang(1, "Everything rises straight up or leans inward. 1 mm² covers slivers in the mesh.", "left"), overhang(1, "Everything rises straight up or leans inward. 1 mm² covers slivers in the mesh.", "right"), bed(15000, "The whole underside lies flat, 15,400 mm² and more.", "left"),
      starts("left"), starts("right"),
    ],
  },
];

/** The cut face of one barrel section of the hinge: a round, and the block that joins it to its plate */
function BARREL(): number {
  return disk(5) + sum(0, 4, 4000, (z) => 5.5 - Math.sqrt(25 - (5 - z) ** 2));
}
/** The grip without its blend: the turned crossbar, and the stem up to the surface of the bar, less the bit hole */
function GRIP(): number {
  // the arc through 10, 13 and 10 mm at x = -35, 0 and 35
  const R = (35 ** 2 + 3 ** 2) / 6, radius = (x: number) => 13 - R + Math.sqrt(R * R - x * x);
  const bar = sum(-35, 35, 2000, (x) => disk(radius(x))) + disk(10) * (40 / 3);
  const stem = sum(-9, 9, 600, (x) => { const y = Math.sqrt(81 - x * x); return sum(-y, y, 200, (v) => 50 - Math.sqrt(radius(x) ** 2 - v * v)); });
  return bar + stem - ((6.5 ** 2 * Math.sqrt(3)) / 2) * 15;
}
/** How far a point lies from the middle line of the nearest strut in a cell of 12 x 12 x 16 mm, measured from its middle */
function toStrut(x: number, y: number, z: number): number {
  const way = [6, 6, 8].map((c) => c / Math.sqrt(136));
  // by symmetry the nearest strut is the one that leaves toward the same corner
  const along = Math.abs(x) * way[0] + Math.abs(y) * way[1] + Math.abs(z) * way[2];
  return Math.sqrt(Math.max(0, x * x + y * y + z * z - along * along));
}
/** The volume of one eighth of the struts in a cell, by small cubes */
function STRUTS(): number {
  let inside = 0;
  for (let i = 0; i < 100; i++) for (let j = 0; j < 100; j++) for (let k = 0; k < 130; k++) if (toStrut((i + 0.5) * 0.06, (j + 0.5) * 0.06, ((k + 0.5) * 8) / 130) < 1.2) inside++;
  return (inside * 0.06 * 0.06 * 8) / 130;
}
/** The cut face of one crossing at half height */
function CROSSING(): number {
  let inside = 0;
  for (let i = 0; i < 400; i++) for (let j = 0; j < 400; j++) if (toStrut((i + 0.5) * 0.01, (j + 0.5) * 0.01, 0) < 1.2) inside++;
  return 4 * inside * 0.0001;
}
