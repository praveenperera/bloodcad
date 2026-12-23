import type { Target } from "../facts.ts";
import { FLAT, ROUND, at, bodies, bounds, holes, line, overhang, points, posts, section, starts, tunnels, volume } from "../say.ts";
import type { Vec } from "../vec.ts";

const PI = Math.PI;
/** The area of the nut pocket, from the distance between its flat sides */
const HEX = (13.3 ** 2 * Math.sqrt(3)) / 2;
const HOLE_TOPS = "The tops of the sideways holes are short arches that print without support. Nothing else hangs.";

export const level1: Target[] = [
  {
    id: "wall-plate", level: 1, title: "Wall plate with a cable hole",
    ask: "A flat cover plate for the wall with rounded corners, a large hole in the middle for cables, and four holes for countersunk screws so that the heads sit flush.",
    sizes: ["Plate 80 x 50 mm, 5 mm thick, corners rounded with a 6 mm radius", "Cable hole 20 mm across", "Screw holes 4.5 mm across, 64 mm apart along the length and 34 mm apart across it, centered on the plate", "Each screw hole widens at 90° to 9 mm at the front face"],
    placement: "Long side along x, middle of the plate at x = y = 0, back at z = 0, front at z = 5.",
    does: "Lies flat on the wall, holds with four screws whose heads do not stand out, and lets a plug 18 mm wide pass.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(5), bounds([-40, -25, 0], [40, 25, 5]),
      volume((80 * 50 - (4 - PI) * 36 - PI * 100 - 4 * PI * 2.25 ** 2) * 5 - 4 * ((PI * 2.25 * (2.25 ** 2 + 2.25 * 4.5 + 4.5 ** 2)) / 3 - PI * 2.25 ** 3), "part", 0.004,
        "0.4% covers curves cut into flat pieces. The four widened holes together are 1.7%, so leaving them out shows."),
      section("back half", "z", 1, 80 * 50 - (4 - PI) * 36 - PI * 100 - 4 * PI * 2.25 ** 2, 1, 5),
      line("two screw holes near the back", [-45, 17, 1], [45, 17, 1], [5.75, 4.5, 59.5, 4.5, 5.75], 0.1),
      holes("screw holes", 4.5, "z", at([0.2, 1, 2.6], CORNERS(32, 17, 0))), holes("cable hole across", 20, "z", at([0.2, 1, 4, 4.8], [[0, 0]])),
      ...[-17, 17].map((y) => line(`two screw holes near the front at y = ${y}`, [-45, y, 4.75], [45, y, 4.75], [3.75, 8.5, 55.5, 8.5, 3.75], 0.15, "part", "The hole is 8.5 mm wide 0.25 mm below the front. 0.15 mm covers flat pieces on a cone, whose width changes twice as fast as its depth.")),
      line("cable hole", [0, -30, 2.5], [0, 30, 2.5], [15, 20, 15], 0.1),
      points("rounded corners", CORNERS(37.8, 22.8, 2.5), CORNERS(39, 24, 2.5), "The points lie 0.6 mm inside and 1.1 mm outside the rounding, far more than the 0.05 mm that flat pieces cost."),
    ],
  },
  {
    id: "shelf-bracket", level: 1, title: "Shelf bracket with a brace",
    ask: "An angle bracket for a small shelf with a triangular brace in the corner. Two screws go into the wall and two into the shelf.",
    sizes: ["Shelf side 60 mm long, wall side 70 mm tall, both 40 mm wide and 6 mm thick", "Brace 6 mm thick, in the middle of the width. It meets the shelf side 50 mm and the wall side 60 mm from the outer corner", "Four screw holes 5.5 mm across, 24 mm apart across the width and centered on it, 45 mm from the outer corner on the shelf side and 55 mm on the wall side"],
    placement: "Outer corner along the y axis, shelf side along +x with its underside at z = 0, wall side along +z with its back at x = 0, middle of the width at y = 0.",
    does: "Carries a shelf without the corner opening up. A screwdriver reaches every screw past the brace.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(4), bounds([0, -20, 0], [60, 20, 70]),
      volume(60 * 40 * 6 + 6 * 40 * 64 + ((44 * 54) / 2) * 6 - 4 * PI * 2.75 ** 2 * 6),
      section("middle", "y", 0, 60 * 6 + 6 * 64 + (44 * 54) / 2, 1, 0),
      section("shelf side", "z", 3, 60 * 40 - 2 * PI * 2.75 ** 2, 1, 2),
      section("wall side", "x", 3, 70 * 40 - 2 * PI * 2.75 ** 2, 1, 2),
      line("brace thickness", [20, -25, 20], [20, 25, 20], [6]), line("wall side below the brace", [-5, 15, 30], [15, 15, 30], [6], 0.05, "part", FLAT, 5), line("shelf side beside the brace", [30, 15, -5], [30, 15, 15], [6], 0.05, "part", FLAT, 5),
      ...[20, 40].map((x) => line(`brace height at x = ${x}`, [x, 0, -5], [x, 0, 75], [6 + (54 * (50 - x)) / 44], 0.05, "part", FLAT, 5)),
      holes("shelf screw holes in place", 5.5, "z", at([0.2, 3, 5.8], [[45, -12], [45, 12]])), holes("wall screw holes in place", 5.5, "x", [0.2, 3, 5.8].flatMap((x): Vec[] => [[x, -12, 55], [x, 12, 55]])),
      line("shelf screw holes", [45, -25, 3], [45, 25, 3], [5.25, 5.5, 18.5, 5.5, 5.25], 0.1),
      line("wall screw holes", [3, -25, 55], [3, 25, 55], [5.25, 5.5, 18.5, 5.5, 5.25], 0.1),
      overhang(60, HOLE_TOPS),
      starts(),
    ],
  },
  {
    id: "parts-tray", level: 1, title: "Tray with six compartments",
    ask: "An open tray for screws and small parts, divided into six equal compartments. The dividers are lower than the outside walls.",
    sizes: ["Outside 120 x 80 x 30 mm", "Outside walls 2 mm, floor 2.4 mm", "Dividers 1.6 mm thick, their top 24 mm above the table", "Three compartments along the length, two across, all the same size"],
    placement: "Long side along x, middle at x = y = 0, underside at z = 0, open at the top.",
    does: "Keeps six kinds of parts apart, with no gaps under the dividers.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(0), bounds([-60, -40, 0], [60, 40, 30]),
      volume(120 * 80 * 30 - 116 * 76 * 27.6 + (2 * 1.6 * 76 + 1.6 * 116 - 2 * 1.6 * 1.6) * 21.6),
      section("compartments", "z", 10, 120 * 80 - 116 * 76 + 2 * 1.6 * 76 + 1.6 * 116 - 2 * 1.6 * 1.6, 1, 6),
      section("above the dividers", "z", 27, 120 * 80 - 116 * 76, 1, 1),
      ...[-20, 20].map((y) => line(`three compartments at y = ${y}`, [-65, y, 10], [65, y, 10], [2, 37.6, 1.6, 37.6, 1.6, 37.6, 2])),
      ...[-39, 0, 39].map((x) => line(`two compartments at x = ${x}`, [x + 0.5, -45, 10], [x + 0.5, 45, 10], [2, 37.2, 1.6, 37.2, 2])),
      ...[-39, 0, 39].flatMap((x) => [-20, 20].map((y) => line(`floor at ${x}, ${y}`, [x, y, -5], [x, y, 35], [2.4], 0.05, "part", FLAT, 5))),
      ...[[-39, 0], [1, 0], [39, 0], [-19.6, -20], [-19.6, 20], [19.6, -20], [19.6, 20]].map(([x, y]) => line(`divider height at ${x}, ${y}`, [x, y, -5], [x, y, 35], [24], 0.05, "part", FLAT, 5)),
      overhang(1, "Walls stand upright on a flat floor, so nothing hangs. 1 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
  {
    id: "electronics-box", level: 1, title: "Box for a circuit board",
    ask: "An open box for a circuit board. The board sits on four posts with screw holes. One end wall has a round hole for a cable gland, the other a slot for a flat plug.",
    sizes: ["Outside 90 x 60 x 35 mm, walls and floor 2.5 mm", "Posts 8 mm across, 8 mm tall above the floor, 70 mm apart along the length and 40 mm across, centered in the box", "Screw holes 3 mm across and 7 mm deep from the top of each post, with a flat bottom", "Cable hole 12.5 mm across, its middle 20 mm above the table, in the middle of the end wall at +x", "Slot 14 mm wide and 8 mm tall, from 12 to 20 mm above the table, in the middle of the end wall at -x"],
    placement: "Long side along x, middle at x = y = 0, underside at z = 0, open at the top.",
    does: "Holds a board level, with screws that do not come out at the bottom.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(2), bounds([-45, -30, 0], [45, 30, 35]),
      volume(90 * 60 * 35 - 85 * 55 * 32.5 + 4 * PI * 16 * 8 - 4 * PI * 2.25 * 7 - PI * 6.25 ** 2 * 2.5 - 14 * 8 * 2.5),
      section("posts", "z", 7, 90 * 60 - 85 * 55 + 4 * PI * (16 - 2.25), 5, 5),
      section("below the screw holes", "z", 3, 90 * 60 - 85 * 55 + 4 * PI * 16, 5, 1),
      line("two posts", [-50, 20, 7], [50, 20, 7], [2.5, 3.5, 2.5, 3, 2.5, 62, 2.5, 3, 2.5, 3.5, 2.5], 0.1),
      posts("posts in place", 8, "z", CORNERS(35, 20, 6)), holes("screw holes", 3, "z", at([3.7, 7, 10.3], CORNERS(35, 20, 0))),
      ...CORNERS(35, 20, 0).flatMap(([x, y]) => [line(`screw hole depth at ${x}, ${y}`, [x, y, -5], [x, y, 40], [3.5], 0.05, "part", FLAT, 5), line(`post height at ${x}, ${y}`, [x, y + 2.7, -5], [x, y + 2.7, 40], [10.5], 0.05, "part", FLAT, 5)]),
      line("floor", [0, 0, -5], [0, 0, 40], [2.5], 0.05, "part", FLAT, 5), line("side walls", [0, -35, 30], [0, 35, 30], [2.5, 55, 2.5]), line("end walls", [-50, 0, 30], [50, 0, 30], [2.5, 85, 2.5]),
      holes("cable hole in place", 12.5, "x", [[42.7, 0, 20], [43.75, 0, 20], [44.8, 0, 20]]),
      line("cable hole", [43.75, -35, 20], [43.75, 35, 20], [23.75, 12.5, 23.75], 0.1),
      line("slot width", [-43.75, -35, 16], [-43.75, 35, 16], [23, 14, 23]), ...[-44.8, -42.7].map((x) => line(`slot width at x = ${x}`, [x, -35, 16], [x, 35, 16], [23, 14, 23])),
      line("slot height", [-43.75, 0, -5], [-43.75, 0, 40], [12, 8, 15], 0.05, "part", FLAT, 5),
      overhang(80, "The flat top of the slot is 35 mm² and the arch of the cable hole 22 mm². Both are bridges that print without support."),
      starts("part", [{ what: "patch", count: 1, height: [19.9, 20.1], length: 14.5 }, { what: "patch", count: 1, height: [26, 26.3], length: 4.5 }],
        "The flat top of the slot is a bridge 14 mm long that the wall holds at both ends. The round top of the cable hole may close with a flat piece up to 4 mm long."),
    ],
  },
  {
    id: "pipe-saddle", level: 1, title: "Clip that holds a pipe on a wall",
    ask: "A clip that holds a 25 mm pipe on a flat wall. Seen from the end of the pipe, it is an upside-down U with a flat foot on each side. The pipe runs through the U, and one screw through each foot fastens the clip to the wall.",
    sizes: ["Opening for the pipe 25.5 mm wide. Its sides go straight up from the wall for 12.75 mm, and a half circle with a 12.75 mm radius closes it at the top", "The U and both feet 4 mm thick everywhere", "The whole clip 20 mm long, measured along the pipe", "62 mm from the outer end of one foot to the outer end of the other", "One screw hole 5 mm across through each foot, 50 mm apart from middle to middle and halfway along the 20 mm"],
    placement: "The wall is at z = 0, and the clip stands on it toward +z. The pipe runs along y, centered on x = 0. One foot points toward -x and the other toward +x. The clip reaches from y = -10 to 10.",
    does: "The pipe touches the wall. The clip goes over it with 0.25 mm of room on each side and 0.5 mm at the top, so it keeps the pipe in place without squeezing it.",
    files: ["part"], up: { part: [0, 1, 0] },
    facts: [
      bodies(1), tunnels(2), bounds([-31, -10, 0], [31, 10, 29.5]),
      volume(SADDLE() * 20 - 2 * PI * 2.5 ** 2 * 4),
      section("through the strap", "y", 5, SADDLE(), 1, 0),
      line("opening at the wall", [-35, 5, 0.2], [35, 5, 0.2], [18.25, 25.5, 18.25]),
      line("opening between the straight sides", [-20, 0, 9], [20, 0, 9], [4, 25.5, 4]),
      line("opening where the half circle begins", [-20, 0, 12.75], [20, 0, 12.75], [4, 25.5, 4], 0.1),
      line("strap at the top", [0, 0, -1], [0, 0, 35], [4], 0.1, "part", ROUND, 26.5),
      ...[-28, 28].map((x) => line(`foot at x = ${x}`, [x, 5, -2], [x, 5, 10], [4], 0.05, "part", FLAT, 2)),
      holes("screw holes", 5, "z", at([0.2, 2, 3.8], [[-25, 0], [25, 0]])),
      points("room around the pipe", STRAP(12.9, [0.2, 4, 8, 12], [15, 45, 75, 105, 135, 165]), STRAP(12.65, [0.2, 4, 8, 12], [15, 30, 45, 60, 75, 90, 105, 120, 135, 150, 165]), "The pipe has a 12.5 mm radius and the opening 12.75 mm. The points lie 0.1 mm inside the edge and 0.15 mm outside it, and flat pieces cost 0.05 mm."),
      points("strap", STRAP(14.75, [6, 9, 12], [30, 60, 90, 120, 150]), [...STRAP(12.55, [6, 9, 12], [30, 60, 90, 120, 150]), ...STRAP(16.95, [6, 9, 12], [30, 60, 90, 120, 150])], "The points lie in the middle of the strap and 0.2 mm outside it on both sides, more than flat pieces cost."),
      overhang(40, "Printed on its side, only the tops of the two screw holes hang, 14 mm² each. They are short arches."),
      starts(),
    ],
  },
  {
    id: "flanged-hub", level: 1, title: "Flanged hub with a nut pocket",
    ask: "A round hub on a flange, with a hole for an M8 bolt through the middle, a six-sided pocket at the top that keeps the nut from turning, and six screw holes around the flange.",
    sizes: ["Flange 40 mm across, 6 mm thick", "Hub 24 mm across, its top 26 mm above the table", "Bolt hole 8.4 mm across", "Nut pocket 13.3 mm between flat sides, 6.8 mm deep", "Six screw holes 3.4 mm across, evenly spaced on a circle 32 mm across"],
    placement: "Axis along z through x = y = 0, flange underside at z = 0. One screw hole lies on the +x axis. Two flat sides of the pocket face +x and -x.",
    does: "Takes an M8 nut, 13 mm across, flush with the top. The bolt can be tightened without holding the nut.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(7), bounds([-20, -20, 0], [20, 20, 26], "part", 0.1),
      volume(PI * 400 * 6 + PI * 144 * 20 - PI * 4.2 ** 2 * 26 - (HEX - PI * 4.2 ** 2) * 6.8 - 6 * PI * 1.7 ** 2 * 6),
      section("flange", "z", 3, PI * (400 - 4.2 ** 2 - 6 * 1.7 ** 2), 1, 7),
      section("hub", "z", 12, PI * (144 - 4.2 ** 2), 1, 1),
      section("nut pocket", "z", 23, PI * 144 - HEX, 1, 1),
      line("between the flat sides", [-15, 0, 23], [15, 0, 23], [5.35, 13.3, 5.35], 0.1),
      line("between the corners", [0, -15, 23], [0, 15, 23], [12 - 13.3 / Math.sqrt(3), (2 * 13.3) / Math.sqrt(3), 12 - 13.3 / Math.sqrt(3)], 0.1),
      line("pocket depth", [5.5, 0, -2], [5.5, 0, 30], [19.2], 0.05, "part", FLAT, 2),
      line("flange thickness", [14, 14, -2], [14, 14, 30], [6], 0.05, "part", FLAT, 2),
      posts("hub and flange", 24, "z", [[0, 0, 7], [0, 0, 25]]), posts("flange", 40, "z", [[0, 0, 3]]), holes("bolt hole", 8.4, "z", at([0.2, 1, 18, 19], [[0, 0]])),
      holes("screw holes", 3.4, "z", at([0.2, 3, 5.8], [0, 60, 120, 180, 240, 300].map((a) => [16 * Math.cos((a * PI) / 180), 16 * Math.sin((a * PI) / 180)]))),
      overhang(1, "Every wall is upright and the pocket opens upward. 1 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
];

/** The four points at these distances from the middle */
function CORNERS(x: number, y: number, z: number): Vec[] {
  return [[x, y, z], [-x, y, z], [x, -y, z], [-x, -y, z]];
}
/** Places at a distance from the middle line of the saddle: along both straight sides, and around the half circle above them */
function STRAP(off: number, heights: number[], angles: number[]): Vec[] {
  return [
    ...heights.flatMap((z): Vec[] => [[-off, 5, z], [off, 5, z]]),
    ...angles.map((a): Vec => [off * Math.cos((a * PI) / 180), 5, 12.75 + off * Math.sin((a * PI) / 180)]),
  ];
}
/** The area of the saddle from the side: half a ring, the two straight sides below it and the feet beside them */
function SADDLE(): number {
  return (PI / 2) * (16.75 ** 2 - 12.75 ** 2) + 2 * 4 * 12.75 + 2 * (31 - 16.75) * 4;
}
