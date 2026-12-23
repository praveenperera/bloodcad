import type { Target } from "../facts.ts";
import { disk, gearArea, rounded, sum, toothAngle } from "../hand.ts";
import { FLAT, ROUND, at, bed, blocked, bodies, bounds, free, gap, holes, line, overhang, pattern, points, posts, ridge, section, starts, sunk, teeth, thin, tunnels, volume } from "../say.ts";
import { shift, then, turn, type Move } from "../vec.ts";

const Z = [0, 0, 1] as [number, number, number], Y = [0, 1, 0] as [number, number, number];
/** The lid of the jar, turned open. One turn lifts it by the pitch */
const unscrew = (turns: number, lift = 0): Move => then(turn(Z, 360 * turns), shift(0, 0, 4 * turns + lift));
/** Material in the thread of the jar or lid: the tooth is 2.6 mm wide at its root and 0.8 mm at its crest, 1.5 mm further */
/** The ridge that the jar and its lid share */
const TWIST = { pitch: 4, turns: 2.5, foot: 2.6, crest: 0.8 };
const heft = (root: number, crest: number) => 2.5 * 2 * Math.PI * ((root + crest) / 2) * ((2.6 + 0.8) / 2) * 1.5;
const ROOT = "One circle lies 0.15 mm below the roots of the teeth and the other 0.15 mm beyond their tips, more than flat pieces cost.";
const THREAD = "The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest.";
const RIBS = sum(23.6, 29.6, 600, (z) => { const l = 116 - (12 * z) / 32, w = 76 - (12 * z) / 32; return 3 * 1.6 * w + 1.6 * l - 3 * 1.6 ** 2; });

/** The oval of the bar, 10 x 16 mm, cut 5 mm from its middle */
const LEG = 10 * Math.sqrt(1 - (5 / 8) ** 2);

/** The middles of the holes in the vent grille */
const VENTS = Array.from({ length: 37 }, (_, i) => i - 18).flatMap((row) => { const count = row % 2 ? 30 : 31; return Array.from({ length: count }, (_, i) => [7 * (i - (count - 1) / 2), 6 * row, 1.5] as [number, number, number]); });
const GRILLE = rounded(240, 240, 10) - 1129 * disk(2.5) - 4 * disk(2.25);
const PIERCED = "The holes have 16 m of edge in all. Pieces 0.05 mm inside or outside the true circles change the area by up to 1.7%. Other facts count the holes.";
const CORNERS = (radius: number) => [0, 90, 180, 270].flatMap((quarter) => [15, 45, 75].map((a) => { const at = ((quarter + a) * Math.PI) / 180, x = quarter === 0 || quarter === 270 ? 110 : -110, y = quarter < 180 ? 110 : -110; return [x + radius * Math.cos(at), y + radius * Math.sin(at), 1.5] as [number, number, number]; }));

export const level3: Target[] = [
  {
    id: "screw-jar", level: 3, title: "Jar with a screw lid",
    ask: "A small round jar with a screw lid for spices or screws. The lid turns on easily by hand and holds when I lift the jar by it.",
    sizes: ["Jar 60 mm across and 50 mm tall, inside 47 mm across, floor 3 mm", "At z = 36 the jar steps in to a neck 52 mm across, which leaves a flat shoulder", "Right-hand thread on the neck: 4 mm rise per turn, 2.5 turns between z = 37 and 50, 1.5 mm tall. The ridge has straight sides and is 2.6 mm wide at the neck and 0.8 mm at its crest. Each end may run out over the last sixth of a turn", "Lid 64 mm across, from z = 37.4 to 53.4, its top 3 mm thick", "Inside of the lid 56 mm across, with a matching ridge that points inward. It has the same shape and also 2.5 turns, between the open end of the lid and its top"],
    placement: "Both parts as they sit when closed: axis along z through x = y = 0, underside of the jar at z = 0, 0.4 mm of air between the rim of the jar and the lid. The thread may start at any angle.",
    does: "The lid screws off with about two and a half turns to the left. It cannot be pulled off, and there is at least 0.25 mm of air all around the thread.",
    files: ["jar", "lid"], up: { lid: [0, 0, -1] },
    align: [{ piece: "lid", against: "jar", turn: (t) => turn(Z, 360 * t), tries: 72, why: "The request leaves the start of the thread open, so the checker first turns the lid to where it has the most room." }],
    facts: [
      bodies(1, "jar"), bodies(1, "lid"), tunnels(0, "jar"), tunnels(0, "lid"),
      { ...bounds([-30, -30, 0], [30, 30, 50], "jar", 0.1) }, bounds([-32, -32, 37.4], [32, 32, 53.4], "lid", 0.1),
      volume(disk(30) * 36 + disk(26) * 14 - disk(23.5) * 47 + heft(26, 27.5), "jar", 0.02, "2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly."),
      volume(disk(32) * 16 - disk(28) * 13 + heft(28, 26.5), "lid", 0.02, "2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly."),
      section("jar wall", "z", 20, disk(30) - disk(23.5), 1, 1, "jar"),
      line("floor", [5, 5, -5], [5, 5, 55], [3], 0.05, "jar", FLAT, 5), line("lid top", [5, 5, 30], [5, 5, 60], [3], 0.05, "lid", FLAT, 20.4),
      posts("jar outside", 60, "z", [[0, 0, 2], [0, 0, 35.5]], "jar"), holes("jar inside", 47, "z", at([3.2, 4, 49, 49.8], [[0, 0]]), "jar"), line("shoulder", [28.7, 0, -5], [28.7, 0, 55], [36], 0.05, "jar", FLAT, 5),
      posts("bare neck", 52, "z", [[0, 0, 36.5]], "jar"), { ...posts("neck", 52, "z", [[0, 0, 39], [0, 0, 43], [0, 0, 48]], "jar"), air: 27.65, why: THREAD },
      posts("lid outside", 64, "z", [[0, 0, 38], [0, 0, 53]], "lid"), { ...holes("lid inside", 56, "z", [[0, 0, 38], [0, 0, 44], [0, 0, 50]], "lid"), air: 26.35, why: THREAD },
      ...ridge("jar", { ...TWIST, radius: 26, tall: 1.5 }, 37, 50), ...ridge("lid", { ...TWIST, radius: 28, tall: -1.5 }, 37.4, 50.4),
      gap("thread, closed", ["jar", "lid"], [0.25, 0.55], "The drawn sizes leave 0.4 mm at the rim and 0.5 mm at the thread. Less than 0.25 mm binds on most printers, and more than 0.55 mm is not a thread of this size."),
      free("lid unscrews", [["jar", "lid"]], 0.25, 30, (t) => ({ lid: unscrew(3.5 * t) }), "The same room as in the closed lid, over three and a half turns. That is more than the thread is long, so the lid ends up free."),
      blocked("lid holds", ["jar", "lid"], 12, { "2 mm straight up": (t) => ({ lid: shift(0, 0, 2 * t) }), "1 mm down": (t) => ({ lid: shift(0, 0, -t) }), "a turn to the right": (t) => ({ lid: unscrew(-t) }) },
        "The ridges have at most 0.6 mm of play along the axis, so 2 mm without turning must meet the thread. The rim stops the lid after 0.4 mm."),
      overhang(900, "The lower side of the ridge leans 59° from upright, 1.75 mm wide over 420 mm of thread, which is 740 mm². Each layer reaches 0.33 mm beyond the one below, less than the width of a line of plastic, so it prints well. The step to the neck faces up.", "jar"),
      starts("jar"),
    ],
  },
  {
    id: "snap-cover", level: 3, title: "Cover that clips into a frame",
    ask: "A frame with two slots, and a cover with two springy arms that click through the slots. Small hooks at the ends of the arms hold the cover down until someone squeezes the arms together.",
    sizes: ["Frame 60 x 30 x 8 mm", "Two slots straight through the frame, from 16.2 to 20.3 mm from the middle, 8.6 mm wide, one at each end", "Cover plate 60 x 30 x 3 mm", "Two arms 2 mm thick and 8 mm wide, their outside 20 mm from the middle. Slots and arms are centered on the 30 mm width", "Hooks as wide as the arms, reaching 1.5 mm further out. Their flat top lies 0.2 mm below the frame, their outside is upright for 2 mm and then slants straight back to the arm over 2 mm"],
    placement: "Both parts as they sit when clipped in: middle at x = y = 0, long side along x, frame from z = 0 to 8, cover plate from z = 8.2 to 11.2, arms down to z = -4.2.",
    does: "Stays closed when pulled, and comes out once the hooks have moved 1.3 mm inward. The slots leave the arms room for that. The hooks are small enough to print hanging over.",
    files: ["frame", "cover"], up: { cover: [0, 0, -1] },
    facts: [
      bodies(1, "frame"), bodies(1, "cover"), tunnels(2, "frame"), tunnels(0, "cover"),
      bounds([-30, -15, 0], [30, 15, 8], "frame"), bounds([-30, -15, -4.2], [30, 15, 11.2], "cover"),
      volume(60 * 30 * 8 - 2 * 4.1 * 8.6 * 8, "frame"), volume(60 * 30 * 3 + 2 * 8 * (2 * 12.4 + 1.5 * 2 + 1.5), "cover"),
      line("slots", [-35, 0, 4], [35, 0, 4], [9.7, 4.1, 32.4, 4.1, 9.7], 0.05, "frame"), ...[0.2, 7.8].map((z) => line(`slots at z = ${z}`, [-35, 0, z], [35, 0, z], [9.7, 4.1, 32.4, 4.1, 9.7], 0.05, "frame")), ...[-20, -16.5, 16.5, 20].map((x) => line(`slot width at x = ${x}`, [x, -20, 4], [x, 20, 4], [10.7, 8.6, 10.7], 0.05, "frame")),
      line("arms", [-35, 0, 4], [35, 0, 4], [2, 36, 2], 0.05, "cover"), ...[-19, 19].flatMap((x) => [line(`arm width at x = ${x}`, [x, -20, 4], [x, 20, 4], [8], 0.05, "cover"), line(`arm length at x = ${x}`, [x, 0, -6], [x, 0, 15], [15.4], 0.05, "cover", FLAT, 1.8)]),
      ...[-21, 21].flatMap((x) => [line(`hook width at x = ${x}`, [x, -20, -1], [x, 20, -1], [8], 0.05, "cover"), line(`hook height at x = ${x}`, [x, 0, -6], [x, 0, 15], [8 / 3, 8.4, 3], 0.05, "cover", FLAT, 6 - 4.2 + 4 / 3)]),
      line("slanted hook tips", [-35, 0, -3.2], [35, 0, -3.2], [2.75, 36, 2.75], 0.05, "cover"), line("hooks", [-35, 0, -1], [35, 0, -1], [3.5, 36, 3.5], 0.05, "cover"),
      gap("cover in frame", ["frame", "cover"], [0.12, 0.3], "The drawn gap is 0.2 mm above and below the frame and 0.3 mm around the arms. Below 0.12 mm the parts stick, above 0.3 mm the cover rattles."),
      blocked("cover holds", ["frame", "cover"], 4, { "1 mm up": (t) => ({ cover: shift(0, 0, t) }), "1 mm down": (t) => ({ cover: shift(0, 0, -t) }), "1 mm along x": (t) => ({ cover: shift(t, 0, 0) }), "1 mm against x": (t) => ({ cover: shift(-t, 0, 0) }), "1 mm along y": (t) => ({ cover: shift(0, t, 0) }), "1 mm against y": (t) => ({ cover: shift(0, -t, 0) }) },
        "No gap in the request is wider than 0.3 mm, so 1 mm always meets the frame. The hooks reach 1.2 mm under it."),
      overhang(28, "The cover prints on its flat top. The two hooks then hang over by 1.5 x 8 mm each, 24 mm² together, which is short enough to print.", "cover"),
      starts("cover", [{ what: "patch", count: 2, height: [11.3, 11.5], length: 8.3 }],
        "Each hook starts with a flat ledge that the arm holds along its whole width of 8 mm. It reaches out 1.5 mm, which is short enough to print."),
      thin(1.9, 0.09, "The arms are 2 mm thick, and only the slanted hook tips are thinner. Those are 3% of the surface.", "cover"),
    ],
  },
  {
    id: "ribbed-cover", level: 3, title: "Tapered cover with ribs",
    ask: "A light cover for a machine that is stiff although its walls are thin. The sides slant inward toward the top, and ribs under the top form a grid.",
    sizes: ["120 x 80 mm at the open bottom and 108 x 68 mm at the top, 32 mm tall, with straight slanted sides", "Walls 2 mm thick, measured level, and top 2.4 mm thick", "Ribs 1.6 mm thick that hang 6 mm down from the inside of the top and reach from wall to wall: one along the length in the middle, and three across it at x = -25, 0 and 25"],
    placement: "Middle at x = y = 0, long side along x, open bottom at z = 0, top at z = 32.",
    does: "Bends little when pressed in the middle, and prints upside down without support.",
    files: ["part"], up: { part: [0, 0, -1] },
    facts: [
      bodies(1), tunnels(0), bounds([-60, -40, 0], [60, 40, 32]),
      volume(sum(0, 32, 640, (z) => (120 - (12 * z) / 32) * (80 - (12 * z) / 32)) - sum(0, 29.6, 640, (z) => (116 - (12 * z) / 32) * (76 - (12 * z) / 32)) + RIBS),
      section("walls", "z", 12, 115.5 * 75.5 - 111.5 * 71.5, 1, 1),
      section("ribs", "z", 26, 110.25 * 70.25 - 106.25 * 66.25 + 3 * 1.6 * 66.25 + 1.6 * 106.25 - 3 * 1.6 ** 2, 1, 8),
      line("side walls", [-65, 10, 16], [65, 10, 16], [2, 110, 2]), line("ribs across", [-65, 10, 26], [65, 10, 26], [2, 27.325, 1.6, 23.4, 1.6, 23.4, 1.6, 27.325, 2]),
      line("top", [12, 10, -5], [12, 10, 40], [2.4], 0.05, "part", FLAT, 34.6), ...[[-25, 10], [0, 10], [25, 10], [12, 0], [-40, 0]].map(([x, y]) => line(`rib depth at ${x}, ${y}`, [x, y, -5], [x, y, 40], [8.4], 0.05, "part", FLAT, 28.6)), line("rib along the length", [12, -45, 26], [12, 45, 26], [2, 32.325, 1.6, 32.325, 2]),
      thin(1.5, 0.015, "The thinnest parts are the ribs at 1.6 mm. 1.5% covers the lowest 0.4 mm of the walls, where straight through a slanted wall means out at the bottom."),
      overhang(1, "Upside down, the walls lean outward by 11° only. 1 mm² covers slivers in the mesh."),
      starts(),
      bed(7200, "The top is 108 x 68 mm, 7,344 mm²."),
    ],
  },
  {
    id: "pin-hinge", level: 3, title: "Hinge with a loose pin",
    ask: "A door hinge made of two leaves and a pin that slides in from one end. Each leaf has two screw holes.",
    sizes: ["Leaves 60 mm long and 4 mm thick, reaching 36 mm to each side of the pin", "Five barrel sections 12 mm across and 11.6 mm long, 0.5 mm apart. The left leaf has the first, third and fifth, the right leaf the second and fourth", "Beside each barrel section of the other leaf, a leaf ends in a flat upright face, 6.5 mm from the pin axis", "Pin 5 mm across and 60 mm long, with a head 9 mm across and 2 mm thick. Hole for the pin 5.4 mm across", "Screw holes 4.5 mm across, 22 mm from the pin axis and 36 mm apart, centered on the length"],
    placement: "Laid open flat: undersides at z = 0, pin axis along y at x = 0 and z = 6, left leaf toward -x, right leaf toward +x. Leaves and pin reach from y = -30 to 30, and the head of the pin lies beyond y = 30, 0.2 mm away from the barrel.",
    does: "The right leaf swings half a turn, until it lies over the left one. The leaves cannot come apart while the pin is in.",
    files: ["left", "right", "pin"], up: { pin: [0, -1, 0] },
    facts: [
      bodies(1, "left"), bodies(1, "right"), bodies(1, "pin"), tunnels(5, "left", "Two screw holes and one bore in each of three barrel sections."), tunnels(4, "right", "Two screw holes and one bore in each of two barrel sections."),
      bounds([-36, -30, 0], [6, 30, 12], "left", 0.1), bounds([-6, -30, 0], [36, 30, 12], "right", 0.1),
      bounds([-4.5, -30, 1.5], [4.5, 32.2, 10.5], "pin", 0.1),
      volume(29.5 * 60 * 4 + 3 * 11.6 * KNUCKLE() - 2 * disk(2.25) * 4, "left"), volume(29.5 * 60 * 4 + 2 * 11.6 * KNUCKLE() - 2 * disk(2.25) * 4, "right"), volume(disk(2.5) * 60.2 + disk(4.5) * 2, "pin", 0.03, "3% covers curves cut into flat pieces, which matter more on a pin this thin. A pin 0.1 mm too thick or thin adds 4%."),
      line("barrel sections of the left leaf", [0, -35, 10.5], [0, 35, 10.5], [11.6, 12.6, 11.6, 12.6, 11.6], 0.1, "left"), line("barrel sections of the right leaf", [0, -35, 10.5], [0, 35, 10.5], [11.6, 12.6, 11.6], 0.1, "right"),
      holes("screw holes of the left leaf", 4.5, "z", at([0.2, 2, 3.8], [[-22, -18], [-22, 18]]), "left"), holes("screw holes of the right leaf", 4.5, "z", at([0.2, 2, 3.8], [[22, -18], [22, 18]]), "right"),
      holes("bores of the left leaf", 5.4, "y", [-24.2, 0, 24.2].map((y) => [0, y, 6]), "left"), holes("bores of the right leaf", 5.4, "y", [[0, -12.1, 6], [0, 12.1, 6]], "right"),
      posts("pin", 5, "y", [[0, -29, 6], [0, 0, 6], [0, 29.8, 6]], "pin"), posts("head of the pin", 9, "y", [[0, 31.2, 6]], "pin"), line("head thickness", [3.5, -35, 6], [3.5, 35, 6], [2], 0.05, "pin", FLAT, 65.2),
      ...[-12.1, 12.1].map((y) => line(`left leaf keeps away at y = ${y}`, [-40, y, 2], [10, y, 2], [29.5], 0.05, "left", FLAT, 4)), ...[-24.2, 0, 24.2].map((y) => line(`right leaf keeps away at y = ${y}`, [-10, y, 2], [40, y, 2], [29.5], 0.05, "right", FLAT, 16.5)),
      line("thickness of the left leaf", [-30, 0, -5], [-30, 0, 15], [4], 0.05, "left", FLAT, 5), line("thickness of the right leaf", [30, 0, -5], [30, 0, 15], [4], 0.05, "right", FLAT, 5),
      gap("between the leaves", ["left", "right"], [0.3, 0.55], "The drawn gap is 0.5 mm. Less than 0.3 mm would rub, and 0.05 mm covers flat pieces."),
      gap("pin in the right leaf", ["pin", "right"], [0.12, 0.25], "The drawn gap is 0.2 mm on each side. Flat pieces may cost 0.05 mm on each part."), gap("pin in the left leaf", ["pin", "left"], [0.12, 0.25], "The drawn gap is 0.2 mm on each side and under the head. Flat pieces may cost 0.05 mm on each part."),
      free("right leaf swings", [["left", "right"], ["pin", "right"]], 0.12, 36, (t) => ({ right: turn(Y, -180 * t, [0, 0, 6]) }), "The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part."),
      sunk("right leaf swings on a door", [["pin", ["left"]], ["right", ["left", "pin"]]], 6, (t) => ({ right: turn(Y, -180 * t, [0, 0, 6]) }), "With the head of the pin on top, the pin hangs from the left leaf and the right leaf stands on its barrels. Their faces are flat, so it stays at one height. 0.05 mm covers flat pieces.", [0, -1, 0]),
      sunk("right leaf swings on a table", [["pin", ["left"]], ["right", ["left", "pin"]]], 6, (t) => ({ right: turn(Y, -180 * t, [0, 0, 6]) })),
      free("pin slides out", [["pin", "left"], ["pin", "right"]], 0.12, 10, (t) => ({ pin: shift(0, 65 * t, 0) }), "The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part."),
      blocked("pin holds the right leaf", ["pin", "right"], 4, { "1 mm along x": (t) => ({ right: shift(t, 0, 0) }), "1 mm against x": (t) => ({ right: shift(-t, 0, 0) }), "1 mm down": (t) => ({ right: shift(0, 0, -t) }), "1 mm up": (t) => ({ right: shift(0, 0, t) }) }, "The pin has 0.2 mm of room, so 1 mm must meet it."),
      blocked("barrels hold the right leaf", ["left", "right"], 4, { "1 mm along y": (t) => ({ right: shift(0, t, 0) }), "1 mm against y": (t) => ({ right: shift(0, -t, 0) }) }, "The barrel sections are 0.5 mm apart, so 1 mm must meet."),
      overhang(330, "The lower quarter of the barrels lies on the bed or next to it, and the tops of the bores are arches 3.5 mm wide. Together that is 290 mm².", "left"), overhang(330, "The lower quarter of the barrels lies on the bed or next to it, and the tops of the bores are arches 3.5 mm wide. Together that is 290 mm².", "right"),
      starts("left"), starts("right"),
    ],
  },
  {
    id: "pull-handle", level: 3, title: "Curved drawer handle",
    ask: "A handle for a drawer: a flattened oval bar that rises from two round feet and bends smoothly into the grip. Screws come from behind, through the drawer front into the feet.",
    sizes: ["Feet 24 mm across and 5 mm thick, 96 mm apart from middle to middle", "The cross-section of the bar is an ellipse, 16 mm wide and 10 mm thick, everywhere the same", "The middle line of the bar rises straight from the middle of each foot to z = 14, bends with a 16 mm radius, and runs level at z = 30", "Screw holes from behind in the middle of each foot, 3.4 mm across and 14 mm deep, with a flat bottom"],
    placement: "Feet on z = 0, their middles at x = -48 and 48, y = 0. The wide side of the bar lies along y.",
    does: "Leaves 25 mm for the fingers and has no sharp bend.",
    files: ["part"], supports: { part: "under the grip" },
    facts: [
      bodies(1), tunnels(0, "part", "The arch is open toward the drawer and the screw holes end in the material, so nothing leads through the part itself."), bounds([-60, -12, 0], [60, 12, 35], "part", 0.1),
      volume(Math.PI * 40 * (2 * 9 + Math.PI * 16 + 64) + 2 * disk(12) * 5 - 2 * disk(1.7) * 14),
      section("grip", "x", 0, Math.PI * 40, 1, 0), section("both sides of the arch", "z", 15, 2 * Math.PI * 40, 2, 0, "part", 0.02, "2% covers curves cut into flat pieces and the first millimeter of the bend."),
      section("feet", "z", 2.5, 2 * (disk(12) - disk(1.7)), 2, 2),
      line("grip thickness", [0, 0, -1], [0, 0, 40], [10], 0.1, "part", ROUND, 26), line("grip width", [0, -15, 30], [0, 15, 30], [16], 0.1), ...[-48, 48].map((x) => line(`screw hole depth at x = ${x}`, [x, 0, -1], [x, 0, 40], [BEND_ABOVE() - 14], 0.1, "part", ROUND, 15)),
      holes("screw holes", 3.4, "z", at([0.2, 2, 13.8], [[-48, 0], [48, 0]])), posts("feet", 24, "z", [[-48, 0, 2.5], [48, 0, 2.5]]), ...[-57, 57].map((x) => line(`height of the foot at x = ${x}`, [x, 0, -5], [x, 0, 40], [5], 0.05, "part", FLAT, 5)),
      line("both legs", [-65, 5, 10], [65, 5, 10], [LEG, 96 - LEG, LEG], 0.13, "part", "The line meets the oval at a slant, which stretches the 0.05 mm of flat pieces on each side."), ...[-48, 48].map((x) => line(`width of the leg at x = ${x}`, [x + 3, -15, 10], [x + 3, 15, 10], [12.8], 0.13, "part", "The line meets the oval at a slant, which stretches the 0.05 mm of flat pieces on each side.")),
      line("thickness in the bend", [-32 - 25 * Math.SQRT1_2, 0, 14 + 25 * Math.SQRT1_2], [-32 - 5 * Math.SQRT1_2, 0, 14 + 5 * Math.SQRT1_2], [10], 0.1, "part", ROUND, 4),
      points("round bends", [[-43.3, 0, 25.3], [43.3, 0, 25.3]], [[-49.5, 0, 31.5], [49.5, 0, 31.5], [-39, 0, 21], [39, 0, 21], [0, 0, 24.5]], "A square corner or a wider bend would cross one of these points. Each is at least 0.5 mm from the true surface."),
      starts("part", [{ what: "patch", count: 2, height: [13.9, 14.1], length: 3.6 }, { what: "patch", count: 2, height: [24.6, 25.4], length: 75 }, { what: "edge", count: 2, height: [24.6, 25.4], length: 75 }],
        "The flat ends of the screw holes are bridges 3.4 mm long. The underside of the grip rests on supports, and coarse flat pieces may meet there in an edge."),
    ],
  },
  {
    id: "gear-pair", level: 3, title: "Pair of gears",
    ask: "Two gears that run together quietly: a small one with 18 teeth on a motor shaft and a large one with 30 teeth.",
    sizes: ["Straight involute teeth, module 2, pressure angle 20°, 10 mm thick", "Small gear with 18 teeth, 40 mm across the tips, bore 6 mm", "Large gear with 30 teeth, 64 mm across the tips, bore 8 mm", "Shafts 48 mm apart", "Tooth roots 2.5 mm below the pitch circle. Each tooth 0.15 mm thinner than half the pitch, so that the gears turn freely"],
    placement: "Small gear around x = y = 0, large gear around x = 48 and y = 0, both from z = 0 to 10. The teeth may point in any direction.",
    does: "18 to 30 is the only ratio at which they turn, without touching or skipping.",
    files: ["small", "large"],
    align: [{ piece: "large", against: "small", turn: (t) => turn(Z, 12 * t, [48, 0, 0]), tries: 60, why: "The request leaves the direction of the teeth open, so the checker first turns the large gear within one tooth to where it has the most room." }],
    facts: [
      bodies(1, "small"), bodies(1, "large"), tunnels(1, "small"), tunnels(1, "large"),
      bounds([-20, -20, 0], [20, 20, 10], "small", 0.35, "A tooth tip need not point along an axis. With 18 teeth, that costs up to 0.31 mm."),
      bounds([16, -32, 0], [80, 32, 10], "large", 0.25, "A tooth tip need not point along an axis. With 30 teeth, that costs up to 0.18 mm."),
      volume((gearArea(18, 2, 0.15) - disk(3)) * 10, "small", 0.015, "1.5% covers the rounding at the tooth roots, which the request leaves open."), volume((gearArea(30, 2, 0.15) - disk(4)) * 10, "large", 0.015, "1.5% covers the rounding at the tooth roots, which the request leaves open."),
      teeth("small", 18, 15.8, [17.3, 18, 19, 19.8], (r) => toothAngle(18, 2, 0.15, r), [0.5, 5, 9.5]), teeth("large", 30, 27.8, [29.3, 30, 31, 31.8], (r) => toothAngle(30, 2, 0.15, r), [0.5, 5, 9.5], undefined, [48, 0, 0]),
      { ...posts("roots and tips of the small gear", 40, "z", [[0, 0, 5]], "small"), material: 15.35, why: ROOT }, { ...posts("roots and tips of the large gear", 64, "z", [[48, 0, 5]], "large"), material: 27.35, why: ROOT },
      holes("bore of the small gear", 6, "z", at([0.2, 1, 9, 9.8], [[0, 0]]), "small"), holes("bore of the large gear", 8, "z", at([0.2, 1, 9, 9.8], [[48, 0]]), "large"),
      gap("between the teeth", ["small", "large"], [0.08, 0.2], "The thinner teeth leave 0.3 mm along the pitch circle, 0.14 mm on each side straight across the flank."),
      free("gears turn together", [["small", "large"]], 0.04, 24, (t) => ({ small: turn(Z, 40 * t), large: turn(Z, -24 * t, [48, 0, 0]) }), "Two teeth pass by, so every position of the mesh is seen. 0.04 mm leaves room for flat pieces on both flanks."),
      blocked("large gear cannot turn alone", ["small", "large"], 8, { "4° to the left": (t) => ({ large: turn(Z, 4 * t, [48, 0, 0]) }), "4° to the right": (t) => ({ large: turn(Z, -4 * t, [48, 0, 0]) }) }, "The play is 0.6°, and one tooth takes 12°."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh.", "small"), overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh.", "large"),
      starts("small"), starts("large"),
    ],
  },
  {
    id: "vent-grille", level: 3, title: "Vent grille with over a thousand holes",
    ask: "A large flat grille for an air vent, with round holes in staggered rows all over it. It is screwed on at its four corners.",
    sizes: ["240 x 240 mm, 3 mm thick, outer corners with a 10 mm radius", "Holes 5 mm across, 7 mm from middle to middle along a row, in 37 rows that are 6 mm apart", "Rows of 31 and 30 holes take turns, starting and ending with 31, so there are 1,129 holes. The holes of a row lie halfway between those of the rows beside it", "Four screw holes 4.5 mm across, their middles 8 mm from the two edges beside them"],
    placement: "Middle at x = y = 0, underside at z = 0, rows along x. One hole has its middle at x = y = 0.",
    does: "Lets air through evenly over its whole area.",
    files: ["part"],
    facts: [
      bodies(1), tunnels(1133), bounds([-120, -120, 0], [120, 120, 3]),
      volume(GRILLE * 3, "part", 0.02, PIERCED), section("grille", "z", 1.5, GRILLE, 1, 1133, "part", 0.02, PIERCED),
      line("middle row, near the bottom", [-14, 0, 0.3], [14, 0, 0.3], [2, 5, 2, 5, 2, 5, 2], 0.1), line("row beside it, near the top", [-17.5, 6, 2.7], [17.5, 6, 2.7], [2, 5, 2, 5, 2, 5, 2, 5, 2], 0.1), line("thickness", [3.5, 0, -2], [3.5, 0, 5], [3]),
      pattern("vents", 5, "z", [0.2, 1.5, 2.8], VENTS),
      holes("screw holes", 4.5, "z", at([0.2, 1.5, 2.8], [[-112, -112], [112, -112], [-112, 112], [112, 112]])),
      points("rounded corners", CORNERS(9.85), CORNERS(10.15), "The circles lie 0.15 mm on either side of the rounding, more than flat pieces cost."),
      overhang(1, "Everything rises straight up from the bed. 1 mm² covers slivers in the mesh."),
      starts(),
    ],
  },
];

/** The cut face of one barrel section: a round with a hole, joined to the leaf by a block 4 mm tall */
function KNUCKLE(): number {
  // left of the axis, the block reaches 6.5 mm out, and part of it lies inside the round
  const block = sum(0, 4, 4000, (z) => 6.5 - Math.sqrt(36 - (6 - z) ** 2));
  return disk(6) - disk(2.7) + block;
}
/** The height of the bar straight above the middle of a foot, where it has started to bend */
function BEND_ABOVE(): number {
  // the outside of the bend is a circle of 21 mm around x = 32, z = 14
  return 14 + Math.sqrt(21 ** 2 - 16 ** 2);
}
