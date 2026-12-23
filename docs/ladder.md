# The ladder

39 parts that decide whether BloodCAD can make complex things. They were chosen
before the features they need, so they show what is missing as well as what works.
Each part has a request in plain words, its sizes, and facts that a finished
part must meet. All sizes are in millimeters.

Nothing here says how to model a part. The facts only look at the finished mesh,
so any way of building it is fine. `models/ladder/` makes all of them with
BloodCAD, and `scripts/test-models.sh` checks them.

This file is written by `verify/ladder/document.ts` from
`verify/ladder/targets/`. Change it there.

## Checking a part

```sh
npm --prefix verify ci
cd verify/ladder
export PATH="$PWD/../node_modules/.bin:$PATH"   # Node.js 24
node check.ts wall-plate my-plate.stl
node check.ts lidded-box my-box/
```

A part made of several pieces is a folder with the named STL files, all in the
position given under Placement. A folder with a `parts.json` file, as described
in the format `printable-parts` version 1, works too. Each mesh then lies the way it
prints, and its `assembly_transform` takes it to the position under Placement.

Curves have to be cut into flat pieces that stay within 0.05 mm of the true
surface. The checker prints each fact with what it measured, and ends with an
error if one fails. `--json` prints the same for programs. `--full` cuts each movement
five times finer and looks for thin places at thirteen times as many points.

A part prints without supports if nothing hangs more than 50° from upright, apart from
short bridges and arches, ledges up to 1 mm wide and what lies just above the bed. No layer may start in
the air, not even with a small edge or point, unless a fact names the place. That includes edges longer
than 2 mm that hang between two ends, and flat undersides that are somewhere more than 1 mm away from
what holds them.

Every part has to pass three more facts:

- **closed**: every edge joins exactly two triangles that face the same way
- **clean**: no surfaces overlap or are inside out. Stretches up to 0.02 mm are
  allowed for rounding
- **fits the printer**: at most 256 mm in each direction, the size of the bed

## Slicing the parts

`verify/ladder/slice.sh out/ladder-models` slices parts with OrcaSlicer 2.5.4, each turned the
way its request says, and lists the warnings and where automatic supports would go. It needs
Docker, and works without a network, a printer or your own settings. It is only for looking:
supports also appear in short arches and under small ledges that print well without them.
Nor is a part fine because there is no warning. A bar that hangs from a post gets none.

## Checking the ladder

`node test.ts` builds a reference model of each part with brepjs 20.32.3, or straight from
a formula, and checks that it meets every fact. It also builds wrong versions, such as one with a missing
hole, and checks that exactly the facts that should notice do so. The volumes in
the facts are worked out from the sizes by hand and agree with the reference
meshes. `node test.ts --full` takes longer and looks closer. The reference meshes
are left in `out/ladder/` to compare with.

`node audit.ts PART` looks for sizes that no fact notices. It moves each surface of the
reference mesh by 0.6 mm and prints the moves that pass. What is left is open in
the request, such as the shapes of the letters on the tag, the ends of the threads
and the rounding at the roots of the gears.

## Level 1. Plates, brackets and boxes with holes

### Wall plate with a cable hole

`wall-plate`

A flat cover plate for the wall with rounded corners, a large hole in the middle for cables, and four holes for countersunk screws so that the heads sit flush.

- Plate 80 x 50 mm, 5 mm thick, corners rounded with a 6 mm radius
- Cable hole 20 mm across
- Screw holes 4.5 mm across, 64 mm apart along the length and 34 mm apart across it, centered on the plate
- Each screw hole widens at 90° to 9 mm at the front face

**Placement.** Long side along x, middle of the plate at x = y = 0, back at z = 0, front at z = 5.

**What it does.** Lies flat on the wall, holds with four screws whose heads do not stand out, and lets a plug 18 mm wide pass.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 5 ways through part | A count has no tolerance. |
| bounds: part | part from -40, -25, 0 to 40, 25, 5 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 17695 to 17837 mm³ | 0.4% covers curves cut into flat pieces. The four widened holes together are 1.7%, so leaving them out shows. |
| section: back half | part cut at z = 1: 3555 to 3627 mm², 1 outline, 5 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: two screw holes near the back | part from -45, 17, 1 to 45, 17, 1: 5.75 material, 4.5 air, 59.5 material, 4.5 air, 5.75 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| holes: screw holes | part: round holes along z at (32, 17, 0.2) (-32, 17, 0.2) (32, -17, 0.2) (-32, -17, 0.2) (32, 17, 1) (-32, 17, 1) (32, -17, 1) (-32, -17, 1) (32, 17, 2.6) (-32, 17, 2.6) (32, -17, 2.6) (-32, -17, 2.6), with only air 2.1 mm and only material 2.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: cable hole across | part: round holes along z at (0, 0, 0.2) (0, 0, 1) (0, 0, 4) (0, 0, 4.8), with only air 9.85 mm and only material 10.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: two screw holes near the front at y = -17 | part from -45, -17, 4.75 to 45, -17, 4.75: 3.75 material, 8.5 air, 55.5 material, 8.5 air, 3.75 material, after 5 of air, within 0.15 | The hole is 8.5 mm wide 0.25 mm below the front. 0.15 mm covers flat pieces on a cone, whose width changes twice as fast as its depth. |
| line: two screw holes near the front at y = 17 | part from -45, 17, 4.75 to 45, 17, 4.75: 3.75 material, 8.5 air, 55.5 material, 8.5 air, 3.75 material, after 5 of air, within 0.15 | The hole is 8.5 mm wide 0.25 mm below the front. 0.15 mm covers flat pieces on a cone, whose width changes twice as fast as its depth. |
| line: cable hole | part from 0, -30, 2.5 to 0, 30, 2.5: 15 material, 20 air, 15 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: rounded corners | part: material at (37.8, 22.8, 2.5) (-37.8, 22.8, 2.5) (37.8, -22.8, 2.5) (-37.8, -22.8, 2.5), air at (39, 24, 2.5) (-39, 24, 2.5) (39, -24, 2.5) (-39, -24, 2.5) | The points lie 0.6 mm inside and 1.1 mm outside the rounding, far more than the 0.05 mm that flat pieces cost. |

</details>

### Shelf bracket with a brace

`shelf-bracket`

An angle bracket for a small shelf with a triangular brace in the corner. Two screws go into the wall and two into the shelf.

- Shelf side 60 mm long, wall side 70 mm tall, both 40 mm wide and 6 mm thick
- Brace 6 mm thick, in the middle of the width. It meets the shelf side 50 mm and the wall side 60 mm from the outer corner
- Four screw holes 5.5 mm across, 24 mm apart across the width and centered on it, 45 mm from the outer corner on the shelf side and 55 mm on the wall side

**Placement.** Outer corner along the y axis, shelf side along +x with its underside at z = 0, wall side along +z with its back at x = 0, middle of the width at y = 0.

**What it does.** Carries a shelf without the corner opening up. A screwdriver reaches every screw past the brace.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>18 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 4 ways through part | A count has no tolerance. |
| bounds: part | part from 0, -20, 0 to 60, 20, 70 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 35955 to 36681 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: middle | part cut at y = 0: 1913 to 1951 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: shelf side | part cut at z = 3: 2329 to 2376 mm², 1 outline, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: wall side | part cut at x = 3: 2725 to 2780 mm², 1 outline, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: brace thickness | part from 20, -25, 20 to 20, 25, 20: 6 material, after 22 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: wall side below the brace | part from -5, 15, 30 to 15, 15, 30: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: shelf side beside the brace | part from 30, 15, -5 to 30, 15, 15: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: brace height at x = 20 | part from 20, 0, -5 to 20, 0, 75: 42.818 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: brace height at x = 40 | part from 40, 0, -5 to 40, 0, 75: 18.273 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: shelf screw holes in place | part: round holes along z at (45, -12, 0.2) (45, 12, 0.2) (45, -12, 3) (45, 12, 3) (45, -12, 5.8) (45, 12, 5.8), with only air 2.6 mm and only material 2.9 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: wall screw holes in place | part: round holes along x at (0.2, -12, 55) (0.2, 12, 55) (3, -12, 55) (3, 12, 55) (5.8, -12, 55) (5.8, 12, 55), with only air 2.6 mm and only material 2.9 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: shelf screw holes | part from 45, -25, 3 to 45, 25, 3: 5.25 material, 5.5 air, 18.5 material, 5.5 air, 5.25 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: wall screw holes | part from 3, -25, 55 to 3, 25, 55: 5.25 material, 5.5 air, 18.5 material, 5.5 air, 5.25 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| overhang: part | at most 60 mm² of part hangs more than 50° from upright | The tops of the sideways holes are short arches that print without support. Nothing else hangs. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Tray with six compartments

`parts-tray`

An open tray for screws and small parts, divided into six equal compartments. The dividers are lower than the outside walls.

- Outside 120 x 80 x 30 mm
- Outside walls 2 mm, floor 2.4 mm
- Dividers 1.6 mm thick, their top 24 mm above the table
- Three compartments along the length, two across, all the same size

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0, open at the top.

**What it does.** Keeps six kinds of parts apart, with no gaps under the dividers.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>26 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -60, -40, 0 to 60, 40, 30 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 53292 to 54368 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: compartments | part cut at z = 10: 1196 to 1220 mm², 1 outline, 6 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: above the dividers | part cut at z = 27: 776.2 to 791.8 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: three compartments at y = -20 | part from -65, -20, 10 to 65, -20, 10: 2 material, 37.6 air, 1.6 material, 37.6 air, 1.6 material, 37.6 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: three compartments at y = 20 | part from -65, 20, 10 to 65, 20, 10: 2 material, 37.6 air, 1.6 material, 37.6 air, 1.6 material, 37.6 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: two compartments at x = -39 | part from -38.5, -45, 10 to -38.5, 45, 10: 2 material, 37.2 air, 1.6 material, 37.2 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: two compartments at x = 0 | part from 0.5, -45, 10 to 0.5, 45, 10: 2 material, 37.2 air, 1.6 material, 37.2 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: two compartments at x = 39 | part from 39.5, -45, 10 to 39.5, 45, 10: 2 material, 37.2 air, 1.6 material, 37.2 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at -39, -20 | part from -39, -20, -5 to -39, -20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at -39, 20 | part from -39, 20, -5 to -39, 20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at 0, -20 | part from 0, -20, -5 to 0, -20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at 0, 20 | part from 0, 20, -5 to 0, 20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at 39, -20 | part from 39, -20, -5 to 39, -20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor at 39, 20 | part from 39, 20, -5 to 39, 20, 35: 2.4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at -39, 0 | part from -39, 0, -5 to -39, 0, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at 1, 0 | part from 1, 0, -5 to 1, 0, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at 39, 0 | part from 39, 0, -5 to 39, 0, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at -19.6, -20 | part from -19.6, -20, -5 to -19.6, -20, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at -19.6, 20 | part from -19.6, 20, -5 to -19.6, 20, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at 19.6, -20 | part from 19.6, -20, -5 to 19.6, -20, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height at 19.6, 20 | part from 19.6, 20, -5 to 19.6, 20, 35: 24 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Walls stand upright on a flat floor, so nothing hangs. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Box for a circuit board

`electronics-box`

An open box for a circuit board. The board sits on four posts with screw holes. One end wall has a round hole for a cable gland, the other a slot for a flat plug.

- Outside 90 x 60 x 35 mm, walls and floor 2.5 mm
- Posts 8 mm across, 8 mm tall above the floor, 70 mm apart along the length and 40 mm across, centered in the box
- Screw holes 3 mm across and 7 mm deep from the top of each post, with a flat bottom
- Cable hole 12.5 mm across, its middle 20 mm above the table, in the middle of the end wall at +x
- Slot 14 mm wide and 8 mm tall, from 12 to 20 mm above the table, in the middle of the end wall at -x

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0, open at the top.

**What it does.** Holds a board level, with screws that do not come out at the bottom.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>28 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 2 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -30, 0 to 45, 30, 35 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 37507 to 38265 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: posts | part cut at z = 7: 888.8 to 906.8 mm², 5 outlines, 5 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: below the screw holes | part cut at z = 3: 916.8 to 935.3 mm², 5 outlines, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: two posts | part from -50, 20, 7 to 50, 20, 7: 2.5 material, 3.5 air, 2.5 material, 3 air, 2.5 material, 62 air, 2.5 material, 3 air, 2.5 material, 3.5 air, 2.5 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| posts: posts in place | part: round posts along z at (35, 20, 6) (-35, 20, 6) (35, -20, 6) (-35, -20, 6), with only material 3.85 mm and only air 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes | part: round holes along z at (35, 20, 3.7) (-35, 20, 3.7) (35, -20, 3.7) (-35, -20, 3.7) (35, 20, 7) (-35, 20, 7) (35, -20, 7) (-35, -20, 7) (35, 20, 10.3) (-35, 20, 10.3) (35, -20, 10.3) (-35, -20, 10.3), with only air 1.35 mm and only material 1.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: screw hole depth at 35, 20 | part from 35, 20, -5 to 35, 20, 40: 3.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: post height at 35, 20 | part from 35, 22.7, -5 to 35, 22.7, 40: 10.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at -35, 20 | part from -35, 20, -5 to -35, 20, 40: 3.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: post height at -35, 20 | part from -35, 22.7, -5 to -35, 22.7, 40: 10.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at 35, -20 | part from 35, -20, -5 to 35, -20, 40: 3.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: post height at 35, -20 | part from 35, -17.3, -5 to 35, -17.3, 40: 10.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at -35, -20 | part from -35, -20, -5 to -35, -20, 40: 3.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: post height at -35, -20 | part from -35, -17.3, -5 to -35, -17.3, 40: 10.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor | part from 0, 0, -5 to 0, 0, 40: 2.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: side walls | part from 0, -35, 30 to 0, 35, 30: 2.5 material, 55 air, 2.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: end walls | part from -50, 0, 30 to 50, 0, 30: 2.5 material, 85 air, 2.5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: cable hole in place | part: round holes along x at (42.7, 0, 20) (43.75, 0, 20) (44.8, 0, 20), with only air 6.1 mm and only material 6.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: cable hole | part from 43.75, -35, 20 to 43.75, 35, 20: 23.75 material, 12.5 air, 23.75 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slot width | part from -43.75, -35, 16 to -43.75, 35, 16: 23 material, 14 air, 23 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = -44.8 | part from -44.8, -35, 16 to -44.8, 35, 16: 23 material, 14 air, 23 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = -42.7 | part from -42.7, -35, 16 to -42.7, 35, 16: 23 material, 14 air, 23 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot height | part from -43.75, 0, -5 to -43.75, 0, 40: 12 material, 8 air, 15 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 80 mm² of part hangs more than 50° from upright | The flat top of the slot is 35 mm² and the arch of the cable hole 22 mm². Both are bridges that print without support. |
| starts: part | only these layers of part start in the air: 1 patch, 19.9 to 20.1 mm above the bed and at most 14.5 mm long, 1 patch, 26 to 26.3 mm above the bed and at most 4.5 mm long | The flat top of the slot is a bridge 14 mm long that the wall holds at both ends. The round top of the cable hole may close with a flat piece up to 4 mm long. |

</details>

### Clip that holds a pipe on a wall

`pipe-saddle`

A clip that holds a 25 mm pipe on a flat wall. Seen from the end of the pipe, it is an upside-down U with a flat foot on each side. The pipe runs through the U, and one screw through each foot fastens the clip to the wall.

- Opening for the pipe 25.5 mm wide. Its sides go straight up from the wall for 12.75 mm, and a half circle with a 12.75 mm radius closes it at the top
- The U and both feet 4 mm thick everywhere
- The whole clip 20 mm long, measured along the pipe
- 62 mm from the outer end of one foot to the outer end of the other
- One screw hole 5 mm across through each foot, 50 mm apart from middle to middle and halfway along the 20 mm

**Placement.** The wall is at z = 0, and the clip stands on it toward +z. The pipe runs along y, centered on x = 0. One foot points toward -x and the other toward +x. The clip reaches from y = -10 to 10.

**What it does.** The pipe touches the wall. The clip goes over it with 0.25 mm of room on each side and 0.5 mm at the top, so it keeps the pipe in place without squeezing it.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints with +y up, without supports.

<details><summary>16 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 2 ways through part | A count has no tolerance. |
| bounds: part | part from -31, -10, 0 to 31, 10, 29.5 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 7791 to 7949 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: through the strap | part cut at y = 5: 397.3 to 405.4 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: opening at the wall | part from -35, 5, 0.2 to 35, 5, 0.2: 18.25 material, 25.5 air, 18.25 material, after 4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: opening between the straight sides | part from -20, 0, 9 to 20, 0, 9: 4 material, 25.5 air, 4 material, after 3.25 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: opening where the half circle begins | part from -20, 0, 12.75 to 20, 0, 12.75: 4 material, 25.5 air, 4 material, after 3.25 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: strap at the top | part from 0, 0, -1 to 0, 0, 35: 4 material, after 26.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot at x = -28 | part from -28, 5, -2 to -28, 5, 10: 4 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: foot at x = 28 | part from 28, 5, -2 to 28, 5, 10: 4 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes | part: round holes along z at (-25, 0, 0.2) (25, 0, 0.2) (-25, 0, 2) (25, 0, 2) (-25, 0, 3.8) (25, 0, 3.8), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: room around the pipe | part: material at (-12.9, 5, 0.2) (12.9, 5, 0.2) (-12.9, 5, 4) (12.9, 5, 4) (-12.9, 5, 8) (12.9, 5, 8) (-12.9, 5, 12) (12.9, 5, 12) (12.46, 5, 16.089) (9.122, 5, 21.872) (3.339, 5, 25.21) (-3.339, 5, 25.21) and 2 more like them, air at (-12.65, 5, 0.2) (12.65, 5, 0.2) (-12.65, 5, 4) (12.65, 5, 4) (-12.65, 5, 8) (12.65, 5, 8) (-12.65, 5, 12) (12.65, 5, 12) (12.219, 5, 16.024) (10.955, 5, 19.075) (8.945, 5, 21.695) (6.325, 5, 23.705) and 7 more like them | The pipe has a 12.5 mm radius and the opening 12.75 mm. The points lie 0.1 mm inside the edge and 0.15 mm outside it, and flat pieces cost 0.05 mm. |
| points: strap | part: material at (-14.75, 5, 6) (14.75, 5, 6) (-14.75, 5, 9) (14.75, 5, 9) (-14.75, 5, 12) (14.75, 5, 12) (12.774, 5, 20.125) (7.375, 5, 25.524) (0, 5, 27.5) (-7.375, 5, 25.524) (-12.774, 5, 20.125), air at (-12.55, 5, 6) (12.55, 5, 6) (-12.55, 5, 9) (12.55, 5, 9) (-12.55, 5, 12) (12.55, 5, 12) (10.869, 5, 19.025) (6.275, 5, 23.619) (0, 5, 25.3) (-6.275, 5, 23.619) (-10.869, 5, 19.025) (-16.95, 5, 6) and 10 more like them | The points lie in the middle of the strap and 0.2 mm outside it on both sides, more than flat pieces cost. |
| overhang: part | at most 40 mm² of part hangs more than 50° from upright | Printed on its side, only the tops of the two screw holes hang, 14 mm² each. They are short arches. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Flanged hub with a nut pocket

`flanged-hub`

A round hub on a flange, with a hole for an M8 bolt through the middle, a six-sided pocket at the top that keeps the nut from turning, and six screw holes around the flange.

- Flange 40 mm across, 6 mm thick
- Hub 24 mm across, its top 26 mm above the table
- Bolt hole 8.4 mm across
- Nut pocket 13.3 mm between flat sides, 6.8 mm deep
- Six screw holes 3.4 mm across, evenly spaced on a circle 32 mm across

**Placement.** Axis along z through x = y = 0, flange underside at z = 0. One screw hole lies on the +x axis. Two flat sides of the pocket face +x and -x.

**What it does.** Takes an M8 nut, 13 mm across, flush with the top. The bolt can be tightened without holding the nut.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>17 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 7 ways through part | A count has no tolerance. |
| bounds: part | part from -20, -20, 0 to 20, 20, 26 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 14013 to 14297 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: flange | part cut at z = 3: 1135 to 1158 mm², 1 outline, 7 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: hub | part cut at z = 12: 393 to 400.9 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: nut pocket | part cut at z = 23: 296.2 to 302.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: between the flat sides | part from -15, 0, 23 to 15, 0, 23: 5.35 material, 13.3 air, 5.35 material, after 3 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: between the corners | part from 0, -15, 23 to 0, 15, 23: 4.321 material, 15.358 air, 4.321 material, after 3 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: pocket depth | part from 5.5, 0, -2 to 5.5, 0, 30: 19.2 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: flange thickness | part from 14, 14, -2 to 14, 14, 30: 6 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: hub and flange | part: round posts along z at (0, 0, 7) (0, 0, 25), with only material 11.85 mm and only air 12.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: flange | part: a round post along z at (0, 0, 3), with only material 19.85 mm and only air 20.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bolt hole | part: round holes along z at (0, 0, 0.2) (0, 0, 1) (0, 0, 18) (0, 0, 19), with only air 4.05 mm and only material 4.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes | part: round holes along z at (16, 0, 0.2) (8, 13.856, 0.2) (-8, 13.856, 0.2) (-16, 0, 0.2) (-8, -13.856, 0.2) (8, -13.856, 0.2) (16, 0, 3) (8, 13.856, 3) (-8, 13.856, 3) (-16, 0, 3) (-8, -13.856, 3) (8, -13.856, 3) and 6 more like them, with only air 1.55 mm and only material 1.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Every wall is upright and the pocket opens upward. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

## Level 2. Fits, roundings, text and patterns

### Box with a lid that fits

`lidded-box`

A small box with rounded corners and a lid that presses on by hand. The lid lies flush with the outside of the box, and a rim under it reaches into the box so that it cannot slide off.

- Box 80 x 60 x 40 mm outside, corners with a 5 mm radius, walls and floor 2 mm
- Inside corners with a 3 mm radius
- Lid plate 2.4 mm thick with the same outline as the box
- Rim under the lid 6 mm deep and 1.6 mm thick, 0.2 mm away from the box wall all around, open in the middle

**Placement.** Both parts as they sit when closed: middle at x = y = 0, long side along x, underside of the box at z = 0, underside of the lid plate at z = 40.

**What it does.** The lid goes on straight from above, rests on the walls, and moves less than half a millimeter sideways.

**Deliver.** A folder with `box.stl`, `lid.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `box` prints as placed, without supports. `lid` prints with -z up, without supports.

<details><summary>23 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: box | 1 separate body in box | A count has no tolerance. |
| bodies: lid | 1 separate body in lid | A count has no tolerance. |
| tunnels: box | 0 ways through box | A count has no tolerance. |
| tunnels: lid | 0 ways through lid | A count has no tolerance. |
| bounds: box | box from -40, -30, 0 to 40, 30, 40 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: lid | lid from -40, -30, 34 to 40, 30, 42.4 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: box | box of 29410 to 30004 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: lid | lid of 13754 to 14032 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: box walls | box cut at z = 20: 525 to 535.6 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: rim | lid cut at z = 37: 392 to 416.2 mm², 1 outline, 1 hole | 3% allows inside corners of the rim that are up to 1 mm sharper or rounder, since nothing touches them. |
| line: box walls along x | box from -45, 0, 20 to 45, 0, 20: 2 material, 76 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: box walls along y | box from 0, -35, 20 to 0, 35, 20: 2 material, 56 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: box floor | box from 5, 5, -5 to 5, 5, 45: 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rim along x | lid from -45, 0, 37 to 45, 0, 37: 1.6 material, 72.4 air, 1.6 material, after 7.2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rim along y | lid from 0, -35, 37 to 0, 35, 37: 1.6 material, 52.4 air, 1.6 material, after 7.2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lid plate | lid from 5, 5, 30 to 5, 5, 45: 2.4 material, after 10 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: rim to wall | 0.12 to 0.25 mm between box and lid in this position | The drawn gap is 0.2 mm. Flat pieces in the corners may cost up to 0.05 mm on each part, and more than 0.25 mm would rattle. |
| free: lid lifts off | at least 0.04 mm between box and lid all the way | It starts 0.05 mm above the rim, because the closed lid lies on the walls and has nowhere to drop. 0.04 mm leaves room for rounding in the file. |
| blocked: lid stays in place | box and lid stop each other: 0.5 mm along x, 0.5 mm against x, 0.5 mm along y, 0.5 mm against y, 0.2 mm down | The gap is 0.2 mm, so 0.5 mm sideways always meets the wall. The closed lid rests on the box, so 0.2 mm down does too. |
| overhang: box | at most 1 mm² of box hangs more than 50° from upright | Walls stand upright. 1 mm² covers slivers in the mesh. |
| overhang: lid | at most 1 mm² of lid hangs more than 50° from upright | The lid prints on its flat top, with the rim standing up. 1 mm² covers slivers in the mesh. |
| starts: box | no layer of box starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: lid | no layer of lid starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Rounded housing with vents

`vented-shell`

The lower half of a housing that is pleasant to hold: rounded upright corners, a rounded edge all around the bottom, even walls that follow the rounding inside, and a row of slots in the floor for air.

- 100 x 64 x 28 mm outside, open at the top
- Upright corners with a 10 mm radius, bottom edge with a 4 mm radius
- Walls and floor 2 mm everywhere, also in the roundings
- Eight slots through the floor, 2.5 mm wide and 24 mm long with round ends, 7 mm apart from middle to middle, in one row along the length

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0. The slots run along y and their row is centered.

**What it does.** Lets air through the floor. No wall is thinner than 2 mm, in particular not in the rounded edge.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>36 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 8 ways through part | A count has no tolerance. |
| bounds: part | part from -50, -32, 0 to 50, 32, 28 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 26465 to 26999 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: upright walls | part cut at z = 20: 603 to 615.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: floor | part cut at z = 1: 5375 to 5484 mm², 1 outline, 8 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: slots at y = -9 | part from -55, -9, 1 to 55, -9, 1: 22.896 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 22.896 material, after 6.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slots at y = 0 | part from -55, 0, 1 to 55, 0, 1: 22.896 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 22.896 material, after 6.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slots at y = 9 | part from -55, 9, 1 to 55, 9, 1: 22.896 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 22.896 material, after 6.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 1 | part from -24.5, -40, 1 to -24.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 2 | part from -17.5, -40, 1 to -17.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 3 | part from -10.5, -40, 1 to -10.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 4 | part from -3.5, -40, 1 to -3.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 5 | part from 3.5, -40, 1 to 3.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 6 | part from 10.5, -40, 1 to 10.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 7 | part from 17.5, -40, 1 to 17.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length of slot 8 | part from 24.5, -40, 1 to 24.5, 40, 1: 18.646 material, 24 air, 18.646 material, after 9.354 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slots at z = 0.2 | part from -24.5, 0, 0.2 to 24.5, 0, 0.2: 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, after 1.25 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slots at z = 1.8 | part from -24.5, 0, 1.8 to 24.5, 0, 1.8: 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, after 1.25 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: round ends of the slots | part: material at (-23.244, 11.475, 1) (-24.5, 12.2, 1) (-25.756, 11.475, 1) (-23.244, -11.475, 1) (-24.5, -12.2, 1) (-25.756, -11.475, 1) (-16.244, 11.475, 1) (-17.5, 12.2, 1) (-18.756, 11.475, 1) (-16.244, -11.475, 1) (-17.5, -12.2, 1) (-18.756, -11.475, 1) and 36 more like them, air at (-23.591, 11.275, 1) (-24.5, 11.8, 1) (-25.409, 11.275, 1) (-23.591, -11.275, 1) (-24.5, -11.8, 1) (-25.409, -11.275, 1) (-16.591, 11.275, 1) (-17.5, 11.8, 1) (-18.409, 11.275, 1) (-16.591, -11.275, 1) (-17.5, -11.8, 1) (-18.409, -11.275, 1) and 36 more like them | The points lie 0.2 mm on either side of the round ends, more than flat pieces cost. |
| line: long walls | part from 0, -40, 15 to 0, 40, 15: 2 material, 60 air, 2 material, after 8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: short walls | part from -55, 0, 15 to 55, 0, 15: 2 material, 96 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor | part from 0, 20, -5 to 0, 20, 35: 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rounded long edge at y = 32 | part from 0, 28, 4 to 0, 33, -1: 2 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: rounded end at x = 50 | part from 46, 0, 4 to 51, 0, -1: 2 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: rounded long edge at y = -32 | part from 0, -28, 4 to 0, -33, -1: 2 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: rounded end at x = -50 | part from -46, 0, 4 to -51, 0, -1: 2 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: upright corner at 50, 32 | part from 40, 22, 15 to 49, 31, 15: 2 material, after 8 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: upright corner at 50, -32 | part from 40, -22, 15 to 49, -31, 15: 2 material, after 8 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: upright corner at -50, 32 | part from -40, 22, 15 to -49, 31, 15: 2 material, after 8 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: upright corner at -50, -32 | part from -40, -22, 15 to -49, -31, 15: 2 material, after 8 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: roundings | part: material at (48.5, 0, 1.5) (46, 28, 15), air at (49.5, 0, 0.5) (0, 31.5, 0.5) (48.5, 30.5, 15) | Each point is at least 0.3 mm from the true surface, more than flat pieces cost. |
| wall: part | no wall of part is thinner than 1.9 mm | The walls are 2 mm. Flat pieces may cost 0.05 mm on each side. |
| overhang: part | at most 800 mm² of part hangs more than 60° from upright | The rounding on the bed hangs more than 60° from upright over the last 30° of its curve, 2.1 mm long, around 290 mm of edge. That is 610 mm², all within 0.6 mm of the bed, so it prints. Coarse flat pieces may each cover 18° and add up to 9° of the curve. No other face may hang. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| bed: part | at least 4500 mm² of part on the bed | The flat underside inside the rounding is 92 x 56 mm less the slots, about 4,640 mm². |

</details>

### Tag with raised lettering

`name-tag`

A tag to hang on a storage box. It says BOX 8 in bold raised letters without serifs, readable from the front, with a hole at the left end for a string.

- Tag 70 x 24 mm, 3 mm thick, corners with a 4 mm radius
- Letters 12 mm tall and raised 1.2 mm, strokes 1.6 to 3 mm wide, not touching each other
- Hole 5 mm across, its middle 6 mm from the left end and halfway up

**Placement.** Long side along x, middle at x = y = 0, back at z = 0. The text reads from -x to +x with its top toward +y, and its height is centered at y = 0. It lies between x = -24 and x = 32.

**What it does.** Can be read from the front and by touch, with the openings of B, O and 8 clear.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>14 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -35, -12, 0 to 35, 12, 4.2 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 5015 to 5325 mm³ | The letters add between 100 and 370 mm³, which depends on the typeface. 3% allows for all of that and nothing more. |
| section: tag | part cut at z = 1.5: 1630 to 1663 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: letters | part cut at z = 3.6: 94.5 to 325.5 mm², 4 outlines, 5 holes, with 2, 1, 0, 2 holes from left to right, y from -6 to 6 within 0.4 | Strokes of 1.6 to 3 mm give 95 to 325 mm² for these letters. B and 8 have two openings, O has one and X none, in any typeface that fits the request. Round letters may stand 0.4 mm above and below the straight ones. |
| wall: part | no wall of part is thinner than 1.5 mm, from -24.5, -7, 3.1 to 32.5, 7, 4.15, where its sides are within 20° of parallel | Strokes are at least 1.6 mm wide, and flat pieces may cost 0.05 mm on each side. The pointed ends of slanted strokes do not count, so only sides that are nearly parallel do. |
| letters: part | part cut at z = 3.6 shows B (material at (0.05, 0.03) (0.05, 0.5) (0.05, 0.97), air at (0.97, 0.03) (0.97, 0.97)), O (air at (0.03, 0.03) (0.97, 0.03) (0.03, 0.97) (0.97, 0.97) (0.5, 0.35) (0.5, 0.5) (0.5, 0.65)), X (material at (0.5, 0.5), air at (0.05, 0.5) (0.95, 0.5) (0.5, 0.05) (0.5, 0.95)), 8 (air at (0.03, 0.03) (0.97, 0.03) (0.03, 0.97) (0.97, 0.97)), as shares of the width and height of each letter | Together with the openings, these places tell the letters apart in any bold typeface without serifs. A B has a straight stem on its left, where an 8 has round corners, and an X is open on all four sides. How well the text looks takes an eye. |
| line: tag thickness | part from 0, 9, -2 to 0, 9, 8: 3 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: string hole | part: round holes along z at (-29, 0, 0.2) (-29, 0, 1.5) (-29, 0, 2.8), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: rounded corners | part: material at (33.5, 10.5, 1.5) (33.5, -10.5, 1.5) (-33.5, 10.5, 1.5) (-33.5, -10.5, 1.5), air at (34.3, 11.3, 1.5) (34.3, -11.3, 1.5) (-34.3, 11.3, 1.5) (-34.3, -11.3, 1.5) | The points lie 0.5 mm on either side of the rounding, more than flat pieces cost. |
| points: text stays in its place | part: air at (-25, 0, 3.6) (33, 0, 3.6) (0, 8, 3.6) (0, -8, 3.6) | The points lie just outside the area given for the text. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Round honeycomb grille

`honeycomb-grille`

A round grille for a fan with a honeycomb of six-sided holes and a solid edge around them.

- 90 mm across, 3 mm thick
- Holes 8 mm between flat sides, with 1.6 mm of material between neighbors
- One hole in the middle and three rings around it: 6, 12 and 18 holes

**Placement.** Middle at x = y = 0, underside at z = 0. A row of seven holes lies along the x axis, and each hole has flat sides facing +x and -x.

**What it does.** Lets air through and keeps fingers out.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>30 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 37 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -45, 0 to 45, 45, 3 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 12804 to 13062 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grille | part cut at z = 1.5: 4268 to 4354 mm², 1 outline, 37 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: row 1 at 0° | part from -50, -24.942, 1.5 to 50, -24.942, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 2 at 0° | part from -50, -16.628, 1.5 to 50, -16.628, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 3 at 0° | part from -50, -8.314, 1.5 to 50, -8.314, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 4 at 0° | part from -50, 0, 1.5 to 50, 0, 1.5: 12.2 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 12.2 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 5 at 0° | part from -50, 8.314, 1.5 to 50, 8.314, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 6 at 0° | part from -50, 16.628, 1.5 to 50, 16.628, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 7 at 0° | part from -50, 24.942, 1.5 to 50, 24.942, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 1 at 60° | part from -3.4, -55.772, 1.5 to 46.6, 30.831, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 2 at 60° | part from -10.6, -51.615, 1.5 to 39.4, 34.987, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 3 at 60° | part from -17.8, -47.458, 1.5 to 32.2, 39.144, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 4 at 60° | part from -25, -43.301, 1.5 to 25, 43.301, 1.5: 12.2 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 12.2 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 5 at 60° | part from -32.2, -39.144, 1.5 to 17.8, 47.458, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 6 at 60° | part from -39.4, -34.987, 1.5 to 10.6, 51.615, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 7 at 60° | part from -46.6, -30.831, 1.5 to 3.4, 55.772, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 1 at 120° | part from 46.6, -30.831, 1.5 to -3.4, 55.772, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 2 at 120° | part from 39.4, -34.987, 1.5 to -10.6, 51.615, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 3 at 120° | part from 32.2, -39.144, 1.5 to -17.8, 47.458, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 4 at 120° | part from 25, -43.301, 1.5 to -25, 43.301, 1.5: 12.2 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 12.2 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 5 at 120° | part from 17.8, -47.458, 1.5 to -32.2, 39.144, 1.5: 16.225 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 16.225 material, after 5.775 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 6 at 120° | part from 10.6, -51.615, 1.5 to -39.4, 34.987, 1.5: 18.615 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 18.615 material, after 8.185 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row 7 at 120° | part from 3.4, -55.772, 1.5 to -46.6, 30.831, 1.5: 19.056 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 19.056 material, after 12.544 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| holes: holes | part: round holes along z at (-28.8, 0, 0.2) (-24, 8.314, 0.2) (-19.2, 16.628, 0.2) (-14.4, 24.942, 0.2) (-24, -8.314, 0.2) (-19.2, 0, 0.2) (-14.4, 8.314, 0.2) (-9.6, 16.628, 0.2) (-4.8, 24.942, 0.2) (-19.2, -16.628, 0.2) (-14.4, -8.314, 0.2) (-9.6, 0, 0.2) and 99 more like them, with only air 3.85 mm and only material 4.8 mm from the middle | A circle just inside the flat sides has to be open. A circle outside the corners, which lie 4.62 mm from the middle, has to be solid. |
| wall: part | no wall of part is thinner than 1.55 mm | The bars are 1.6 mm thick with flat sides, so 0.05 mm is enough for rounding. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Knob with finger grooves

`scalloped-knob`

A turning knob for a shaft with one flat side. It has twelve shallow grooves around it for grip and a beveled top edge.

- 36 mm across, 14 mm tall
- Twelve grooves over the full height, each part of a circle with a 4 mm radius centered 19.5 mm from the axis
- Top edge of the 36 mm round beveled 1.5 mm at 45°
- Shaft hole from below, 10 mm deep with a flat end, 6.2 mm across, with a flat side 1.6 mm from the axis

**Placement.** Axis along z through x = y = 0, underside at z = 0. One groove is centered on the +x axis and the flat side of the hole faces +x.

**What it does.** Turns a 6 mm shaft with a 4.5 mm flat without slipping.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>29 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| volume: part | part of 11745 to 11983 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grooves and shaft hole | part cut at z = 5: 834.5 to 851.4 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: above the shaft hole | part cut at z = 12: 858.8 to 876.2 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: through two grooves | part from -20, 0, 5 to 20, 0, 5: 12.4 material, 4.7 air, 13.9 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: height | part from 10, 0, -2 to 10, 0, 16: 14 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: shaft hole across the flat | part from 0, -20, 5 to 0, 20, 5: 12.4 material, 6.2 air, 12.4 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: shaft hole across the flat at z = 0.2 | part from 0, -20, 0.2 to 0, 20, 0.2: 12.4 material, 6.2 air, 12.4 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: shaft hole and its flat side at z = 0.2 | part from -20, 0, 0.2 to 20, 0, 0.2: 12.4 material, 4.7 air, 13.9 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: shaft hole across the flat at z = 9.8 | part from 0, -20, 9.8 to 0, 20, 9.8: 12.4 material, 6.2 air, 12.4 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: shaft hole and its flat side at z = 9.8 | part from -20, 0, 9.8 to 20, 0, 9.8: 12.4 material, 4.7 air, 13.9 material, after 4.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: material above the shaft | part from 0, 0, -2 to 0, 0, 16: 4 material, after 12 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: beveled edge at 15° | part from -19.319, -5.176, 13.25 to 19.319, 5.176, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: beveled edge at 45° | part from -14.142, -14.142, 13.25 to 14.142, 14.142, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: beveled edge at 75° | part from -5.176, -19.319, 13.25 to 5.176, 19.319, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: beveled edge at 105° | part from 5.176, -19.319, 13.25 to -5.176, 19.319, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: beveled edge at 135° | part from 14.142, -14.142, 13.25 to -14.142, 14.142, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: beveled edge at 165° | part from 19.319, -5.176, 13.25 to -19.319, 5.176, 13.25: 34.5 material, after 2.75 of air, within 0.15 | Halfway up the bevel. On a slope of 45°, flat pieces cost 0.07 mm on each side. |
| line: width at 15° | part from -19.319, -5.176, 5 to 19.319, 5.176, 5: 14.9 material, 4.756 air, 16.344 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: width at 45° | part from -14.142, -14.142, 5 to 14.142, 14.142, 5: 14.9 material, 5.363 air, 15.737 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: width at 75° | part from -5.176, -19.319, 5 to 5.176, 19.319, 5: 14.9 material, 6.2 air, 14.9 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: width at 105° | part from 5.176, -19.319, 5 to -5.176, 19.319, 5: 14.9 material, 6.2 air, 14.9 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: width at 135° | part from 14.142, -14.142, 5 to -14.142, 14.142, 5: 15.737 material, 5.363 air, 14.9 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: width at 165° | part from 19.319, -5.176, 5 to -19.319, 5.176, 5: 16.344 material, 4.756 air, 14.9 material, after 2 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: round grooves | part: material at (15.863, 2.1, 5) (15.3, 0, 5) (15.863, -2.1, 5) (12.687, 9.75, 5) (13.25, 7.65, 5) (14.787, 6.113, 5) (6.113, 14.787, 5) (7.65, 13.25, 5) (9.75, 12.687, 5) (-2.1, 15.863, 5) (0, 15.3, 5) (2.1, 15.863, 5) and 24 more like them, air at (16.209, 1.9, 5) (15.7, 0, 5) (16.209, -1.9, 5) (13.087, 9.75, 5) (13.597, 7.85, 5) (14.987, 6.459, 5) (6.459, 14.987, 5) (7.85, 13.597, 5) (9.75, 13.087, 5) (-1.9, 16.209, 5) (0, 15.7, 5) (1.9, 16.209, 5) and 24 more like them | The points lie 0.2 mm on either side of each groove, more than flat pieces cost. |
| points: evenly spaced grooves | part: material at (16.904, 4.529, 5) (12.374, 12.374, 5) (4.529, 16.904, 5) (-4.529, 16.904, 5) (-12.374, 12.374, 5) (-16.904, 4.529, 5) (-16.904, -4.529, 5) (-12.374, -12.374, 5) (-4.529, -16.904, 5) (4.529, -16.904, 5) (12.374, -12.374, 5) (16.904, -4.529, 5), air at (16, 0, 5) (13.856, 8, 5) (8, 13.856, 5) (0, 16, 5) (-8, 13.856, 5) (-13.856, 8, 5) (-16, 0, 5) (-13.856, -8, 5) (-8, -13.856, 5) (0, -16, 5) (8, -13.856, 5) (13.856, -8, 5) | The points lie 0.5 mm from the true surface, more than flat pieces cost. |
| overhang: part | at most 32 mm² of part hangs more than 50° from upright | Only the ceiling of the shaft hole hangs, 26 mm². It is a 6 mm bridge. |
| starts: part | only these layers of part start in the air: 1 patch, 9.9 to 10.1 mm above the bed and at most 6.4 mm long | The ceiling of the shaft hole is a bridge 6 mm long that is held all around. |

</details>

### Adapter between two hoses

`hose-adapter`

A straight connector that joins a wide hose to a narrow one. Each end has three barbs that let the hose slide on and hold it there. A collar in the middle stops both hoses.

- 56 mm long
- Wide end, z = 0 to 24: three barbs of 8 mm, each growing evenly from 19 to 21 mm across toward the collar
- Collar, z = 24 to 32: growing evenly from 21 to 29 mm across in the first 4 mm, then 29 mm for 4 mm
- Narrow end, z = 32 to 56: three barbs of 8 mm, each shrinking evenly from 15 to 13 mm across away from the collar
- Bore 15 mm across up to z = 28, narrowing evenly to 9 mm at z = 33, then 9 mm to the end

**Placement.** Axis along z through x = y = 0, wide end at z = 0.

**What it does.** Water flows through without a leak. No wall is thinner than 2 mm.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>40 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -14.5, -14.5, 0 to 14.5, 14.5, 56 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 8792 to 8970 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: wide end | part cut at z = 12: 133.3 to 141.6 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick. |
| section: collar | part cut at z = 30: 530.5 to 541.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: narrow end | part cut at z = 52: 87.611 to 93.03 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick. |
| line: foot of the wide barb at z = 0 | part from -20, 0, 1 to 20, 0, 1: 2.125 material, 15 air, 2.125 material, after 10.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the wide barb at z = 0 | part from -20, 0, 7 to 20, 0, 7: 2.875 material, 15 air, 2.875 material, after 9.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of the narrow barb at z = 32 | part from 0, -20, 33 to 0, 20, 33: 2.875 material, 9 air, 2.875 material, after 12.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the narrow barb at z = 32 | part from 0, -20, 39 to 0, 20, 39: 2.125 material, 9 air, 2.125 material, after 13.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of the wide barb at z = 8 | part from -20, 0, 9 to 20, 0, 9: 2.125 material, 15 air, 2.125 material, after 10.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the wide barb at z = 8 | part from -20, 0, 15 to 20, 0, 15: 2.875 material, 15 air, 2.875 material, after 9.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of the narrow barb at z = 40 | part from 0, -20, 41 to 0, 20, 41: 2.875 material, 9 air, 2.875 material, after 12.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the narrow barb at z = 40 | part from 0, -20, 47 to 0, 20, 47: 2.125 material, 9 air, 2.125 material, after 13.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of the wide barb at z = 16 | part from -20, 0, 17 to 20, 0, 17: 2.125 material, 15 air, 2.125 material, after 10.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the wide barb at z = 16 | part from -20, 0, 23 to 20, 0, 23: 2.875 material, 15 air, 2.875 material, after 9.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of the narrow barb at z = 48 | part from 0, -20, 49 to 0, 20, 49: 2.875 material, 9 air, 2.875 material, after 12.625 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: end of the narrow barb at z = 48 | part from 0, -20, 55 to 0, 20, 55: 2.125 material, 9 air, 2.125 material, after 13.375 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| posts: foot of the wide barb at z = 0, all around | part: a round post along z at (0, 0, 0.4), with only material 9.4 mm and only air 9.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the wide barb at z = 0, all around | part: a round post along z at (0, 0, 7.6), with only material 10.3 mm and only air 10.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot of the narrow barb at z = 32, all around | part: a round post along z at (0, 0, 32.4), with only material 7.3 mm and only air 7.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the narrow barb at z = 32, all around | part: a round post along z at (0, 0, 39.6), with only material 6.4 mm and only air 6.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot of the wide barb at z = 8, all around | part: a round post along z at (0, 0, 8.4), with only material 9.4 mm and only air 9.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the wide barb at z = 8, all around | part: a round post along z at (0, 0, 15.6), with only material 10.3 mm and only air 10.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot of the narrow barb at z = 40, all around | part: a round post along z at (0, 0, 40.4), with only material 7.3 mm and only air 7.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the narrow barb at z = 40, all around | part: a round post along z at (0, 0, 47.6), with only material 6.4 mm and only air 6.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot of the wide barb at z = 16, all around | part: a round post along z at (0, 0, 16.4), with only material 9.4 mm and only air 9.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the wide barb at z = 16, all around | part: a round post along z at (0, 0, 23.6), with only material 10.3 mm and only air 10.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot of the narrow barb at z = 48, all around | part: a round post along z at (0, 0, 48.4), with only material 7.3 mm and only air 7.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: end of the narrow barb at z = 48, all around | part: a round post along z at (0, 0, 55.6), with only material 6.4 mm and only air 6.7 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: slope to the collar | part from -20, 0, 26 to 20, 0, 26: 5 material, 15 air, 5 material, after 7.5 of air, within 0.13 | On a slope of 45°, flat pieces cost 0.07 mm, and 0.05 mm in the bore. |
| line: collar and narrowing bore | part from -20, 0, 30 to 20, 0, 30: 8.2 material, 12.6 air, 8.2 material, after 5.5 of air, within 0.12 | Flat pieces cost 0.05 mm on the outside and 0.06 mm in the sloping bore. |
| line: height of the collar | part from 13, 0, -5 to 13, 0, 60: 5.5 material, after 31.5 of air, within 0.08 | The line starts on a slope of 45°, where flat pieces cost 0.07 mm. |
| posts: collar | part: a round post along z at (0, 0, 30), with only material 14.35 mm and only air 14.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bore | part: round holes along z at (0, 0, 0.2) (0, 0, 2) (0, 0, 20) (0, 0, 27.8), with only air 7.35 mm and only material 7.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: narrow bore | part: round holes along z at (0, 0, 33.2) (0, 0, 38) (0, 0, 54) (0, 0, 55.8), with only air 4.35 mm and only material 4.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| wall: part | no wall of part is thinner than 1.9 mm | The wall is 2 mm at the thin end of each barb, and 2.06 mm where the bore narrows. Flat pieces may cost 0.05 mm on each side. |
| overhang: part | at most 100 mm² of part hangs more than 50° from upright | The two upper barbs start with a flat ledge 1 mm wide, 44 mm² each. That is a little more than two lines of plastic, which may sag a little but hold without support. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

## Level 3. Threads, snap fits, ribs, hinges, swept bars and gears

### Jar with a screw lid

`screw-jar`

A small round jar with a screw lid for spices or screws. The lid turns on easily by hand and holds when I lift the jar by it.

- Jar 60 mm across and 50 mm tall, inside 47 mm across, floor 3 mm
- At z = 36 the jar steps in to a neck 52 mm across, which leaves a flat shoulder
- Right-hand thread on the neck: 4 mm rise per turn, 2.5 turns between z = 37 and 50, 1.5 mm tall. The ridge has straight sides and is 2.6 mm wide at the neck and 0.8 mm at its crest. Each end may run out over the last sixth of a turn
- Lid 64 mm across, from z = 37.4 to 53.4, its top 3 mm thick
- Inside of the lid 56 mm across, with a matching ridge that points inward. It has the same shape and also 2.5 turns, between the open end of the lid and its top

**Placement.** Both parts as they sit when closed: axis along z through x = y = 0, underside of the jar at z = 0, 0.4 mm of air between the rim of the jar and the lid. The thread may start at any angle.

**What it does.** The lid screws off with about two and a half turns to the left. It cannot be pulled off, and there is at least 0.25 mm of air all around the thread.

**Deliver.** A folder with `jar.stl`, `lid.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `jar` prints as placed, without supports. `lid` prints with -z up.

The request leaves the start of the thread open, so the checker first turns the lid to where it has the most room.

<details><summary>29 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: jar | 1 separate body in jar | A count has no tolerance. |
| bodies: lid | 1 separate body in lid | A count has no tolerance. |
| tunnels: jar | 0 ways through jar | A count has no tolerance. |
| tunnels: lid | 0 ways through lid | A count has no tolerance. |
| bounds: jar | jar from -30, -30, 0 to 30, 30, 50 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: lid | lid from -32, -32, 37.4 to 32, 32, 53.4 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: jar | jar of 50028 to 52070 mm³ | 2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly. |
| volume: lid | lid of 20133 to 20955 mm³ | 2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly. |
| section: jar wall | jar cut at z = 20: 1082 to 1103 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: floor | jar from 5, 5, -5 to 5, 5, 55: 3 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lid top | lid from 5, 5, 30 to 5, 5, 60: 3 material, after 20.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: jar outside | jar: round posts along z at (0, 0, 2) (0, 0, 35.5), with only material 29.85 mm and only air 30.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: jar inside | jar: round holes along z at (0, 0, 3.2) (0, 0, 4) (0, 0, 49) (0, 0, 49.8), with only air 23.35 mm and only material 23.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: shoulder | jar from 28.7, 0, -5 to 28.7, 0, 55: 36 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: bare neck | jar: a round post along z at (0, 0, 36.5), with only material 25.85 mm and only air 26.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: neck | jar: round posts along z at (0, 0, 39) (0, 0, 43) (0, 0, 48), with only material 25.85 mm and only air 27.65 mm from the middle | The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest. |
| posts: lid outside | lid: round posts along z at (0, 0, 38) (0, 0, 53), with only material 31.85 mm and only air 32.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: lid inside | lid: round holes along z at (0, 0, 38) (0, 0, 44) (0, 0, 50), with only air 26.35 mm and only material 28.15 mm from the middle | The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest. |
| thread: jar near its foot | jar: a right-hand ridge that rises 4 mm per turn and is 2.24 mm wide at 26.3 mm from the middle, both within 0.2. It lies between z = 37 and 50, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: jar halfway up | jar: a right-hand ridge that rises 4 mm per turn and is 1.7 mm wide at 26.75 mm from the middle, both within 0.2. It lies between z = 37 and 50, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: jar near its crest | jar: a right-hand ridge that rises 4 mm per turn and is 1.16 mm wide at 27.2 mm from the middle, both within 0.2. It lies between z = 37 and 50, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: lid near its foot | lid: a right-hand ridge that rises 4 mm per turn and is 2.24 mm wide at 27.7 mm from the middle, both within 0.2. It lies between z = 37.4 and 50.4, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: lid halfway up | lid: a right-hand ridge that rises 4 mm per turn and is 1.7 mm wide at 27.25 mm from the middle, both within 0.2. It lies between z = 37.4 and 50.4, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: lid near its crest | lid: a right-hand ridge that rises 4 mm per turn and is 1.16 mm wide at 26.8 mm from the middle, both within 0.2. It lies between z = 37.4 and 50.4, and climbs at least 8.667 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| gap: thread, closed | 0.25 to 0.55 mm between jar and lid | The drawn sizes leave 0.4 mm at the rim and 0.5 mm at the thread. Less than 0.25 mm binds on most printers, and more than 0.55 mm is not a thread of this size. |
| free: lid unscrews | at least 0.25 mm between jar and lid all the way | The same room as in the closed lid, over three and a half turns. That is more than the thread is long, so the lid ends up free. |
| blocked: lid holds | jar and lid stop each other: 2 mm straight up, 1 mm down, a turn to the right | The ridges have at most 0.6 mm of play along the axis, so 2 mm without turning must meet the thread. The rim stops the lid after 0.4 mm. |
| overhang: jar | at most 900 mm² of jar hangs more than 50° from upright | The lower side of the ridge leans 59° from upright, 1.75 mm wide over 420 mm of thread, which is 740 mm². Each layer reaches 0.33 mm beyond the one below, less than the width of a line of plastic, so it prints well. The step to the neck faces up. |
| starts: jar | no layer of jar starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Cover that clips into a frame

`snap-cover`

A frame with two slots, and a cover with two springy arms that click through the slots. Small hooks at the ends of the arms hold the cover down until someone squeezes the arms together.

- Frame 60 x 30 x 8 mm
- Two slots straight through the frame, from 16.2 to 20.3 mm from the middle, 8.6 mm wide, one at each end
- Cover plate 60 x 30 x 3 mm
- Two arms 2 mm thick and 8 mm wide, their outside 20 mm from the middle. Slots and arms are centered on the 30 mm width
- Hooks as wide as the arms, reaching 1.5 mm further out. Their flat top lies 0.2 mm below the frame, their outside is upright for 2 mm and then slants straight back to the arm over 2 mm

**Placement.** Both parts as they sit when clipped in: middle at x = y = 0, long side along x, frame from z = 0 to 8, cover plate from z = 8.2 to 11.2, arms down to z = -4.2.

**What it does.** Stays closed when pulled, and comes out once the hooks have moved 1.3 mm inward. The slots leave the arms room for that. The hooks are small enough to print hanging over.

**Deliver.** A folder with `frame.stl`, `cover.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `cover` prints with -z up, without supports.

<details><summary>31 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: frame | 1 separate body in frame | A count has no tolerance. |
| bodies: cover | 1 separate body in cover | A count has no tolerance. |
| tunnels: frame | 2 ways through frame | A count has no tolerance. |
| tunnels: cover | 0 ways through cover | A count has no tolerance. |
| bounds: frame | frame from -30, -15, 0 to 30, 15, 8 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: cover | cover from -30, -15, -4.2 to 30, 15, 11.2 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: frame | frame of 13697 to 13974 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: cover | cover of 5810 to 5927 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| line: slots | frame from -35, 0, 4 to 35, 0, 4: 9.7 material, 4.1 air, 32.4 material, 4.1 air, 9.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slots at z = 0.2 | frame from -35, 0, 0.2 to 35, 0, 0.2: 9.7 material, 4.1 air, 32.4 material, 4.1 air, 9.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slots at z = 7.8 | frame from -35, 0, 7.8 to 35, 0, 7.8: 9.7 material, 4.1 air, 32.4 material, 4.1 air, 9.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = -20 | frame from -20, -20, 4 to -20, 20, 4: 10.7 material, 8.6 air, 10.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = -16.5 | frame from -16.5, -20, 4 to -16.5, 20, 4: 10.7 material, 8.6 air, 10.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = 16.5 | frame from 16.5, -20, 4 to 16.5, 20, 4: 10.7 material, 8.6 air, 10.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width at x = 20 | frame from 20, -20, 4 to 20, 20, 4: 10.7 material, 8.6 air, 10.7 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arms | cover from -35, 0, 4 to 35, 0, 4: 2 material, 36 air, 2 material, after 15 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arm width at x = -19 | cover from -19, -20, 4 to -19, 20, 4: 8 material, after 16 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arm length at x = -19 | cover from -19, 0, -6 to -19, 0, 15: 15.4 material, after 1.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arm width at x = 19 | cover from 19, -20, 4 to 19, 20, 4: 8 material, after 16 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arm length at x = 19 | cover from 19, 0, -6 to 19, 0, 15: 15.4 material, after 1.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hook width at x = -21 | cover from -21, -20, -1 to -21, 20, -1: 8 material, after 16 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hook height at x = -21 | cover from -21, 0, -6 to -21, 0, 15: 2.667 material, 8.4 air, 3 material, after 3.133 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hook width at x = 21 | cover from 21, -20, -1 to 21, 20, -1: 8 material, after 16 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hook height at x = 21 | cover from 21, 0, -6 to 21, 0, 15: 2.667 material, 8.4 air, 3 material, after 3.133 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slanted hook tips | cover from -35, 0, -3.2 to 35, 0, -3.2: 2.75 material, 36 air, 2.75 material, after 14.25 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hooks | cover from -35, 0, -1 to 35, 0, -1: 3.5 material, 36 air, 3.5 material, after 13.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: cover in frame | 0.12 to 0.3 mm between frame and cover | The drawn gap is 0.2 mm above and below the frame and 0.3 mm around the arms. Below 0.12 mm the parts stick, above 0.3 mm the cover rattles. |
| blocked: cover holds | frame and cover stop each other: 1 mm up, 1 mm down, 1 mm along x, 1 mm against x, 1 mm along y, 1 mm against y | No gap in the request is wider than 0.3 mm, so 1 mm always meets the frame. The hooks reach 1.2 mm under it. |
| overhang: cover | at most 28 mm² of cover hangs more than 50° from upright | The cover prints on its flat top. The two hooks then hang over by 1.5 x 8 mm each, 24 mm² together, which is short enough to print. |
| starts: cover | only these layers of cover start in the air: 2 patches, 11.3 to 11.5 mm above the bed and at most 8.3 mm long | Each hook starts with a flat ledge that the arm holds along its whole width of 8 mm. It reaches out 1.5 mm, which is short enough to print. |
| thin: cover | at most 9% of the surface of cover has less than 1.9 mm behind it | The arms are 2 mm thick, and only the slanted hook tips are thinner. Those are 3% of the surface. |

</details>

### Tapered cover with ribs

`ribbed-cover`

A light cover for a machine that is stiff although its walls are thin. The sides slant inward toward the top, and ribs under the top form a grid.

- 120 x 80 mm at the open bottom and 108 x 68 mm at the top, 32 mm tall, with straight slanted sides
- Walls 2 mm thick, measured level, and top 2.4 mm thick
- Ribs 1.6 mm thick that hang 6 mm down from the inside of the top and reach from wall to wall: one along the length in the middle, and three across it at x = -25, 0 and 25

**Placement.** Middle at x = y = 0, long side along x, open bottom at z = 0, top at z = 32.

**What it does.** Bends little when pressed in the middle, and prints upside down without support.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints with -z up, without supports.

<details><summary>19 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -60, -40, 0 to 60, 40, 32 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 42156 to 43008 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: walls | part cut at z = 12: 740.5 to 755.5 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: ribs | part cut at z = 26: 1174 to 1198 mm², 1 outline, 8 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: side walls | part from -65, 10, 16 to 65, 10, 16: 2 material, 110 air, 2 material, after 8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: ribs across | part from -65, 10, 26 to 65, 10, 26: 2 material, 27.325 air, 1.6 material, 23.4 air, 1.6 material, 23.4 air, 1.6 material, 27.325 air, 2 material, after 9.875 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: top | part from 12, 10, -5 to 12, 10, 40: 2.4 material, after 34.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth at -25, 10 | part from -25, 10, -5 to -25, 10, 40: 8.4 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth at 0, 10 | part from 0, 10, -5 to 0, 10, 40: 8.4 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth at 25, 10 | part from 25, 10, -5 to 25, 10, 40: 8.4 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth at 12, 0 | part from 12, 0, -5 to 12, 0, 40: 8.4 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth at -40, 0 | part from -40, 0, -5 to -40, 0, 40: 8.4 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib along the length | part from 12, -45, 26 to 12, 45, 26: 2 material, 32.325 air, 1.6 material, 32.325 air, 2 material, after 9.875 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| thin: part | at most 1.5% of the surface of part has less than 1.5 mm behind it | The thinnest parts are the ribs at 1.6 mm. 1.5% covers the lowest 0.4 mm of the walls, where straight through a slanted wall means out at the bottom. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Upside down, the walls lean outward by 11° only. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| bed: part | at least 7200 mm² of part on the bed | The top is 108 x 68 mm, 7,344 mm². |

</details>

### Hinge with a loose pin

`pin-hinge`

A door hinge made of two leaves and a pin that slides in from one end. Each leaf has two screw holes.

- Leaves 60 mm long and 4 mm thick, reaching 36 mm to each side of the pin
- Five barrel sections 12 mm across and 11.6 mm long, 0.5 mm apart. The left leaf has the first, third and fifth, the right leaf the second and fourth
- Beside each barrel section of the other leaf, a leaf ends in a flat upright face, 6.5 mm from the pin axis
- Pin 5 mm across and 60 mm long, with a head 9 mm across and 2 mm thick. Hole for the pin 5.4 mm across
- Screw holes 4.5 mm across, 22 mm from the pin axis and 36 mm apart, centered on the length

**Placement.** Laid open flat: undersides at z = 0, pin axis along y at x = 0 and z = 6, left leaf toward -x, right leaf toward +x. Leaves and pin reach from y = -30 to 30, and the head of the pin lies beyond y = 30, 0.2 mm away from the barrel.

**What it does.** The right leaf swings half a turn, until it lies over the left one. The leaves cannot come apart while the pin is in.

**Deliver.** A folder with `left.stl`, `right.stl`, `pin.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `left` and `right` print as placed, without supports. `pin` prints with -y up.

<details><summary>40 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: left | 1 separate body in left | A count has no tolerance. |
| bodies: right | 1 separate body in right | A count has no tolerance. |
| bodies: pin | 1 separate body in pin | A count has no tolerance. |
| tunnels: left | 5 ways through left | Two screw holes and one bore in each of three barrel sections. |
| tunnels: right | 4 ways through right | Two screw holes and one bore in each of two barrel sections. |
| bounds: left | left from -36, -30, 0 to 6, 30, 12 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: right | right from -6, -30, 0 to 36, 30, 12 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: pin | pin from -4.5, -30, 1.5 to 4.5, 32.2, 10.5 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: left | left of 10318 to 10526 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: right | right of 9173 to 9358 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: pin | pin of 1270 to 1349 mm³ | 3% covers curves cut into flat pieces, which matter more on a pin this thin. A pin 0.1 mm too thick or thin adds 4%. |
| line: barrel sections of the left leaf | left from 0, -35, 10.5 to 0, 35, 10.5: 11.6 material, 12.6 air, 11.6 material, 12.6 air, 11.6 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: barrel sections of the right leaf | right from 0, -35, 10.5 to 0, 35, 10.5: 11.6 material, 12.6 air, 11.6 material, after 17.1 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| holes: screw holes of the left leaf | left: round holes along z at (-22, -18, 0.2) (-22, 18, 0.2) (-22, -18, 2) (-22, 18, 2) (-22, -18, 3.8) (-22, 18, 3.8), with only air 2.1 mm and only material 2.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes of the right leaf | right: round holes along z at (22, -18, 0.2) (22, 18, 0.2) (22, -18, 2) (22, 18, 2) (22, -18, 3.8) (22, 18, 3.8), with only air 2.1 mm and only material 2.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bores of the left leaf | left: round holes along y at (0, -24.2, 6) (0, 0, 6) (0, 24.2, 6), with only air 2.55 mm and only material 2.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bores of the right leaf | right: round holes along y at (0, -12.1, 6) (0, 12.1, 6), with only air 2.55 mm and only material 2.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: pin | pin: round posts along y at (0, -29, 6) (0, 0, 6) (0, 29.8, 6), with only material 2.35 mm and only air 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: head of the pin | pin: a round post along y at (0, 31.2, 6), with only material 4.35 mm and only air 4.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: head thickness | pin from 3.5, -35, 6 to 3.5, 35, 6: 2 material, after 65.2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: left leaf keeps away at y = -12.1 | left from -40, -12.1, 2 to 10, -12.1, 2: 29.5 material, after 4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: left leaf keeps away at y = 12.1 | left from -40, 12.1, 2 to 10, 12.1, 2: 29.5 material, after 4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: right leaf keeps away at y = -24.2 | right from -10, -24.2, 2 to 40, -24.2, 2: 29.5 material, after 16.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: right leaf keeps away at y = 0 | right from -10, 0, 2 to 40, 0, 2: 29.5 material, after 16.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: right leaf keeps away at y = 24.2 | right from -10, 24.2, 2 to 40, 24.2, 2: 29.5 material, after 16.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the left leaf | left from -30, 0, -5 to -30, 0, 15: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the right leaf | right from 30, 0, -5 to 30, 0, 15: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: between the leaves | 0.3 to 0.55 mm between left and right | The drawn gap is 0.5 mm. Less than 0.3 mm would rub, and 0.05 mm covers flat pieces. |
| gap: pin in the right leaf | 0.12 to 0.25 mm between pin and right | The drawn gap is 0.2 mm on each side. Flat pieces may cost 0.05 mm on each part. |
| gap: pin in the left leaf | 0.12 to 0.25 mm between pin and left | The drawn gap is 0.2 mm on each side and under the head. Flat pieces may cost 0.05 mm on each part. |
| free: right leaf swings | at least 0.12 mm between left and right, pin and right all the way | The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part. |
| sunk: right leaf swings on a door | after pin has sunk onto left, right has sunk onto left or pin along 0, -1, 0, no piece has to climb by more than 0.05 mm all the way | With the head of the pin on top, the pin hangs from the left leaf and the right leaf stands on its barrels. Their faces are flat, so it stays at one height. 0.05 mm covers flat pieces. |
| sunk: right leaf swings on a table | after pin has sunk onto left, right has sunk onto left or pin along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | A loose piece lies on the next one, so gravity closes the gaps between them. It must not have to climb while the parts move. 0.05 mm covers flat pieces. |
| free: pin slides out | at least 0.12 mm between pin and left, pin and right all the way | The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part. |
| blocked: pin holds the right leaf | pin and right stop each other: 1 mm along x, 1 mm against x, 1 mm down, 1 mm up | The pin has 0.2 mm of room, so 1 mm must meet it. |
| blocked: barrels hold the right leaf | left and right stop each other: 1 mm along y, 1 mm against y | The barrel sections are 0.5 mm apart, so 1 mm must meet. |
| overhang: left | at most 330 mm² of left hangs more than 50° from upright | The lower quarter of the barrels lies on the bed or next to it, and the tops of the bores are arches 3.5 mm wide. Together that is 290 mm². |
| overhang: right | at most 330 mm² of right hangs more than 50° from upright | The lower quarter of the barrels lies on the bed or next to it, and the tops of the bores are arches 3.5 mm wide. Together that is 290 mm². |
| starts: left | no layer of left starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: right | no layer of right starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Curved drawer handle

`pull-handle`

A handle for a drawer: a flattened oval bar that rises from two round feet and bends smoothly into the grip. Screws come from behind, through the drawer front into the feet.

- Feet 24 mm across and 5 mm thick, 96 mm apart from middle to middle
- The cross-section of the bar is an ellipse, 16 mm wide and 10 mm thick, everywhere the same
- The middle line of the bar rises straight from the middle of each foot to z = 14, bends with a 16 mm radius, and runs level at z = 30
- Screw holes from behind in the middle of each foot, 3.4 mm across and 14 mm deep, with a flat bottom

**Placement.** Feet on z = 0, their middles at x = -48 and 48, y = 0. The wide side of the bar lies along y.

**What it does.** Leaves 25 mm for the fingers and has no sharp bend.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, with supports under the grip.

<details><summary>21 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | The arch is open toward the drawer and the screw holes end in the material, so nothing leads through the part itself. |
| bounds: part | part from -60, -12, 0 to 60, 12, 35 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 20682 to 21100 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grip | part cut at x = 0: 124.4 to 126.9 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: both sides of the arch | part cut at z = 15: 246.3 to 256.4 mm², 2 outlines, 0 holes | 2% covers curves cut into flat pieces and the first millimeter of the bend. |
| section: feet | part cut at z = 2.5: 877.8 to 895.5 mm², 2 outlines, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: grip thickness | part from 0, 0, -1 to 0, 0, 40: 10 material, after 26 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: grip width | part from 0, -15, 30 to 0, 15, 30: 16 material, after 7 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: screw hole depth at x = -48 | part from -48, 0, -1 to -48, 0, 40: 13.601 material, after 15 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: screw hole depth at x = 48 | part from 48, 0, -1 to 48, 0, 40: 13.601 material, after 15 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| holes: screw holes | part: round holes along z at (-48, 0, 0.2) (48, 0, 0.2) (-48, 0, 2) (48, 0, 2) (-48, 0, 13.8) (48, 0, 13.8), with only air 1.55 mm and only material 1.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: feet | part: round posts along z at (-48, 0, 2.5) (48, 0, 2.5), with only material 11.85 mm and only air 12.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: height of the foot at x = -57 | part from -57, 0, -5 to -57, 0, 40: 5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the foot at x = 57 | part from 57, 0, -5 to 57, 0, 40: 5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: both legs | part from -65, 5, 10 to 65, 5, 10: 7.806 material, 88.194 air, 7.806 material, after 13.097 of air, within 0.13 | The line meets the oval at a slant, which stretches the 0.05 mm of flat pieces on each side. |
| line: width of the leg at x = -48 | part from -45, -15, 10 to -45, 15, 10: 12.8 material, after 8.6 of air, within 0.13 | The line meets the oval at a slant, which stretches the 0.05 mm of flat pieces on each side. |
| line: width of the leg at x = 48 | part from 51, -15, 10 to 51, 15, 10: 12.8 material, after 8.6 of air, within 0.13 | The line meets the oval at a slant, which stretches the 0.05 mm of flat pieces on each side. |
| line: thickness in the bend | part from -49.678, 0, 31.678 to -35.536, 0, 17.536: 10 material, after 4 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: round bends | part: material at (-43.3, 0, 25.3) (43.3, 0, 25.3), air at (-49.5, 0, 31.5) (49.5, 0, 31.5) (-39, 0, 21) (39, 0, 21) (0, 0, 24.5) | A square corner or a wider bend would cross one of these points. Each is at least 0.5 mm from the true surface. |
| starts: part | only these layers of part start in the air: 2 patches, 13.9 to 14.1 mm above the bed and at most 3.6 mm long, 2 patches, 24.6 to 25.4 mm above the bed and at most 75 mm long, 2 edges, 24.6 to 25.4 mm above the bed and at most 75 mm long | The flat ends of the screw holes are bridges 3.4 mm long. The underside of the grip rests on supports, and coarse flat pieces may meet there in an edge. |

</details>

### Pair of gears

`gear-pair`

Two gears that run together quietly: a small one with 18 teeth on a motor shaft and a large one with 30 teeth.

- Straight involute teeth, module 2, pressure angle 20°, 10 mm thick
- Small gear with 18 teeth, 40 mm across the tips, bore 6 mm
- Large gear with 30 teeth, 64 mm across the tips, bore 8 mm
- Shafts 48 mm apart
- Tooth roots 2.5 mm below the pitch circle. Each tooth 0.15 mm thinner than half the pitch, so that the gears turn freely

**Placement.** Small gear around x = y = 0, large gear around x = 48 and y = 0, both from z = 0 to 10. The teeth may point in any direction.

**What it does.** 18 to 30 is the only ratio at which they turn, without touching or skipping.

**Deliver.** A folder with `small.stl`, `large.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `small` and `large` print as placed, without supports.

The request leaves the direction of the teeth open, so the checker first turns the large gear within one tooth to where it has the most room.

<details><summary>21 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: small | 1 separate body in small | A count has no tolerance. |
| bodies: large | 1 separate body in large | A count has no tolerance. |
| tunnels: small | 1 way through small | A count has no tolerance. |
| tunnels: large | 1 way through large | A count has no tolerance. |
| bounds: small | small from -20, -20, 0 to 20, 20, 10 within 0.35 | A tooth tip need not point along an axis. With 18 teeth, that costs up to 0.31 mm. |
| bounds: large | large from 16, -32, 0 to 80, 32, 10 within 0.25 | A tooth tip need not point along an axis. With 30 teeth, that costs up to 0.18 mm. |
| volume: small | small of 9350 to 9635 mm³ | 1.5% covers the rounding at the tooth roots, which the request leaves open. |
| volume: large | large of 26781 to 27596 mm³ | 1.5% covers the rounding at the tooth roots, which the request leaves open. |
| teeth: small | small: 18 evenly spaced teeth, open between them at 15.8 mm, 10.862° wide at 17.3 mm, 9.523° wide at 18 mm, 6.792° wide at 19 mm, 4.142° wide at 19.8 mm from the middle, at heights of 0.5, 5, 9.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| teeth: large | large: 30 evenly spaced teeth, open between them at 27.8 mm, 6.593° wide at 29.3 mm, 5.714° wide at 30 mm, 4.166° wide at 31 mm, 2.735° wide at 31.8 mm from the middle, at heights of 0.5, 5, 9.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| posts: roots and tips of the small gear | small: a round post along z at (0, 0, 5), with only material 15.35 mm and only air 20.15 mm from the middle | One circle lies 0.15 mm below the roots of the teeth and the other 0.15 mm beyond their tips, more than flat pieces cost. |
| posts: roots and tips of the large gear | large: a round post along z at (48, 0, 5), with only material 27.35 mm and only air 32.15 mm from the middle | One circle lies 0.15 mm below the roots of the teeth and the other 0.15 mm beyond their tips, more than flat pieces cost. |
| holes: bore of the small gear | small: round holes along z at (0, 0, 0.2) (0, 0, 1) (0, 0, 9) (0, 0, 9.8), with only air 2.85 mm and only material 3.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bore of the large gear | large: round holes along z at (48, 0, 0.2) (48, 0, 1) (48, 0, 9) (48, 0, 9.8), with only air 3.85 mm and only material 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| gap: between the teeth | 0.08 to 0.2 mm between small and large | The thinner teeth leave 0.3 mm along the pitch circle, 0.14 mm on each side straight across the flank. |
| free: gears turn together | at least 0.04 mm between small and large all the way | Two teeth pass by, so every position of the mesh is seen. 0.04 mm leaves room for flat pieces on both flanks. |
| blocked: large gear cannot turn alone | small and large stop each other: 4° to the left, 4° to the right | The play is 0.6°, and one tooth takes 12°. |
| overhang: small | at most 1 mm² of small hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| overhang: large | at most 1 mm² of large hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| starts: small | no layer of small starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: large | no layer of large starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Vent grille with over a thousand holes

`vent-grille`

A large flat grille for an air vent, with round holes in staggered rows all over it. It is screwed on at its four corners.

- 240 x 240 mm, 3 mm thick, outer corners with a 10 mm radius
- Holes 5 mm across, 7 mm from middle to middle along a row, in 37 rows that are 6 mm apart
- Rows of 31 and 30 holes take turns, starting and ending with 31, so there are 1,129 holes. The holes of a row lie halfway between those of the rows beside it
- Four screw holes 4.5 mm across, their middles 8 mm from the two edges beside them

**Placement.** Middle at x = y = 0, underside at z = 0, rows along x. One hole has its middle at x = y = 0.

**What it does.** Lets air through evenly over its whole area.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>13 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1133 ways through part | A count has no tolerance. |
| bounds: part | part from -120, -120, 0 to 120, 120, 3 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 103731 to 107965 mm³ | The holes have 16 m of edge in all. Pieces 0.05 mm inside or outside the true circles change the area by up to 1.7%. Other facts count the holes. |
| section: grille | part cut at z = 1.5: 34577 to 35988 mm², 1 outline, 1133 holes | The holes have 16 m of edge in all. Pieces 0.05 mm inside or outside the true circles change the area by up to 1.7%. Other facts count the holes. |
| line: middle row, near the bottom | part from -14, 0, 0.3 to 14, 0, 0.3: 2 material, 5 air, 2 material, 5 air, 2 material, 5 air, 2 material, after 2.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row beside it, near the top | part from -17.5, 6, 2.7 to 17.5, 6, 2.7: 2 material, 5 air, 2 material, 5 air, 2 material, 5 air, 2 material, 5 air, 2 material, after 2.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: thickness | part from 3.5, 0, -2 to 3.5, 0, 5: 3 material, after 2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| pattern: vents | part cut at z = 0.2, 1.5, 2.8: 1129 round holes at (-105, -108, 1.5) (-98, -108, 1.5) (-91, -108, 1.5) (-84, -108, 1.5) (-77, -108, 1.5) (-70, -108, 1.5) (-63, -108, 1.5) (-56, -108, 1.5) (-49, -108, 1.5) (-42, -108, 1.5) (-35, -108, 1.5) (-28, -108, 1.5) and 1117 more like them, each with its whole edge between 2.35 and 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes | part: round holes along z at (-112, -112, 0.2) (112, -112, 0.2) (-112, 112, 0.2) (112, 112, 0.2) (-112, -112, 1.5) (112, -112, 1.5) (-112, 112, 1.5) (112, 112, 1.5) (-112, -112, 2.8) (112, -112, 2.8) (-112, 112, 2.8) (112, 112, 2.8), with only air 2.1 mm and only material 2.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: rounded corners | part: material at (119.5, 112.5, 1.5) (117, 117, 1.5) (112.5, 119.5, 1.5) (-112.5, 119.5, 1.5) (-117, 117, 1.5) (-119.5, 112.5, 1.5) (-119.5, -112.5, 1.5) (-117, -117, 1.5) (-112.5, -119.5, 1.5) (112.5, -119.5, 1.5) (117, -117, 1.5) (119.5, -112.5, 1.5), air at (119.8, 112.6, 1.5) (117.2, 117.2, 1.5) (112.6, 119.8, 1.5) (-112.6, 119.8, 1.5) (-117.2, 117.2, 1.5) (-119.8, 112.6, 1.5) (-119.8, -112.6, 1.5) (-117.2, -117.2, 1.5) (-112.6, -119.8, 1.5) (112.6, -119.8, 1.5) (117.2, -117.2, 1.5) (119.8, -112.6, 1.5) | The circles lie 0.15 mm on either side of the rounding, more than flat pieces cost. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

## Level 4. Joints printed in place, changing outlines, blends, lattices and split parts

### Hinge printed in one go

`printed-hinge`

A hinge that comes off the printer ready to use, with nothing to assemble: two plates joined by a row of barrel sections that turn on hidden cones.

- Two plates 4 mm thick and 40 mm wide, reaching from 5.5 to 34 mm on each side of the hinge axis
- Five barrel sections 10 mm across and 7.6 mm long, 0.5 mm apart. The first, third and fifth belong to the left plate, the others to the right one. A block as thick as the plate joins each to its plate
- At each gap, a cone on the left plate's barrel reaches into the right plate's barrel. It is 7 mm across at its foot, 2 mm at its tip and 2.5 mm long
- The hollow around each cone has the same shape, moved back by the 0.5 mm of the gap

**Placement.** Laid open flat as it prints: undersides at z = 0, axis along y at x = 0 and z = 5, left plate toward -x. The barrel reaches from y = -20 to 20.

**What it does.** Folds by half a turn until the plates face each other, and never comes apart.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>23 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 2 separate bodies in part | A count has no tolerance. |
| tunnels: left | 0 ways through left | A count has no tolerance. |
| tunnels: right | 0 ways through right | A count has no tolerance. |
| bounds: part | part from -34, -20, 0 to 34, 20, 10 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: left | left of 6626 to 6760 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: right | right of 5633 to 5747 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| line: barrel sections | part from 0, -25, 9 to 0, 25, 9: 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: cones along the axis | part from 0, -25, 5 to 0, 25, 5: 10.1 material, 0.5 air, 2.6 material, 0.5 air, 12.6 material, 0.5 air, 2.6 material, 0.5 air, 10.1 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: plates at y = -8.1 | part from -40, -8.1, 2 to 40, -8.1, 2: 28.5 material, 1.5 air, 38 material, after 6 of air, within 0.08 | Flat faces, and a round that the line meets at a slant. |
| line: plates at y = 8.1 | part from -40, 8.1, 2 to 40, 8.1, 2: 28.5 material, 1.5 air, 38 material, after 6 of air, within 0.08 | Flat faces, and a round that the line meets at a slant. |
| line: plates at y = -16.2 | part from -40, -16.2, 2 to 40, -16.2, 2: 38 material, 1.5 air, 28.5 material, after 6 of air, within 0.08 | Flat faces, and a round that the line meets at a slant. |
| line: plates at y = 0 | part from -40, 0, 2 to 40, 0, 2: 38 material, 1.5 air, 28.5 material, after 6 of air, within 0.08 | Flat faces, and a round that the line meets at a slant. |
| line: plates at y = 16.2 | part from -40, 16.2, 2 to 40, 16.2, 2: 38 material, 1.5 air, 28.5 material, after 6 of air, within 0.08 | Flat faces, and a round that the line meets at a slant. |
| line: plate thickness at x = -20 | part from -20, 0, -5 to -20, 0, 15: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: plate thickness at x = 20 | part from 20, 0, -5 to 20, 0, 15: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: round barrels | part: material at (4.636, -16.2, 6.242) (2.4, -16.2, 9.157) (-1.242, -16.2, 9.636) (-4.157, -16.2, 7.4) (4.636, -8.1, 6.242) (2.4, -8.1, 9.157) (-1.242, -8.1, 9.636) (-4.157, -8.1, 7.4) (4.636, 0, 6.242) (2.4, 0, 9.157) (-1.242, 0, 9.636) (-4.157, 0, 7.4) and 8 more like them, air at (5.023, -16.2, 6.346) (2.6, -16.2, 9.503) (-1.346, -16.2, 10.023) (-4.503, -16.2, 7.6) (5.023, -8.1, 6.346) (2.6, -8.1, 9.503) (-1.346, -8.1, 10.023) (-4.503, -8.1, 7.6) (5.023, 0, 6.346) (2.6, 0, 9.503) (-1.346, 0, 10.023) (-4.503, 0, 7.6) and 8 more like them | The points lie 0.2 mm on either side of the round, more than flat pieces cost. |
| points: cones in their hollows | part: material at (1.884, -11.15, 5.505) (0.975, -11.15, 6.689) (-0.505, -11.15, 6.884) (-1.689, -11.15, 5.975) (2.946, -11.15, 5.789) (1.525, -11.15, 7.641) (-0.789, -11.15, 7.946) (-2.641, -11.15, 6.525) (1.884, -5.05, 5.505) (0.975, -5.05, 6.689) (-0.505, -5.05, 6.884) (-1.689, -5.05, 5.975) and 20 more like them, air at (2.415, -11.15, 5.647) (1.25, -11.15, 7.165) (-0.647, -11.15, 7.415) (-2.165, -11.15, 6.25) (2.415, -5.05, 5.647) (1.25, -5.05, 7.165) (-0.647, -5.05, 7.415) (-2.165, -5.05, 6.25) (2.415, 5.05, 5.647) (1.25, 5.05, 7.165) (-0.647, 5.05, 7.415) (-2.165, 5.05, 6.25) and 4 more like them | Halfway along a cone, its side is 2.25 mm from the axis and that of the hollow 2.75 mm. The points lie in the middle between them and 0.3 mm beyond each. |
| gap: joint | 0.25 to 0.45 mm between left and right | The slanted sides of the cones are 0.35 mm apart. Below 0.25 mm most printers fuse them, and above 0.45 mm the hinge is loose. |
| free: folding | at least 0.25 mm between left and right all the way | The joint is round, so its room stays the same through the whole turn. |
| sunk: folding after the right plate has dropped | after right has sunk onto left along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | A loose piece lies on the next one, so gravity closes the gaps between them. It must not have to climb while the parts move. 0.05 mm covers flat pieces. |
| blocked: stays together | left and right stop each other: 1.5 mm along x, 1.5 mm against x, 1.5 mm up, 1.5 mm down, 1.5 mm along y, 1.5 mm against y | The cones have 0.5 mm of room in every direction, so 1.5 mm must meet them. |
| overhang: part | at most 180 mm² of part hangs more than 50° from upright | The cones and their hollows lean 45°. Only the lowest 3.5 mm of the round barrels hang further, 0.8 mm above the bed at most, over 38 mm of barrel. That is 133 mm², and coarse flat pieces may each cover 16° of the round. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Duct from square to round

`duct-transition`

An air duct that connects a wide rectangular outlet to a round hose. It changes smoothly from one shape to the other and also shifts to the side.

- Walls 2 mm thick, measured level
- Rectangular end 80 x 40 mm outside with corners of 4 mm radius (76 x 36 mm inside with 2 mm), straight from z = 0 to 10
- Round end 50 mm across outside, its axis 20 mm further toward +x, straight from z = 80 to 100
- In between the outline changes evenly from one to the other

**Placement.** Rectangular end on z = 0 with its middle at x = y = 0 and its long side along x. Round end around x = 20, y = 0.

**What it does.** Leads air through without steps or narrow places, and prints standing up without support.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>17 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -40, -25, 0 to 45, 25, 100 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 35315 to 39823 mm³ | The straight ends are exact. In between, the wall is 2 mm thick, 70 mm tall and from 229 mm to 151 mm around, about 27,000 mm³ with its slant. 6% covers the ways to blend the two outlines and to measure the wall there. |
| section: rectangular end | part cut at z = 5: 449.2 to 458.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: round end | part cut at z = 90: 292.5 to 310.6 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2 mm thick. |
| section: halfway | part cut at z = 45: 338.8 to 431.2 mm², 1 outline, 1 hole, x from -22.5 to 42.5 within 3, y from -22.5 to 22.5 within 3 | Halfway, the outline is about 190 mm around, and the wall is 2 to 2.1 mm wide in a level cut. The outline lies in the middle between both ends, and 3 mm allows for different ways to blend them. |
| line: rectangular end along x | part from -45, 0, 5 to 45, 0, 5: 2 material, 76 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rectangular end along y | part from 0, -25, 5 to 0, 25, 5: 2 material, 36 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: round end outside | part: round posts along z at (20, 0, 82) (20, 0, 98), with only material 24.85 mm and only air 25.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: round end inside | part: round holes along z at (20, 0, 82) (20, 0, 98) (20, 0, 99.8), with only air 22.85 mm and only material 23.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: rounded corners at the rectangular end | part: material at (38.125, 16.569, 5) (37.556, 17.556, 5) (36.569, 18.125, 5) (38.125, -16.569, 5) (37.556, -17.556, 5) (36.569, -18.125, 5) (-38.125, 16.569, 5) (-37.556, 17.556, 5) (-36.569, 18.125, 5) (-38.125, -16.569, 5) (-37.556, -17.556, 5) (-36.569, -18.125, 5) and 12 more like them, air at (37.739, 16.466, 5) (37.273, 17.273, 5) (36.466, 17.739, 5) (37.739, -16.466, 5) (37.273, -17.273, 5) (36.466, -17.739, 5) (-37.739, 16.466, 5) (-37.273, 17.273, 5) (-36.466, 17.739, 5) (-37.739, -16.466, 5) (-37.273, -17.273, 5) (-36.466, -17.739, 5) and 12 more like them | The points lie 0.2 mm on either side of the 2 mm rounding inside and the 4 mm rounding outside, more than flat pieces cost. |
| points: clear way for the air | part: air at (0, 0, 10) (2.857, 0, 20) (5.714, 0, 30) (8.571, 0, 40) (11.429, 0, 50) (14.286, 0, 60) (17.143, 0, 70) (20, 0, 80) | The points lie in the middle of the duct, at least 15 mm from its walls. |
| points: no bulges | part: air at (-39, 0, 45) (49, 0, 45) (10, 30, 45) (10, -30, 45) | The points lie at least 4 mm outside the outline halfway up. |
| thin: part | at most 2% of the surface of part has less than 1.5 mm behind it | The wall is 2 mm. 1.5 mm allows for a wall measured level instead of straight through, and 2% covers the rims. |
| overhang: part | at most 5 mm² of part hangs more than 50° from upright | The steepest side leans by about 30°. 5 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### T-shaped grip for screwdriver bits

`t-grip`

A T-shaped handle that lies well in the fist. The crossbar swells a little in the middle and has round ends, and the stem grows out of it in a soft curve instead of a corner. Bits with a 1/4 inch hexagon go into the stem.

- Crossbar 90 mm long. It is 26 mm across in the middle and narrows along a flat arc to 20 mm at 35 mm from the middle. Each end is half a ball with a 10 mm radius
- Stem 18 mm across, its end 50 mm below the axis of the crossbar
- Blend with an 8 mm radius all around where the stem meets the crossbar
- Bit hole with six sides, 6.5 mm between flat sides, 15 mm deep with a flat end

**Placement.** Crossbar along x with its middle at the origin, stem along -z with its end at z = -50. Two flat sides of the bit hole face +x and -x.

**What it does.** Turns a screw hard without an edge that hurts the hand.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, with supports under both arms.

<details><summary>20 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -13, -50 to 45, 13, 13 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 44658 to 47420 mm³ | The crossbar and the stem are worked out exactly, and the blend adds 600 to 1,200 mm³. 3% allows for ways to run the blend out on the curved bar. |
| line: middle of the crossbar | part from 0, -20, 0 to 0, 20, 0: 26 material, after 7 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: crossbar near its ends | part from 35, -20, 0 to 35, 20, 0: 20 material, after 10 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length | part from -50, 0, 0 to 50, 0, 0: 90 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: stem | part from -20, 0, -33 to 20, 0, -33: 18 material, after 11 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| posts: stem in place | part: round posts along z at (0, 0, -30) (0, 0, -49), with only material 8.85 mm and only air 9.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: height of the crossbar at x = -35 | part from -35, 0, -20 to -35, 0, 20: 20 material, after 10 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: height of the crossbar at x = -20 | part from -20, 0, -20 to -20, 0, 20: 24.05 material, after 7.975 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: height of the crossbar at x = 20 | part from 20, 0, -20 to 20, 0, 20: 24.05 material, after 7.975 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: height of the crossbar at x = 35 | part from 35, 0, -20 to 35, 0, 20: 20 material, after 10 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| section: stem with bit hole | part cut at z = -45: 215.7 to 220.1 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: depth of the bit hole | part from 0, 0, -52 to 0, 0, 20: 48 material, after 17 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: between the flat sides | part from -12, 0, -45 to 12, 0, -45: 5.75 material, 6.5 air, 5.75 material, after 3 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| holes: bit hole | part: round holes along z at (0, 0, -49.8) (0, 0, -49) (0, 0, -36), with only air 3.1 mm and only material 3.95 mm from the middle | A circle just inside the flat sides has to be open. A circle outside the corners, which lie 3.75 mm from the axis, has to be solid. |
| points: soft curve at the stem | part: material at (10.4, 0, -14.2) (-10.4, 0, -14.2), air at (13, 0, -16.8) (-13, 0, -16.8) (18, 0, -14) | In the corner between bar and stem, the 8 mm blend fills 3.3 mm along the diagonal. The points lie 2 mm and 5.6 mm along it, so a blend of 5 to 12 mm passes. |
| sharp: part | at most 205 mm of edges on part that bend by more than 45° | Only the end of the stem and the bit hole have edges: 57 mm around the stem, 23 mm around the hole, 90 mm along its six corners and 23 mm at its flat end. That is 193 mm. Everything the hand touches bends by less than 45° at any edge. |
| starts: part | only these layers of part start in the air: 1 patch, 14.9 to 15.1 mm above the bed and at most 7.7 mm long, 6 patches, 36.9 to 40.4 mm above the bed and at most 32 mm long, 6 edges, 36.9 to 40.4 mm above the bed and at most 32 mm long | The end of the bit hole is a bridge 7.5 mm long. The undersides of both arms rest on supports, and coarse flat pieces may meet there in edges. |

</details>

### Corner brace with soft edges

`rounded-corner`

A strong corner piece for a box: three square plates that meet at right angles. The inside corners are filled with a wide rounding, also where all three meet, and every outside edge is rounded so that nobody gets scratched.

- Three plates 60 x 60 mm, 8 mm thick, sharing one corner
- Inside edges with an 8 mm radius, meeting in a ball-shaped corner with the same radius
- All other edges with a 2 mm radius, except around the holes
- One screw hole 5 mm across straight through each plate, 38 mm from both of the other plates' outer faces

**Placement.** Shared outer corner at the origin, plates along the planes x = 0, y = 0 and z = 0, everything toward +x, +y and +z.

**What it does.** Spreads the load at the corner and has no sharp edge outside of the screw holes.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

<details><summary>13 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 3 ways through part | A count has no tolerance. |
| bounds: part | part from 0, 0, 0 to 60, 60, 60 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 75484 to 77009 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| line: thickness of plate z | part from 48, 25, -5 to 48, 25, 65: 8 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw hole in plate z | part: round holes along z at (38, 38, 0.2) (38, 38, 1) (38, 38, 7) (38, 38, 7.8), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: thickness of plate x | part from -5, 48, 25 to 65, 48, 25: 8 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw hole in plate x | part: round holes along x at (0.2, 38, 38) (1, 38, 38) (7, 38, 38) (7.8, 38, 38), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: thickness of plate y | part from 25, -5, 48 to 25, 65, 48: 8 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw hole in plate y | part: round holes along y at (38, 0.2, 38) (38, 1, 38) (38, 7, 38) (38, 7.8, 38), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: roundings inside | part: material at (10, 10, 40) (10, 40, 10) (40, 10, 10) (10.8, 10.8, 10.8), air at (11, 11, 40) (11, 40, 11) (40, 11, 11) (12, 12, 12) | The surface of the rounding lies at 10.34 in a plain edge and at 11.38 where three meet. The points are at least 0.5 mm away from it. |
| points: roundings outside | part: material at (30, 0.8, 0.8) (59.2, 0.8, 30) (59.2, 30, 0.8) (59.2, 40, 7.2) (59.2, 7.2, 40) (59.2, 59.2, 4) (0.8, 30, 0.8) (30, 59.2, 0.8) (0.8, 59.2, 30) (7.2, 59.2, 40) (40, 59.2, 7.2) (4, 59.2, 59.2) and 7 more like them, air at (30, 0.45, 0.45) (59.55, 0.45, 30) (59.55, 30, 0.45) (59.55, 40, 7.55) (59.55, 7.55, 40) (59.55, 59.55, 4) (0.45, 30, 0.45) (30, 59.55, 0.45) (0.45, 59.55, 30) (7.55, 59.55, 40) (40, 59.55, 7.55) (4, 59.55, 59.55) and 7 more like them | In each plain edge, the surface of the rounding lies 0.59 mm from both faces. The points lie at 0.45 and 0.8 mm, so a radius of 1.6 to 2.7 mm passes. Where three edges meet, the surface lies at 0.85 mm. |
| sharp: part | at most 105 mm of edges on part that bend by more than 45° | Only the six rims of the screw holes may be sharp, 94 mm together. Everything else bends by less than 45° at any edge. |

</details>

### Light panel with a lattice core

`lattice-panel`

A stiff and light panel: two thin skins held apart by a lattice of slanted round struts, open at the sides.

- 48 x 48 mm, 20 mm thick, both skins 2 mm
- Between the skins, 4 x 4 cells of 12 x 12 mm that are 16 mm tall
- Each cell has four struts 2.4 mm across that run from its bottom corners through its middle to the opposite top corners
- Struts are trimmed flush at the sides of the panel

**Placement.** One corner at the origin, panel toward +x and +y, underside at z = 0. The middle lines of the struts start at z = 2 and end at z = 18.

**What it does.** Weighs less than half of a solid panel and prints without support inside.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>18 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 111 ways through part | Each of the 16 crossings joins the two skins through 8 half struts. 128 half struts between 18 places leave 128 - 18 + 1 = 111 ways through. |
| bounds: part | part from 0, 0, 0 to 48, 48, 20 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 14630 to 15076 mm³ | 1.5% covers curves cut into flat pieces, which matter on struts this thin. One strut is 1%, but a missing one changes the count of the ways through. |
| section: skin | part cut at z = 1: 2281 to 2327 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: struts below the crossings | part cut at z = 6: 409.4 to 434.7 mm², 64 outlines, 0 holes | 3% covers curves cut into flat pieces on struts 2.4 mm across. |
| section: struts above the crossings | part cut at z = 14: 409.4 to 434.7 mm², 64 outlines, 0 holes | 3% covers curves cut into flat pieces on struts 2.4 mm across. |
| section: crossings | part cut at z = 10: 125.1 to 135.5 mm², 16 outlines, 0 holes | 4% covers curves cut into flat pieces and small balls or roundings in the crossings. |
| posts: struts toward +x +y | part: round posts along (6, 6, 8) at (3, 3, 6) (9, 9, 14) (3, 15, 6) (9, 21, 14) (3, 27, 6) (9, 33, 14) (3, 39, 6) (9, 45, 14) (15, 3, 6) (21, 9, 14) (15, 15, 6) (21, 21, 14) and 20 more like them, with only material 1.05 mm and only air 1.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: struts toward -x +y | part: round posts along (-6, 6, 8) at (9, 3, 6) (3, 9, 14) (9, 15, 6) (3, 21, 14) (9, 27, 6) (3, 33, 14) (9, 39, 6) (3, 45, 14) (21, 3, 6) (15, 9, 14) (21, 15, 6) (15, 21, 14) and 20 more like them, with only material 1.05 mm and only air 1.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: struts toward +x -y | part: round posts along (6, -6, 8) at (3, 9, 6) (9, 3, 14) (3, 21, 6) (9, 15, 14) (3, 33, 6) (9, 27, 14) (3, 45, 6) (9, 39, 14) (15, 9, 6) (21, 3, 14) (15, 21, 6) (21, 15, 14) and 20 more like them, with only material 1.05 mm and only air 1.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: struts toward -x -y | part: round posts along (-6, -6, 8) at (9, 9, 6) (3, 3, 14) (9, 21, 6) (3, 15, 14) (9, 33, 6) (3, 27, 14) (9, 45, 6) (3, 39, 14) (21, 9, 6) (15, 3, 14) (21, 21, 6) (15, 15, 14) and 20 more like them, with only material 1.05 mm and only air 1.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: skins at 6, 12 | part from 6, 12, -5 to 6, 12, 25: 2 material, 16 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: skins at 24, 18 | part from 24, 18, -5 to 24, 18, 25: 2 material, 16 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: skins at 42, 36 | part from 42, 36, -5 to 42, 36, 25: 2 material, 16 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: struts and gaps | part: material at (6, 6, 10) (42, 42, 10) (9, 9, 14) (27, 33, 6), air at (12, 12, 10) (6, 12, 6) (24, 18, 14) (30, 24, 10) | The points lie on middle lines of struts, or at least 2 mm from the next strut. |
| overhang: part | at most 2300 mm² of part hangs more than 50° from upright | The struts lean 47° from upright. The upper skin starts as bridges of at most 12 mm from strut to strut, 2,304 mm² less the struts. |
| starts: part | only these layers of part start in the air: 1 patch, 17.9 to 18.1 mm above the bed and at most 68 mm long | The upper skin starts all at once, as bridges of at most 12 mm from strut to strut. |

</details>

### Long wrist rest in two halves

`split-wrist-rest`

A wrist rest as long as my keyboard. It does not fit on the printer, so it comes in two halves that push together from above and then hold like a puzzle.

- 440 x 70 x 18 mm when joined, split in the middle
- Upper long edge at the front (y = -35) rounded with an 8 mm radius, at the back with 3 mm
- The left half has two keys as tall as the whole part. Each reaches 14 mm out of the face and widens evenly from 12 mm to 18 mm. Their middles are 18 mm in front of and behind the middle of the part
- The right half has matching pockets, 0.15 mm larger all around, and its face is 0.15 mm away from the face of the left half

**Placement.** Both halves joined: long side along x, middle at y = 0, underside at z = 0. The face of the left half is at x = 0 and the face of the right half at x = 0.15. The outer ends are at x = -220 and 220.

**What it does.** Each half fits on a 256 mm bed. Joined, the halves cannot be pulled apart or shifted, only lifted out.

**Deliver.** A folder with `left.stl`, `right.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `left` and `right` print as placed, without supports.

<details><summary>30 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: left | 1 separate body in left | A count has no tolerance. |
| bodies: right | 1 separate body in right | A count has no tolerance. |
| tunnels: left | 0 ways through left | A count has no tolerance. |
| tunnels: right | 0 ways through right | A count has no tolerance. |
| bounds: left | left from -220, -35, 0 to 14, 35, 18 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: right | right from 0.15, -35, 0 to 220, 35, 18 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: left | left of 280470 to 282157 mm³ | 0.3% covers curves cut into flat pieces. The keys are 2.8%. |
| volume: right | right of 265022 to 266617 mm³ | 0.3% covers curves cut into flat pieces. The pockets are 2.8%. |
| section: left half | left cut at x = -100: 1241 to 1248 mm², 1 outline, 0 holes | 0.3% covers curves cut into flat pieces. The roundings are 1.2%. |
| section: right half | right cut at x = 100: 1241 to 1248 mm², 1 outline, 0 holes | 0.3% covers curves cut into flat pieces. The roundings are 1.2%. |
| line: keys at x = 1 | left from 1, -40, 5 to 1, 40, 5: 12.429 material, 23.571 air, 12.429 material, after 15.786 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: pockets at x = 1 | right from 1, -40, 5 to 1, 40, 5: 10.632 material, 12.735 air, 23.265 material, 12.735 air, 10.632 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: keys at x = 7 | left from 7, -40, 5 to 7, 40, 5: 15 material, 21 air, 15 material, after 14.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: pockets at x = 7 | right from 7, -40, 5 to 7, 40, 5: 9.347 material, 15.307 air, 20.693 material, 15.307 air, 9.347 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: keys at x = 13 | left from 13, -40, 5 to 13, 40, 5: 17.571 material, 18.429 air, 17.571 material, after 13.214 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: pockets at x = 13 | right from 13, -40, 5 to 13, 40, 5: 8.061 material, 17.878 air, 18.122 material, 17.878 air, 8.061 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: reach of the key at y = -18 | left from -230, -18, 5 to 230, -18, 5: 234 material, after 10 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of the pocket at y = -18 | right from -230, -18, 5 to 230, -18, 5: 205.8 material, after 244.2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: reach of the key at y = 18 | left from -230, 18, 5 to 230, 18, 5: 234 material, after 10 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of the pocket at y = 18 | right from -230, 18, 5 to 230, 18, 5: 205.8 material, after 244.2 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: joint | 0.1 to 0.18 mm between left and right | The drawn gap is 0.15 mm with flat faces only. Below 0.1 mm the halves do not go together, above 0.18 mm they are loose. |
| free: goes in from above | at least 0.1 mm between left and right all the way | All faces of the joint are upright, so the gap stays the same. |
| blocked: holds together | left and right stop each other: 1.5 mm apart, 1 mm together, 1 mm along y, 1 mm against y | The slanted sides of the keys lean 12°, so 0.15 mm of gap allows 0.72 mm of pull and 0.15 mm of any other shift. |
| points: rounded edges of the left half | left: material at (-40, -32.4, 15.4) (-200, -32.4, 15.4) (-40, 33.9, 16.9) (-200, 33.9, 16.9), air at (-40, -33, 16) (-200, -33, 16) (-40, 34.4, 17.4) (-200, 34.4, 17.4) | At 45°, the surface lies 2.34 mm from both faces in front and 0.88 mm at the back. The points lie at least 0.3 mm away from it. |
| points: rounded edges of the right half | right: material at (40, -32.4, 15.4) (200, -32.4, 15.4) (40, 33.9, 16.9) (200, 33.9, 16.9), air at (40, -33, 16) (200, -33, 16) (40, 34.4, 17.4) (200, 34.4, 17.4) | At 45°, the surface lies 2.34 mm from both faces in front and 0.88 mm at the back. The points lie at least 0.3 mm away from it. |
| overhang: left | at most 1 mm² of left hangs more than 50° from upright | Everything rises straight up or leans inward. 1 mm² covers slivers in the mesh. |
| overhang: right | at most 1 mm² of right hangs more than 50° from upright | Everything rises straight up or leans inward. 1 mm² covers slivers in the mesh. |
| bed: left | at least 15000 mm² of left on the bed | The whole underside lies flat, 15,400 mm² and more. |
| starts: left | no layer of left starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: right | no layer of right starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

## Level 5. Machines

### Planetary gearbox printed in one go

`planetary-gearbox`

A planetary gear set to play with and to use as a reducer: a sun gear, three planets and a ring with inner teeth, printed together in one piece of work. The teeth are arrow-shaped, so nothing falls out.

- Involute teeth, module 1.25, pressure angle 20°. Sun with 18 teeth, planets with 15, ring with 48
- 12 mm thick. From each face to the middle, the teeth of the sun turn evenly by 10°, and those of the planets and ring by as much as they need to match
- Tooth tips 1.25 mm above the pitch circle, roots 1.5625 mm below it, the other way around in the ring. Each tooth 0.25 mm thinner than half the pitch
- Ring 74 mm across outside. Planets evenly spaced on a circle with a 20.625 mm radius, with a hole 5 mm across
- Sun with a six-sided hole through it, 8 mm between flat sides

**Placement.** Axis along z through x = y = 0, underside at z = 0. One planet lies on the +x axis.

**What it does.** Turning the sun drives the planets around at 18/66 of its speed. All five parts come off the bed loose and stay together.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>36 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 5 separate bodies in part | A count has no tolerance. |
| tunnels: ring | 1 way through ring | A count has no tolerance. |
| tunnels: sun | 1 way through sun | A count has no tolerance. |
| tunnels: planet1 | 1 way through planet1 | A count has no tolerance. |
| tunnels: planet2 | 1 way through planet2 | A count has no tolerance. |
| tunnels: planet3 | 1 way through planet3 | A count has no tolerance. |
| bounds: part | part from -37, -37, 0 to 37, 37, 12 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: ring | ring of 16813 to 17499 mm³ | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| volume: sun | sun of 3747 to 3900 mm³ | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| volume: planet1 | planet1 of 2768 to 2910 mm³ | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| volume: planet2 | planet2 of 2768 to 2910 mm³ | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| volume: planet3 | planet3 of 2768 to 2910 mm³ | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| section: all gears | part cut at z = 3: 2409 to 2507 mm², 5 outlines, 5 holes | This covers curves cut into flat pieces and the rounding at the tooth roots, which the request leaves open. |
| teeth: sun | sun: 18 evenly spaced teeth, open between them at 9.94 mm, 9.978° wide at 10.85 mm, 8.727° wide at 11.25 mm, 3.487° wide at 12.35 mm from the middle, turned by 0, 4.167, 8.333, 0° at heights of 0.5, 3, 5.5, 11.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| teeth: planet1 | planet1: 15 evenly spaced teeth, open between them at 8.06 mm, 11.904° wide at 8.975 mm, 10.472° wide at 9.375 mm, 3.97° wide at 10.475 mm from the middle, turned by 0, 5, 10, 0° at heights of 0.5, 3, 5.5, 11.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| teeth: planet2 | planet2: 15 evenly spaced teeth, open between them at 8.06 mm, 11.904° wide at 8.975 mm, 10.472° wide at 9.375 mm, 3.97° wide at 10.475 mm from the middle, turned by 0, 5, 10, 0° at heights of 0.5, 3, 5.5, 11.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| teeth: planet3 | planet3: 15 evenly spaced teeth, open between them at 8.06 mm, 11.904° wide at 8.975 mm, 10.472° wide at 9.375 mm, 3.97° wide at 10.475 mm from the middle, turned by 0, 5, 10, 0° at heights of 0.5, 3, 5.5, 11.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| teeth: ring | ring: 48 evenly spaced teeth, open between them at 31.31 mm, 1.991° wide at 28.9 mm, 3.273° wide at 30 mm, 4.82° wide at 31 mm from the middle, turned by 0, 1.563, 3.125, 0° at heights of 0.5, 3, 5.5, 11.5, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| posts: ring outside | part: round posts along z at (0, 0, 1) (0, 0, 11), with only material 36.85 mm and only air 37.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: holes of the planets | part: round holes along z at (20.625, 0, 0.2) (20.625, 0, 2) (20.625, 0, 10) (20.625, 0, 11.8) (-10.312, 17.862, 0.2) (-10.312, 17.862, 2) (-10.312, 17.862, 10) (-10.312, 17.862, 11.8) (-10.313, -17.862, 0.2) (-10.313, -17.862, 2) (-10.313, -17.862, 10) (-10.313, -17.862, 11.8), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: hole of the sun | part: round holes along z at (0, 0, 0.2) (0, 0, 1) (0, 0, 11) (0, 0, 11.8), with only air 3.85 mm and only material 4.8 mm from the middle | The hole may point in any direction. A circle just inside its flat sides has to be open. A circle outside its corners, which lie 4.62 mm from the axis, has to be solid. |
| gap: sun to planet1 | 0.15 to 0.32 mm between sun and planet1 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet1 to ring | 0.15 to 0.32 mm between planet1 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: sun to planet2 | 0.15 to 0.32 mm between sun and planet2 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet2 to ring | 0.15 to 0.32 mm between planet2 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: sun to planet3 | 0.15 to 0.32 mm between sun and planet3 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet3 to ring | 0.15 to 0.32 mm between planet3 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| free: gears turn | at least 0.1 mm between sun and planet1, planet1 and ring, sun and planet2, planet2 and ring, sun and planet3, planet3 and ring all the way | The sun turns by two teeth. The mesh repeats after that. The room of 0.23 mm may shrink to 0.1 mm where flat pieces meet. |
| sunk: gears turn in a ring that is held up | after planet1 has sunk onto ring, planet2 has sunk onto ring, planet3 has sunk onto ring, sun has sunk onto planet1 or planet2 or planet3 along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | The planets drop by 0.6 mm until their slanted teeth lie in those of the ring, and the sun drops by 0.7 mm more. 0.05 mm covers flat pieces. Nothing proves yet that the gears also turn when the ring stands on its edge, where they drop sideways. |
| blocked: planet1 cannot fall out | planet1 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: planet2 cannot fall out | planet2 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: planet3 cannot fall out | planet3 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: sun cannot fall out | sun and planet1 stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: ring drives back | planet1 and ring stop each other: 4° alone | One tooth of the ring takes 7.5° and the play is 1°. |
| overhang: part | at most 5 mm² of part hangs more than 50° from upright | The teeth lean 18° from upright at most. 5 mm² covers slivers in the mesh. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Impeller with twisted blades

`twisted-impeller`

A fan wheel for a small blower: a round plate with a hub, and seven thin blades that stand on the plate and twist on their way up.

- Plate 70 mm across, 3 mm thick
- Hub 18 mm across, its top 23 mm above the bed, with a hole 5 mm across all the way through
- Seven blades, 2 mm thick measured level, from the hub to 33 mm from the axis, their top 21 mm above the bed
- At every height, a blade is straight and points away from the axis. From the plate to its top it turns evenly by 35°, counterclockwise seen from above

**Placement.** Axis along z through x = y = 0, underside at z = 0. The foot of one blade, at z = 3, points along +x.

**What it does.** Runs without wobble, because the blades are all alike and evenly spaced.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>20 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -35, -35, 0 to 35, 35, 23 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 22013 to 22458 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: blades at 4 mm | part cut at z = 4: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| section: blades at 12 mm | part cut at z = 12: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| section: blades at 20 mm | part cut at z = 20: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| points: blades turn as they rise, 14 mm out | part: material at (14.016, -0.225, 4) (13.992, 0.475, 4) (13.968, 1.175, 4) (13.563, 3.542, 12) (13.352, 4.21, 12) (13.142, 4.877, 12) (12.116, 7.05, 20) (11.734, 7.636, 20) (11.352, 8.223, 20) (8.914, 10.818, 4) (8.352, 11.236, 4) (7.791, 11.653, 4) and 51 more like them, air at (14.036, -0.824, 4) (13.948, 1.774, 4) (13.743, 2.97, 12) (12.961, 5.45, 12) (12.443, 6.547, 20) (11.025, 8.726, 20) (9.396, 10.46, 4) (7.309, 12.011, 4) (6.247, 12.596, 12) (3.82, 13.531, 12) (2.64, 13.81, 20) (0.052, 14.06, 20) and 30 more like them | The sides of a blade lie 1 mm from its middle line. The points lie 0.3 mm on either side of them, more than flat pieces cost. This holds at three heights. |
| points: blades turn as they rise, 21 mm out | part: material at (21.012, 0.013, 4) (20.988, 0.713, 4) (20.964, 1.412, 4) (20.239, 5.647, 12) (20.028, 6.315, 12) (19.818, 6.982, 12) (17.983, 10.868, 20) (17.601, 11.454, 20) (17.219, 12.041, 20) (13.09, 16.436, 4) (12.529, 16.853, 4) (11.967, 17.271, 4) and 51 more like them, air at (21.032, -0.587, 4) (20.944, 2.012, 4) (20.419, 5.075, 12) (19.637, 7.555, 12) (18.31, 10.365, 20) (16.892, 12.544, 20) (13.572, 16.078, 4) (11.485, 17.629, 4) (8.763, 19.128, 12) (6.337, 20.063, 12) (3.313, 20.778, 20) (0.725, 21.028, 20) and 30 more like them | The sides of a blade lie 1 mm from its middle line. The points lie 0.3 mm on either side of them, more than flat pieces cost. This holds at three heights. |
| points: blades turn as they rise, 28 mm out | part: material at (28.008, 0.25, 4) (27.984, 0.95, 4) (27.96, 1.65, 4) (26.915, 7.752, 12) (26.704, 8.42, 12) (26.494, 9.087, 12) (23.85, 14.686, 20) (23.468, 15.273, 20) (23.086, 15.859, 20) (17.267, 22.053, 4) (16.705, 22.471, 4) (16.143, 22.889, 4) and 51 more like them, air at (28.028, -0.349, 4) (27.94, 2.249, 4) (27.095, 7.18, 12) (26.313, 9.66, 12) (24.177, 14.183, 20) (22.759, 16.362, 20) (17.748, 21.695, 4) (15.662, 23.247, 4) (11.28, 25.66, 12) (8.854, 26.595, 12) (3.985, 27.745, 20) (1.397, 27.995, 20) and 30 more like them | The sides of a blade lie 1 mm from its middle line. The points lie 0.3 mm on either side of them, more than flat pieces cost. This holds at three heights. |
| points: length of the blades | part: material at (32.681, 1.11, 4) (31.187, 9.833, 12) (27.407, 17.836, 20) (19.509, 26.243, 4) (11.757, 30.513, 12) (3.143, 32.549, 20) (-8.354, 31.615, 4) (-16.526, 28.217, 12) (-23.488, 22.751, 20) (-29.926, 13.18, 4) (-32.365, 4.672, 12) (-32.432, -4.178, 20) and 9 more like them, air at (33.281, 1.13, 4) (31.759, 10.014, 12) (27.91, 18.164, 20) (19.867, 26.724, 4) (11.972, 31.073, 12) (3.201, 33.146, 20) (-8.507, 32.195, 4) (-16.829, 28.734, 12) (-23.919, 23.169, 20) (-30.475, 13.422, 4) (-32.958, 4.758, 12) (-33.027, -4.255, 20) and 9 more like them | The points lie 0.3 mm on either side of the end of each blade. |
| points: height of the blades | part: material at (9.83, 6.883, 20.8) (24.575, 17.207, 20.8) (0.748, 11.977, 20.8) (1.869, 29.942, 20.8) (-8.898, 8.052, 20.8) (-22.244, 20.129, 20.8) (-11.843, -1.936, 20.8) (-29.607, -4.841, 20.8) (-5.87, -10.466, 20.8) (-14.675, -26.166, 20.8) (4.523, -11.115, 20.8) (11.308, -27.787, 20.8) and 2 more like them, air at (9.83, 6.883, 21.2) (24.575, 17.207, 21.2) (0.748, 11.977, 21.2) (1.869, 29.942, 21.2) (-8.898, 8.052, 21.2) (-22.244, 20.129, 21.2) (-11.843, -1.936, 21.2) (-29.607, -4.841, 21.2) (-5.87, -10.466, 21.2) (-14.675, -26.166, 21.2) (4.523, -11.115, 21.2) (11.308, -27.787, 21.2) and 2 more like them | The points lie 0.2 mm below and above the top. |
| posts: hub | part: a round post along z at (0, 0, 22), with only material 8.85 mm and only air 9.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bore | part: round holes along z at (0, 0, 0.2) (0, 0, 1) (0, 0, 22) (0, 0, 22.8), with only air 2.35 mm and only material 2.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: plate | part: a round post along z at (0, 0, 1.5), with only material 34.85 mm and only air 35.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: plate thickness | part from 34, 0, -5 to 34, 0, 30: 3 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| thin: part | at most 3% of the surface of part has less than 1.25 mm behind it | The blades are 2 mm thick measured level, and 1.34 mm straight through at the outer end, where they lean 48°. 3% covers their edges. |
| overhang: part | at most 30 mm² of part hangs more than 50° from upright | At its outer end a blade leans 48° from upright, and less further in. 30 mm² covers coarse flat pieces that lean more than the true surface. |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| bed: part | at least 3700 mm² of part on the bed | The plate lies flat, 3,829 mm². |

</details>

### Chain printed in one go

`printed-chain`

A piece of chain with seven links that hang in each other, straight off the printer.

- Links 32 mm long and 20 mm wide outside, 24 x 12 mm inside. Both ends are half circles, and the bar is square, 4 x 4 mm
- Links 22.5 mm apart from middle to middle, turned around the length of the chain by 45° to one side and 45° to the other in turn
- The lowest corner of each link cut flat, 7.5 mm below the middle of the chain, so that it stands on the bed

**Placement.** Chain along x, its middle line at y = 0 and z = 7.5, the fourth link in the middle at x = 0. The first link leans so that its upper side points toward +y.

**What it does.** Bends at every link and carries a load. No link can come off. The upper bar of each link hangs free between its round ends while it prints, as a short bridge.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>33 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 7 separate bodies in part | A count has no tolerance. |
| tunnels: link1 | 1 way through link1 | A link is a ring. |
| tunnels: link2 | 1 way through link2 | A link is a ring. |
| tunnels: link3 | 1 way through link3 | A link is a ring. |
| tunnels: link4 | 1 way through link4 | A link is a ring. |
| tunnels: link5 | 1 way through link5 | A link is a ring. |
| tunnels: link6 | 1 way through link6 | A link is a ring. |
| tunnels: link7 | 1 way through link7 | A link is a ring. |
| bounds: part | part from -83.5, -8.485, 0 to 83.5, 8.485, 15.985 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: link1 | link1 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link2 | link2 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link3 | link3 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link4 | link4 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link5 | link5 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link6 | link6 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| volume: link7 | link7 of 1154 to 1189 mm³ | 1.5% covers curves cut into flat pieces, in the round ends and where they are cut flat at the bed. |
| points: shape of the links | part: material at (-83.2, 0, 7.5) (-79.8, 0, 7.5) (-55.2, 0, 7.5) (-51.8, 0, 7.5) (-67.5, -6.859, 0.641) (-67.5, -4.455, 3.045) (-67.5, 4.455, 11.955) (-67.5, 6.859, 14.359) (-53.5, 1.202, 6.298) (-81.5, 1.202, 6.298) (-67.5, 6.859, 11.955) (-67.5, -4.455, 0.641) and 100 more like them, air at (-83.8, 0, 7.5) (-79.2, 0, 7.5) (-55.8, 0, 7.5) (-51.2, 0, 7.5) (-67.5, -7.283, 0.217) (-67.5, -4.031, 3.469) (-67.5, 4.031, 11.531) (-67.5, 7.283, 14.783) (-53.5, 1.626, 5.874) (-81.5, 1.626, 5.874) (-67.5, 7.283, 11.531) (-67.5, -4.031, 0.217) and 100 more like them | The points lie 0.3 mm on either side of each face, halfway along the sides and in the middle of the ends. This also shows to which side each link leans. |
| gap: link1 to link2 | 0.6 to 0.95 mm between link1 and link2 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| gap: link2 to link3 | 0.6 to 0.95 mm between link2 and link3 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| gap: link3 to link4 | 0.6 to 0.95 mm between link3 and link4 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| gap: link4 to link5 | 0.6 to 0.95 mm between link4 and link5 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| gap: link5 to link6 | 0.6 to 0.95 mm between link5 and link6 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| gap: link6 to link7 | 0.6 to 0.95 mm between link6 and link7 | The drawn links are 0.81 mm apart. Below 0.6 mm strands may fuse where they cross in the air. |
| blocked: link1 holds link2 | link1 and link2 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| blocked: link2 holds link3 | link2 and link3 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| blocked: link3 holds link4 | link3 and link4 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| blocked: link4 holds link5 | link4 and link5 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| blocked: link5 holds link6 | link5 and link6 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| blocked: link6 holds link7 | link6 and link7 stop each other: 8 mm along the chain, 24 mm sideways, 24 mm up | A linked ring meets its neighbor in every direction before it has moved by its own width. |
| free: links bend | at least 0.05 mm between link1 and link2, link2 and link3, link3 and link4, link4 and link5, link5 and link6, link6 and link7 all the way | The chain curls by 10° at every link, to one side and then to the other. 0.05 mm leaves room for flat pieces. |
| overhang: part | at most 20 mm² of part hangs more than 50° from upright | All sides of the links lean 45°. 20 mm² covers coarse flat pieces in the round ends. |
| starts: part | only these layers of part start in the air: 7 edges, 10.1 to 10.4 mm above the bed and at most 16 mm long | The upper bar of each link leans 45° on both sides, so it begins as a sharp edge 12 mm long. The round ends hold it on both sides, and it prints as a bridge. Where they begin, the edge goes on for another 1.5 mm that lean by less than 10°. |
| bed: part | at least 150 mm² of part on the bed | Each link stands on a strip 2 mm wide and at least 12 mm long, 165 mm² together. |

</details>

### Ball mount with a clamping ring

`ball-mount`

A mount for a small camera or lamp: a ball on a stem that tilts in any direction in a cup, and a ring that screws onto the cup and clamps the ball where I want it.

- Foot 50 mm across and 6 mm thick, with three screw holes 4.5 mm across, evenly spaced on a circle 40 mm across
- Cup on a post 27.6 mm across that ends at z = 30. The hollow in it is half a ball with a 10.2 mm radius
- Ball 20 mm across with its middle at z = 30, on a stem 8 mm across that ends at z = 60
- Right-hand thread on the post between z = 17 and 30: 3 mm rise per turn, 3 turns, 1.2 mm tall. The ridge has straight sides and is 2 mm wide at its foot and 0.6 mm at its crest. Each end may run out over the last sixth of a turn
- Ring 40 mm across, from z = 17 to 38. Inside, it is 30.6 mm across up to z = 31, with a matching ridge that points inward. It has the same shape and also 3 turns
- Above that, the inside of the ring follows the ball at a distance of 0.3 mm up to z = 36, and goes straight up from there

**Placement.** Axis along z through x = y = 0, foot on z = 0, stem upright, one screw hole on the +x axis. The thread may start at any angle.

**What it does.** With the ring loose the ball tilts by 20° to any side. Less than half a turn clamps it. The ring holds the ball, and the thread holds the ring.

**Deliver.** A folder with `base.stl`, `ball.stl`, `ring.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `ring` prints with -z up, without supports.

The request leaves the start of the thread open, so the checker first turns the ring to where it has the most room.

<details><summary>41 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: base | 1 separate body in base | A count has no tolerance. |
| bodies: ball | 1 separate body in ball | A count has no tolerance. |
| bodies: ring | 1 separate body in ring | A count has no tolerance. |
| tunnels: base | 3 ways through base | A count has no tolerance. |
| tunnels: ball | 0 ways through ball | A count has no tolerance. |
| tunnels: ring | 1 way through ring | A count has no tolerance. |
| bounds: base | base from -25, -25, 0 to 25, 25, 30 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: ball | ball from -10, -10, 20 to 10, 10, 60 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: ring | ring from -20, -20, 17 to 20, 20, 38 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: base | base of 23573 to 24535 mm³ | 2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly. |
| volume: ball | ball of 5105 to 5367 mm³ | 2.5% covers curves cut into flat pieces, which matter more on parts this small. |
| volume: ring | ring of 14351 to 14937 mm³ | 2% covers curves cut into flat pieces, and thread ends that stop short or run out slowly. |
| holes: screw holes | base: round holes along z at (20, 0, 0.2) (20, 0, 1) (20, 0, 5) (20, 0, 5.8) (-10, 17.321, 0.2) (-10, 17.321, 1) (-10, 17.321, 5) (-10, 17.321, 5.8) (-10, -17.321, 0.2) (-10, -17.321, 1) (-10, -17.321, 5) (-10, -17.321, 5.8), with only air 2.1 mm and only material 2.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: foot | base: a round post along z at (0, 0, 3), with only material 24.85 mm and only air 25.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: foot thickness | base from 23.5, 0, -5 to 23.5, 0, 40: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: bare post | base: round posts along z at (0, 0, 7) (0, 0, 15), with only material 13.65 mm and only air 13.95 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: post | base: round posts along z at (0, 0, 19.5) (0, 0, 23) (0, 0, 27), with only material 13.65 mm and only air 15.15 mm from the middle | The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest. |
| thread: base near its foot | base: a right-hand ridge that rises 3 mm per turn and is 1.72 mm wide at 14.04 mm from the middle, both within 0.2. It lies between z = 17 and 30, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: base halfway up | base: a right-hand ridge that rises 3 mm per turn and is 1.3 mm wide at 14.4 mm from the middle, both within 0.2. It lies between z = 17 and 30, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: base near its crest | base: a right-hand ridge that rises 3 mm per turn and is 0.88 mm wide at 14.76 mm from the middle, both within 0.2. It lies between z = 17 and 30, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: ring near its foot | ring: a right-hand ridge that rises 3 mm per turn and is 1.72 mm wide at 15.06 mm from the middle, both within 0.2. It lies between z = 17 and 31, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: ring halfway up | ring: a right-hand ridge that rises 3 mm per turn and is 1.3 mm wide at 14.7 mm from the middle, both within 0.2. It lies between z = 17 and 31, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: ring near its crest | ring: a right-hand ridge that rises 3 mm per turn and is 0.88 mm wide at 14.34 mm from the middle, both within 0.2. It lies between z = 17 and 31, and climbs at least 8 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| points: round cup | base: material at (10.242, 0, 28.194) (5.121, 8.87, 28.194) (-5.121, 8.87, 28.194) (-10.242, 0, 28.194) (-5.121, -8.87, 28.194) (5.121, -8.87, 28.194) (7.967, 0, 23.315) (3.983, 6.9, 23.315) (-3.983, 6.9, 23.315) (-7.967, 0, 23.315) (-3.983, -6.9, 23.315) (3.983, -6.9, 23.315) and 6 more like them, air at (9.848, 0, 28.264) (4.924, 8.529, 28.264) (-4.924, 8.529, 28.264) (-9.848, 0, 28.264) (-4.924, -8.529, 28.264) (4.924, -8.529, 28.264) (7.66, 0, 23.572) (3.83, 6.634, 23.572) (-3.83, 6.634, 23.572) (-7.66, 0, 23.572) (-3.83, -6.634, 23.572) (3.83, -6.634, 23.572) and 6 more like them | The points lie 0.2 mm on either side of the hollow, more than flat pieces cost. |
| points: round ball | ball: material at (9.651, 0, 28.298) (4.826, 8.358, 28.298) (-4.826, 8.358, 28.298) (-9.651, 0, 28.298) (-4.826, -8.358, 28.298) (4.826, -8.358, 28.298) (7.507, 0, 23.701) (3.754, 6.501, 23.701) (-3.754, 6.501, 23.701) (-7.507, 0, 23.701) (-3.754, -6.501, 23.701) (3.754, -6.501, 23.701) and 18 more like them, air at (10.045, 0, 28.229) (5.023, 8.699, 28.229) (-5.023, 8.699, 28.229) (-10.045, 0, 28.229) (-5.023, -8.699, 28.229) (5.023, -8.699, 28.229) (7.814, 0, 23.444) (3.907, 6.767, 23.444) (-3.907, 6.767, 23.444) (-7.814, 0, 23.444) (-3.907, -6.767, 23.444) (3.907, -6.767, 23.444) and 18 more like them | The points lie 0.2 mm on either side of the ball, more than flat pieces cost. |
| posts: stem | ball: round posts along z at (0, 0, 42) (0, 0, 59), with only material 3.85 mm and only air 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: ring outside | ring: round posts along z at (0, 0, 18) (0, 0, 37), with only material 19.85 mm and only air 20.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: ring inside | ring: round holes along z at (0, 0, 17.5) (0, 0, 24) (0, 0, 30.5), with only air 13.95 mm and only material 15.45 mm from the middle | The thread may start at any angle, so one circle lies just under the ridge and the other just beyond its crest. |
| holes: opening of the ring | ring: round holes along z at (0, 0, 37) (0, 0, 37.8), with only air 8.222 mm and only material 8.522 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: ring follows the ball | ring: material at (10.142, 0, 32.718) (5.071, 8.783, 32.718) (-5.071, 8.783, 32.718) (-10.142, 0, 32.718) (-5.071, -8.783, 32.718) (5.071, -8.783, 32.718) (9.093, 0, 35.25) (4.547, 7.875, 35.25) (-4.547, 7.875, 35.25) (-9.093, 0, 35.25) (-4.547, -7.875, 35.25) (4.547, -7.875, 35.25) and 1 more like them, air at (9.756, 0, 32.614) (4.878, 8.449, 32.614) (-4.878, 8.449, 32.614) (-9.756, 0, 32.614) (-4.878, -8.449, 32.614) (4.878, -8.449, 32.614) (8.747, 0, 35.05) (4.373, 7.575, 35.05) (-4.373, 7.575, 35.05) (-8.747, 0, 35.05) (-4.373, -7.575, 35.05) (4.373, -7.575, 35.05) | The points lie 0.2 mm on either side of the surface. |
| gap: ball in cup | 0.12 to 0.26 mm between base and ball | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: ball in ring | 0.2 to 0.36 mm between ring and ball | The drawn gap is 0.3 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: thread | 0.18 to 0.36 mm between base and ring | The drawn sizes leave 0.3 mm. Less than 0.18 mm binds on most printers. |
| free: ball tilts | at least 0.09 mm between base and ball, ring and ball all the way | A round ball keeps its 0.2 mm of room at any tilt, less 0.05 mm for flat pieces on each part and 0.01 mm for rounding. The stem moves once around the opening while it tilts to 20° and back. |
| free: ring unscrews | at least 0.15 mm between base and ring, ball and ring all the way | The drawn 0.3 mm less 0.05 mm for flat pieces on each part and 0.05 mm for a thread that is not quite even, over five turns. After that the ring is off. |
| blocked: ring holds the ball | ring and ball stop each other: 2 mm up, 2 mm along x, 2 mm against x, 2 mm along y, 2 mm against y | The ring closes to 16.7 mm above the 20 mm ball, with 0.3 mm of room. |
| blocked: thread holds the ring | base and ring stop each other: 2 mm up | The ridges have 0.75 mm of play along the axis. |
| sunk: ball tilts under the ring | after ball has sunk onto base, ring has sunk onto base or ball along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | A loose piece lies on the next one, so gravity closes the gaps between them. It must not have to climb while the parts move. 0.05 mm covers flat pieces. |
| blocked: ring clamps the ball | ring and ball stop each other: half a turn to the right | Half a turn lowers the ring by 1.5 mm. The thread lets it slip back up by 0.5 mm at most, and the ball drops by 0.2 mm into its cup. That leaves 1 mm, and 0.7 mm is enough to press on the ball. |
| overhang: ring | at most 420 mm² of ring hangs more than 50° from upright | Upside down, the hollow of the ring opens upward. Only the lower side of its ridge hangs over, 1.4 mm wide over 280 mm of thread. |
| starts: ring | no layer of ring starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Manifold with crossing channels

`crossing-manifold`

A block that carries two separate flows of water past each other. One comes in at the left and splits into two outlets at the right. The other runs from front to back and arches over the first.

- Block 80 x 60 x 30 mm
- All channels round, 10 mm across
- First flow: enters in the middle of the left face at z = 10, runs straight to the middle of the block and splits there. From there to the right face, each branch swings to the side in an S made of two equal arcs, without a straight piece. It leaves the face square to it, at z = 10 and 16 mm from the middle
- Second flow: enters the front face at x = -12, z = 10, rises in an S made of two equal arcs and is highest above the first flow, at y = 0 and z = 22.5. From there it comes down the same way to the back face, without a level piece on top

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0. Left is -x, front is -y.

**What it does.** The flows never mix: at least 2.5 mm of material stays between them. No channel has a corner.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>28 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 3 ways through part | The branched channel has three openings and counts two ways, the other one has two openings and counts one. If they met inside, there would be four. |
| bounds: part | part from -40, -30, 0 to 40, 30, 30 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 128247 to 130838 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: left face | part cut at x = -39.5: 1704 to 1739 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: right face | part cut at x = 39.5: 1626 to 1659 mm², 1 outline, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: front face | part cut at y = -29.5: 2298 to 2345 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: back face | part cut at y = 29.5: 2298 to 2345 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: both flows where they cross | part from -12, 0, -5 to -12, 0, 35: 5 material, 10 air, 2.5 material, 10 air, 2.5 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: branches near the outlets | part from 38, -35, 10 to 38, 35, 10: 9.057 material, 10.024 air, 21.838 material, 10.024 air, 9.057 material, after 5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: S-shaped branches | part: material at (20, 0, 10) (20, 14.5, 10) (20, -14.5, 10), air at (-39, 0, 10) (-20, 0, 10) (0, 0, 10) (10, 1.779, 10) (10, -1.779, 10) (20, 8, 10) (20, -8, 10) (30, 14.221, 10) (30, -14.221, 10) (39, 15.983, 10) (39, -15.983, 10) | The points lie on the middle lines of the channels, or at least 1 mm beside the channels. |
| points: arched channel | part: material at (-12, -15, 24) (-12, 15, 24) (-12, 15, 9), air at (-12, 0, 22.5) (-12, 0, 22.5) (-12, 5, 21.9) (-12, -5, 21.9) (-12, 10, 19.983) (-12, -10, 19.983) (-12, 15, 16.25) (-12, -15, 16.25) (-12, 20, 12.517) (-12, -20, 12.517) (-12, 25, 10.6) (-12, -25, 10.6) and 2 more like them | The points lie on the middle line of the channel, or at least 1 mm beside the channel. |
| holes: inlet | part: round holes along x at (-39.8, 0, 10) (-39, 0, 10) (-20, 0, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: outlets | part: round holes along x at (39.9, 16, 10) (39.9, -16, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: arch at the faces | part: round holes along y at (-12, -29.9, 10) (-12, 29.9, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: top of the arch | part: a round hole along y at (-12, 0, 22.5), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: turning point of the branch toward +y | part: a round hole along (0.724, 0.69, 0) at (20, 8, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: turning point of the branch toward -y | part: a round hole along (0.724, -0.69, 0) at (20, -8, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: second arc of the branch toward +y | part: a round hole along (0.928, 0.371, 0) at (29.23, 13.926, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: second arc of the branch toward -y | part: a round hole along (0.928, -0.371, 0) at (29.23, -13.926, 10), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: arcs of the arch toward -y | part: round holes along (0, 0.923, 0.385) at (-12, -21.875, 11.625) (-12, -8.125, 20.875), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: arcs of the arch toward +y | part: round holes along (0, 0.923, -0.385) at (-12, 21.875, 11.625) (-12, 8.125, 20.875), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: turning point of the arch at y = -15 | part: a round hole along (0, 0.704, 0.71) at (-12, -15, 16.25), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: turning point of the arch at y = 15 | part: a round hole along (0, 0.704, -0.71) at (-12, 15, 16.25), with only air 4.85 mm and only material 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| wall: part | no wall of part is thinner than 2.4 mm, from -40, -30, 0 to 0, 30, 30 | The flows are 2.5 mm apart where they cross, and flat pieces may cost 0.05 mm on each side. The space ends before the branches part, since the wedge between them belongs to one flow. |
| thin: part | at most 0.4% of the surface of part has less than 2.2 mm behind it | The thinnest places are 2.5 mm above and below the arch. 0.4% covers the sharp wedge where the branches part. |
| overhang: part | at most 1700 mm² of part hangs more than 50° from upright | The ceilings of the lying round channels hang more than 50° from upright over 7 mm of their 31 mm around. That is 190 mm of channel and prints as a small arch. |
| starts: part | only these layers of part start in the air: 1 edge, 14.2 to 14.7 mm above the bed and at most 6.5 mm long, 4 patches, 14.7 to 15.1 mm above the bed and at most 60 mm long, 1 patch, 27.2 to 27.6 mm above the bed and at most 12 mm long | The ceilings of round channels 10 mm across close with a bridge up to 3 mm wide, and coarse flat pieces make it wider. Where the branches part, the wall between them starts as an edge over the wider channel, held by the ceiling at both ends. |

</details>

### Crank that moves a slider

`crank-slider`

A small working model that turns a rotation into a back-and-forth movement: a base with rails, a crank wheel, a connecting rod and a slider that the rails hold down.

- Base plate 140 x 50 x 5 mm, with a post 8 mm across that ends at z = 10.6
- Crank wheel 40 mm across from z = 5.4 to 11.4, bore 8.4 mm, with a pin 6 mm across, 15 mm from the axis, that ends at z = 17.2
- Rod from z = 11.8 to 16.8, 12 mm wide with round ends, two holes 6.4 mm across and 50 mm apart
- Slider 24 mm long from z = 5.4 to 11.4. It is 20 mm wide up to z = 7.7, narrows at 45° to 16 mm at z = 9.7, and carries a pin 6 mm across in its middle that ends at z = 17.2
- Two rails 66 mm long that end at z = 10.6, one on each side of the middle. Their outsides are 28.6 mm apart. Inside, they are 20.6 mm apart up to z = 8, close in at 45° to 16.6 mm at z = 10, and go straight up from there

**Placement.** All parts where they belong in the finished model, with the crank pin and the slider as far toward +x as they go. Crank axis along z through x = y = 0. Base plate from x = -30 to 110 with y = 0 in its middle and its underside at z = 0. Rails from x = 24 to 90.

**What it does.** One turn of the crank moves the slider 30 mm back and forth. Nothing jams, not even when crank, rod and slider have dropped onto each other and the gaps between them have closed. The slider cannot lift off.

**Deliver.** A folder with `base.stl`, `crank.stl`, `rod.stl`, `slider.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `base` and `slider` print as placed, without supports.

<details><summary>60 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: base | 1 separate body in base | A count has no tolerance. |
| bodies: crank | 1 separate body in crank | A count has no tolerance. |
| bodies: rod | 1 separate body in rod | A count has no tolerance. |
| bodies: slider | 1 separate body in slider | A count has no tolerance. |
| tunnels: base | 0 ways through base | A count has no tolerance. |
| tunnels: crank | 1 way through crank | A count has no tolerance. |
| tunnels: rod | 2 ways through rod | A count has no tolerance. |
| tunnels: slider | 0 ways through slider | A count has no tolerance. |
| bounds: base | base from -30, -25, 0 to 110, 25, 10.6 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: crank | crank from -20, -20, 5.4 to 20, 20, 17.2 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: rod | rod from 9, -6, 11.8 to 71, 6, 16.8 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: slider | slider from 53, -10, 5.4 to 77, 10, 17.2 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: base | base of 38274 to 39047 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: crank | crank of 7298 to 7445 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: rod | rod of 3211 to 3276 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: slider | slider of 2757 to 2813 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: rails | base cut at x = 60: 298.2 to 304.2 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: slider | slider cut at x = 55: 108.1 to 110.3 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: between the rails at x = 30 | base from 30, -30, 6.5 to 30, 30, 6.5: 4 material, 20.6 air, 4 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lips of the rails at x = 30 | base from 30, -30, 10.3 to 30, 30, 10.3: 6 material, 16.6 air, 6 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: between the rails at x = 57 | base from 57, -30, 6.5 to 57, 30, 6.5: 4 material, 20.6 air, 4 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lips of the rails at x = 57 | base from 57, -30, 10.3 to 57, 30, 10.3: 6 material, 16.6 air, 6 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: between the rails at x = 85 | base from 85, -30, 6.5 to 85, 30, 6.5: 4 material, 20.6 air, 4 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lips of the rails at x = 85 | base from 85, -30, 10.3 to 85, 30, 10.3: 6 material, 16.6 air, 6 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slanted lips | base from 57, -30, 9 to 57, 30, 9: 5 material, 18.6 air, 5 material, after 15.7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: length of the rail at y = -13 | base from -40, -13, 8 to 120, -13, 8: 66 material, after 64 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the rail at y = -13 | base from 57, -13, -5 to 57, -13, 20: 10.6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: length of the rail at y = 13 | base from -40, 13, 8 to 120, 13, 8: 66 material, after 64 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the rail at y = 13 | base from 57, 13, -5 to 57, 13, 20: 10.6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: base plate | base from 0, 20, -5 to 0, 20, 20: 5 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: post | base: round posts along z at (0, 0, 5.5) (0, 0, 10.5), with only material 3.85 mm and only air 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: height of the post | base from 0, 0, -5 to 0, 0, 20: 10.6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: crank wheel | crank: a round post along z at (0, 0, 8), with only material 19.85 mm and only air 20.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bore of the crank | crank: round holes along z at (0, 0, 6) (0, 0, 11), with only air 4.05 mm and only material 4.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: crank pin | crank: round posts along z at (15, 0, 11.6) (15, 0, 17), with only material 2.85 mm and only air 3.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: thickness of the wheel | crank from -10, 0, 0 to -10, 0, 20: 6 material, after 5.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: holes of the rod | rod: round holes along z at (15, 0, 12) (15, 0, 16.5) (65, 0, 12) (65, 0, 16.5), with only air 3.05 mm and only material 3.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: width of the rod | rod from 40, -10, 14 to 40, 10, 14: 12 material, after 4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: round ends of the rod | rod: material at (10.899, 4.101, 14) (69.101, 4.101, 14) (9.2, 0, 14) (70.8, 0, 14) (10.899, -4.101, 14) (69.101, -4.101, 14), air at (10.616, 4.384, 14) (69.384, 4.384, 14) (8.8, 0, 14) (71.2, 0, 14) (10.616, -4.384, 14) (69.384, -4.384, 14) | The points lie 0.2 mm on either side of the ends, more than flat pieces cost. |
| line: foot of the slider at x = 55 | slider from 55, -15, 6.5 to 55, 15, 6.5: 20 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slanted sides of the slider at x = 55 | slider from 55, -15, 8.7 to 55, 15, 8.7: 18 material, after 6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: top of the slider at x = 55 | slider from 55, -15, 10.5 to 55, 15, 10.5: 16 material, after 7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: foot of the slider at x = 75 | slider from 75, -15, 6.5 to 75, 15, 6.5: 20 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slanted sides of the slider at x = 75 | slider from 75, -15, 8.7 to 75, 15, 8.7: 18 material, after 6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: top of the slider at x = 75 | slider from 75, -15, 10.5 to 75, 15, 10.5: 16 material, after 7 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the slider | slider from 57, 0, 0 to 57, 0, 20: 6 material, after 5.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: slider pin | slider: round posts along z at (65, 0, 11.6) (65, 0, 17), with only material 2.85 mm and only air 3.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| gap: slider in its rails | 0.25 to 0.32 mm between base and slider | The drawn gap is 0.3 mm between upright faces. All faces are flat, so there is little to allow for. |
| gap: crank on its post | 0.12 to 0.25 mm between base and crank | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: rod on the crank | 0.12 to 0.25 mm between crank and rod | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: rod on the slider | 0.12 to 0.25 mm between rod and slider | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| free: one turn of the crank | at least 0.1 mm between base and crank, base and rod, base and slider, crank and rod, rod and slider, crank and slider all the way | All drawn gaps are 0.2 mm or more. Flat pieces may cost 0.05 mm on each part. |
| sunk: one turn after everything has dropped | after crank has sunk onto base, slider has sunk onto base, rod has sunk onto crank or slider or base along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | Crank and slider drop by 0.4 mm onto the plate, and the rod by 0.8 mm onto them. Its underside then turns at z = 11, 0.4 mm above post and rails. 0.05 mm covers flat pieces. |
| blocked: rails hold the slider | base and slider stop each other: 1.5 mm up, 1 mm along y, 1 mm against y | The gaps are 0.3 mm sideways and 0.6 mm up. |
| blocked: crank moves the rod | crank and rod stop each other: 15° alone | 15° take the pin 3.9 mm away from the rod, which has 0.2 mm of room. |
| blocked: rod moves the slider | rod and slider stop each other: 1 mm along x | The pin has 0.2 mm of room in the rod. |
| overhang: base | at most 5 mm² of base hangs more than 50° from upright | The rails close in at 45°. 5 mm² covers slivers in the mesh. |
| overhang: slider | at most 5 mm² of slider hangs more than 50° from upright | Everything rises straight up or leans inward. 5 mm² covers slivers in the mesh. |
| starts: base | no layer of base starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: slider | no layer of slider starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

## Level 6. Surfaces that bend in two directions, changing outlines, springs, two materials and parts larger than the bed

### Ring with a scale on a bulging face

`scale-ring`

A ring for turning a dial by hand. Its outside bulges like a barrel, and a scale is cut into it: a mark every 10°, and a number at every third mark. Below the numbers, a band of upright grooves gives grip.

- 30 mm tall. The outside is 60 mm across at both ends and 66 mm halfway up, and follows one circular arc in between
- Bore 54 mm across, but only 50 mm from the underside up to z = 4
- 36 marks, each 0.8 mm wide, from z = 20 to 25. Those at the numbers already begin at z = 18
- The numbers 0, 30, 60 and so on up to 330, each centered below its mark, from z = 12 to 17
- Digits as on a pocket calculator, made of straight strokes 0.8 mm wide with square ends. Each digit is 3 mm wide and 5 mm tall outside, and there is 1 mm between two. A 1 is the two strokes at the right of its 3 mm, and a 7 has three strokes. A 6 has a bar at the top and a 9 one at the bottom
- Marks and digits are 0.6 mm deep everywhere, measured square to the bulging surface, and their sides go straight in
- 72 evenly spaced grooves for grip, from z = 3 to 9 on the surface. Each is a V with 90° between its sides and 0.8 mm deep, also measured square to the surface

**Placement.** Axis along z through x = y = 0, underside at z = 0. The mark and the number 0 are on the +x side, and so is the middle of one groove. Seen from above, the numbers grow counterclockwise. The digits stand upright, with their tops toward +z.

**What it does.** Every mark and digit is equally deep, so that the scale can be filled with paint.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints as placed, without supports.

<details><summary>16 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -33, -33, 0 to 33, 33, 30 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 28591 to 28878 mm³ | 0.5% covers curves cut into flat pieces. The digits are 1%, the marks 0.6% and the grooves 1.7%. |
| posts: bulge at z = 1.5 | part: a round post along z at (0, 0, 1.5), with only material 30.439 mm and only air 30.739 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: bulge at z = 10.5 | part: a round post along z at (0, 0, 10.5), with only material 32.59 mm and only air 32.89 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: bulge at z = 28.5 | part: a round post along z at (0, 0, 28.5), with only material 30.439 mm and only air 30.739 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: stop in the bore | part: round holes along z at (0, 0, 0.2) (0, 0, 2) (0, 0, 3.8), with only air 24.85 mm and only material 25.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: bore | part: round holes along z at (0, 0, 4.2) (0, 0, 15) (0, 0, 29.8), with only air 26.85 mm and only material 27.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: marks | part: material at (31.536, 0, 22.356) (31.973, 0.545, 22.442) (31.973, -0.545, 22.442) (32.607, 0, 17.679) (31.326, 0, 25.221) (31.057, 5.476, 22.356) (31.393, 6.089, 22.442) (31.582, 5.015, 22.442) (31.925, 5.629, 19.664) (30.85, 5.44, 25.221) (29.634, 10.786, 22.356) (29.858, 11.448, 22.442) and 168 more like them, air at (31.83, 0, 22.413) (31.977, 0.248, 22.442) (31.977, -0.248, 22.442) (32.561, 0, 18.275) (31.484, 0, 24.625) (31.347, 5.527, 22.413) (31.448, 5.797, 22.442) (31.534, 5.309, 22.442) (31.85, 5.616, 20.259) (31.006, 5.467, 24.625) (29.911, 10.887, 22.413) (29.964, 11.169, 22.442) and 168 more like them | The points lie 0.15 mm on either side of the floor and the sides of each mark, and 0.3 mm on either side of its ends. Flat pieces cost 0.05 mm. |
| points: digits | part: material at (32.218, 0, 16.569) (32.228, -1.075, 15.539) (32.228, 1.075, 15.539) (32.202, -1.075, 13.48) (32.202, 1.075, 13.48) (32.165, 0, 12.45) (32.697, 0, 14.504) (32.761, 0, 13.259) (32.793, 0, 15.746) (32.751, -1.739, 14.503) (32.751, 1.739, 14.503) (32.665, 0, 11.767) and 391 more like them, air at (32.518, 0, 16.582) (32.528, -1.085, 15.544) (32.528, 1.085, 15.544) (32.501, -1.085, 13.468) (32.501, 1.085, 13.468) (32.464, 0, 12.43) (29.095, 14.521, 16.582) (28.619, 15.498, 15.544) (29.12, 14.536, 14.506) (28.596, 15.485, 13.468) (29.049, 14.495, 12.43) (27.123, 17.936, 16.582) and 145 more like them | Each stroke that belongs to a digit is open 0.45 mm deep and closed at 0.75 mm, and each of the seven that does not is closed. The insides of the digits and the places around them are closed too. |
| points: sides of the strokes | part: material at (32.627, -1.634, 16.588) (32.627, 1.634, 16.588) (32.686, 0, 16.042) (32.641, 0, 17.133) (32.652, -1.634, 15.744) (32.688, -0.545, 15.744) (32.623, -1.09, 17.133) (32.688, 0.545, 15.744) (32.652, 1.634, 15.744) (32.623, 1.09, 17.133) (32.62, -1.634, 13.263) (32.656, -0.545, 13.263) and 523 more like them, air at (32.64, -1.337, 16.588) (32.64, 1.337, 16.588) (32.677, 0, 16.34) (32.656, 0, 16.836) (32.665, -1.337, 15.744) (32.682, -0.842, 15.744) (32.68, -1.09, 14.653) (32.638, -1.09, 16.836) (32.682, 0.842, 15.744) (32.665, 1.337, 15.744) (32.68, 1.09, 14.653) (32.638, 1.09, 16.836) and 616 more like them | The points lie 0.15 mm on either side of each long and each short side of the strokes, but where another stroke goes on. Flat pieces cost 0.05 mm. |
| points: grooves | part: material at (30.358, 0, 3.78) (30.784, 0.492, 3.647) (30.784, -0.492, 3.647) (31.093, 1.358, 3.544) (31.023, 0, 6.219) (31.457, 0.492, 6.115) (31.457, -0.492, 6.115) (31.771, 1.387, 6.035) (31.518, 0, 8.658) (31.958, 0.492, 8.583) (31.958, -0.492, 8.583) (32.276, 1.409, 8.525) and 996 more like them, air at (30.645, 0, 3.692) (31.147, 0.498, 3.535) (31.147, -0.498, 3.535) (31.315, 0, 6.15) (31.827, 0.498, 6.028) (31.827, -0.498, 6.028) (31.814, 0, 8.608) (32.332, 0.498, 8.52) (32.332, -0.498, 8.52) (30.528, 2.671, 3.692) (30.985, 3.211, 3.535) (31.072, 2.218, 3.535) and 636 more like them | The points lie 0.15 mm above and below the bottom of each groove and 0.13 mm or more on either side of its flanks, at three heights, and 0.4 mm beyond its ends. |
| line: stop | part from 26, 0, -5 to 26, 0, 40: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 165 mm² of part hangs more than 50° from upright | Only the upper ends of grooves, marks and strokes hang over, by 0.8 mm at most. Together they are 154 mm². |
| starts: part | no layer of part starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Mudguard in three pieces

`bike-fender`

A mudguard for a bicycle wheel, bent around the wheel and arched across it, and wider at the rear than at the front. It is too long for the printer, so it comes in three pieces that slide into each other and get glued. Two lugs in the middle hold the stays.

- It goes around the axle of the wheel from 42° to 138°. Angles count from +x toward +z, so 90° is straight above the axle
- Cut at any angle by a plane through the axle, the wall shows as part of a ring: 70° to each side of its outermost point, around a middle that is 330 mm from the axle. The outer radius of this ring grows evenly from 26 mm at 42° to 34 mm at 138°, and the wall is 2.4 mm thick
- The edges along both sides are cut toward the middle of that ring
- The front piece goes from 42° to 74°, the middle one from 74.05° to 106°, and the rear one from 106.05° to 138°. All cuts lie in planes through the axle
- At its rear end, the front piece goes on for another 2° with only the inner 1.1 mm of its wall, as a tongue. The middle piece has the same tongue at its rear end
- For the tongue, the middle and rear pieces have only the outer 1.1 mm of their wall over their first 2.05°
- Two lugs on the middle piece, one on each side: plates from y = 22 to 27 and from y = -27 to -22, 16 mm wide along x and centered on x = 0. Each has a flat top at z = 342 inside the mudguard and a round lower end with an 8 mm radius around a hole 4.2 mm across at z = 334

**Placement.** All three pieces as they sit on the bicycle: axle of the wheel along y through x = z = 0. The front, at 42°, is toward +x.

**What it does.** Each piece fits on a 256 mm bed, standing on one end. The tongues leave room for glue, and rain finds no straight way through the joints.

**Deliver.** A folder with `front.stl`, `middle.stl`, `rear.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `front` prints with -x+z up, without supports. `middle` prints with -x+z up, with supports under both lugs. `rear` prints with +x+z up, without supports.

<details><summary>34 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: front | 1 separate body in front | A count has no tolerance. |
| bodies: middle | 1 separate body in middle | A count has no tolerance. |
| bodies: rear | 1 separate body in rear | A count has no tolerance. |
| tunnels: front | 0 ways through front | A count has no tolerance. |
| tunnels: middle | 2 ways through middle | One hole in each lug. |
| tunnels: rear | 0 ways through rear | A count has no tolerance. |
| volume: front | front of 30545 to 31163 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: middle | middle of 34744 to 35446 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: rear | rear of 34910 to 35615 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| points: wall of the front piece | front: material at (251.8, -23.592, 229.2) (251.2, -21.765, 228.6) (257.6, -18.261, 234.4) (256.5, -16.847, 233.4) (262, -8.833, 238.4) (260.6, -8.149, 237.2) (263.2, 0, 239.5) (261.7, 0, 238.1) (262, 8.833, 238.4) (260.6, 8.149, 237.2) (257.6, 18.261, 234.4) (256.5, 16.847, 233.4) and 58 more like them, air at (252, -23.958, 229.3) (251.1, -21.4, 228.5) (257.8, -18.544, 234.6) (256.3, -16.564, 233.2) (262.3, -8.969, 238.7) (260.4, -8.012, 236.9) (263.5, 0, 239.7) (261.4, 0, 237.9) (262.3, 8.969, 238.7) (260.4, 8.012, 236.9) (257.8, 18.544, 234.6) (256.3, 16.564, 233.2) and 58 more like them | The points lie 0.2 mm on either side of the outside and the inside, more than flat pieces cost. |
| points: wall of the middle piece | middle: material at (79.76, -26.196, 332.2) (79.57, -24.369, 331.4) (81.77, -20.276, 340.6) (81.44, -18.862, 339.2) (83.327, -9.807, 347.1) (82.889, -9.123, 345.3) (83.731, 0, 348.8) (83.264, 0, 346.8) (83.327, 9.807, 347.1) (82.889, 9.123, 345.3) (81.77, 20.276, 340.6) (81.44, 18.862, 339.2) and 72 more like them, air at (79.798, -26.561, 332.4) (79.532, -24.003, 331.3) (81.836, -20.559, 340.9) (81.374, -18.579, 338.9) (83.415, -9.944, 347.4) (82.801, -8.987, 344.9) (83.824, 0, 349.2) (83.171, 0, 346.4) (83.415, 9.944, 347.4) (82.801, 8.987, 344.9) (81.836, 20.559, 340.9) (81.374, 18.579, 338.9) and 72 more like them | The points lie 0.2 mm on either side of the outside and the inside, more than flat pieces cost. |
| points: wall of the rear piece | rear: material at (-108.8, -28.632, 325) (-108.5, -26.805, 324.3) (-111.7, -22.162, 334) (-111.3, -20.748, 332.6) (-114.1, -10.719, 340.9) (-113.5, -10.035, 339.1) (-114.7, 0, 342.7) (-114, 0, 340.8) (-114.1, 10.719, 340.9) (-113.5, 10.035, 339.1) (-111.7, 22.162, 334) (-111.3, 20.748, 332.6) and 58 more like them, air at (-108.8, -28.997, 325.2) (-108.4, -26.44, 324.1) (-111.8, -22.445, 334.2) (-111.2, -20.465, 332.4) (-114.2, -10.856, 341.2) (-113.3, -9.899, 338.7) (-114.8, 0, 343) (-113.9, 0, 340.4) (-114.2, 10.856, 341.2) (-113.3, 9.899, 338.7) (-111.8, 22.445, 334.2) (-111.2, 20.465, 332.4) and 58 more like them | The points lie 0.2 mm on either side of the outside and the inside, more than flat pieces cost. |
| points: tongue of the front piece | front: material at (92.291, -24.841, 328.3) (92.214, -24.201, 328.1) (94.501, -19.227, 336.2) (94.367, -18.732, 335.7) (96.212, -9.3, 342.3) (96.034, -9.061, 341.7) (96.656, 0, 343.9) (96.467, 0, 343.2) (96.212, 9.3, 342.3) (96.034, 9.061, 341.7) (94.501, 19.227, 336.2) (94.367, 18.732, 335.7) and 16 more like them, air at (92.335, -25.206, 328.5) (92.17, -23.836, 327.9) (94.578, -19.51, 336.5) (94.291, -18.45, 335.4) (96.314, -9.437, 342.6) (95.933, -8.924, 341.3) (96.764, 0, 344.3) (96.359, 0, 342.8) (96.314, 9.437, 342.6) (95.933, 8.924, 341.3) (94.578, 19.51, 336.5) (94.291, 18.45, 335.4) and 23 more like them | The points lie 0.2 mm on either side of the tongue and 1 mm beyond its end. |
| points: tongue of the middle piece | middle: material at (-96.029, -27.277, 328.4) (-95.949, -26.637, 328.1) (-98.546, -21.113, 337) (-98.407, -20.618, 336.5) (-100.5, -10.212, 343.7) (-100.3, -9.973, 343) (-101, 0, 345.4) (-100.8, 0, 344.7) (-100.5, 10.212, 343.7) (-100.3, 9.973, 343) (-98.546, 21.113, 337) (-98.407, 20.618, 336.5) and 16 more like them, air at (-96.074, -27.642, 328.5) (-95.903, -26.272, 328) (-98.625, -21.396, 337.3) (-98.327, -20.335, 336.3) (-100.6, -10.349, 344) (-100.2, -9.836, 342.7) (-101.1, 0, 345.8) (-100.7, 0, 344.3) (-100.6, 10.349, 344) (-100.2, 9.836, 342.7) (-98.625, 21.396, 337.3) (-98.327, 20.335, 336.3) and 23 more like them | The points lie 0.2 mm on either side of the tongue and 1 mm beyond its end. |
| points: room for the tongue in the middle piece | middle: material at (92.434, -26.028, 328.8) (92.357, -25.389, 328.6) (94.75, -20.147, 337.1) (94.616, -19.652, 336.6) (96.543, -9.745, 343.5) (96.365, -9.505, 342.8) (97.008, 0, 345.1) (96.819, 0, 344.4) (96.543, 9.745, 343.5) (96.365, 9.505, 342.8) (94.75, 20.147, 337.1) (94.616, 19.652, 336.6) and 16 more like them, air at (92.478, -26.394, 329) (92.313, -25.024, 328.4) (94.826, -20.429, 337.4) (94.539, -19.369, 336.3) (96.645, -9.882, 343.8) (96.263, -9.369, 342.5) (97.116, 0, 345.5) (96.71, 0, 344.1) (96.645, 9.882, 343.8) (96.263, 9.369, 342.5) (94.826, 20.429, 337.4) (94.539, 19.369, 336.3) and 23 more like them | The points lie 0.2 mm on either side of the thin wall and 1 mm before its end. |
| points: room for the tongue in the rear piece | rear: material at (-96.177, -28.465, 328.9) (-96.097, -27.825, 328.6) (-98.804, -22.032, 337.9) (-98.665, -21.537, 337.4) (-100.8, -10.657, 344.8) (-100.7, -10.417, 344.2) (-101.4, 0, 346.6) (-101.2, 0, 346) (-100.8, 10.657, 344.8) (-100.7, 10.417, 344.2) (-98.804, 22.032, 337.9) (-98.665, 21.537, 337.4) and 16 more like them, air at (-96.223, -28.83, 329.1) (-96.051, -27.46, 328.5) (-98.883, -22.315, 338.2) (-98.585, -21.254, 337.1) (-100.9, -10.794, 345.2) (-100.5, -10.281, 343.8) (-101.5, 0, 347) (-101.1, 0, 345.6) (-100.9, 10.794, 345.2) (-100.5, 10.281, 343.8) (-98.883, 22.315, 338.2) (-98.585, 21.254, 337.1) and 23 more like them | The points lie 0.2 mm on either side of the thin wall and 1 mm before its end. |
| points: side edges of the front piece | front: material at (217.9, -23.838, 259.7) (217.9, 23.838, 259.7) (138.1, -25.086, 310.1) (138.1, 25.086, 310.1), air at (217.6, -24.021, 259.3) (217.6, 24.021, 259.3) (137.8, -25.278, 309.6) (137.8, 25.278, 309.6) | The points lie 0.3 mm on either side of the edges. |
| points: side edges of the middle piece | middle: material at (47.305, -26.334, 336.6) (47.305, 26.334, 336.6) (-59.114, -27.739, 335.3) (-59.114, 27.739, 335.3), air at (47.228, -26.536, 336) (47.228, 26.536, 336) (-59.013, -27.951, 334.7) (-59.013, 27.951, 334.7) | The points lie 0.3 mm on either side of the edges. |
| points: side edges of the rear piece | rear: material at (-138.6, -28.831, 311.4) (-138.6, 28.831, 311.4) (-219.4, -30.079, 261.5) (-219.4, 30.079, 261.5), air at (-138.4, -29.051, 310.8) (-138.4, 29.051, 310.8) (-219, -30.309, 261) (-219, 30.309, 261) | The points lie 0.3 mm on either side of the edges. |
| points: ends of the mudguard, front | front: material at (252.5, -22.66, 227.8) (258.1, -17.539, 232.8) (262.4, -8.484, 236.6) (263.5, 0, 237.6) (262.4, 8.484, 236.6) (258.1, 17.539, 232.8) (252.5, 22.66, 227.8), air at (252.9, -22.652, 227.3) (258.5, -17.533, 232.3) (262.8, -8.481, 236.2) (263.9, 0, 237.2) (262.8, 8.481, 236.2) (258.5, 17.533, 232.3) (252.9, 22.652, 227.3) | The points lie 0.3 mm on either side of the end. |
| points: ends of the mudguard, rear | rear: material at (-255, -29.96, 230) (-262.3, -23.19, 236.6) (-267.9, -11.217, 241.7) (-269.4, 0, 243) (-267.9, 11.217, 241.7) (-262.3, 23.19, 236.6) (-255, 29.96, 230), air at (-255.4, -29.968, 229.5) (-262.7, -23.196, 236.1) (-268.4, -11.22, 241.2) (-269.8, 0, 242.5) (-268.4, 11.22, 241.2) (-262.7, 23.196, 236.1) (-255.4, 29.968, 229.5) | The points lie 0.3 mm on either side of the end. |
| holes: holes for the stays | middle: round holes along y at (0, -26.5, 334) (0, -24.5, 334) (0, -22.5, 334) (0, 22.5, 334) (0, 24.5, 334) (0, 26.5, 334), with only air 1.95 mm and only material 2.25 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: thickness of the lug at y = -24.5 | middle from 0, -34.5, 329 to 0, -14.5, 329: 5 material, after 7.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the lug at y = 24.5 | middle from 0, 14.5, 329 to 0, 34.5, 329: 5 material, after 7.5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: lugs | middle: material at (7.7, -24.5, 336) (-7.7, -24.5, 336) (0, -24.5, 326.3) (5.4, -24.5, 328.6) (-5.4, -24.5, 328.6) (0, -22.4, 341.7) (7.7, 24.5, 336) (-7.7, 24.5, 336) (0, 24.5, 326.3) (5.4, 24.5, 328.6) (-5.4, 24.5, 328.6) (0, 22.4, 341.7), air at (8.3, -24.5, 336) (-8.3, -24.5, 336) (0, -24.5, 325.7) (5.9, -24.5, 328.1) (-5.9, -24.5, 328.1) (0, -22.4, 342.3) (8.3, 24.5, 336) (-8.3, 24.5, 336) (0, 24.5, 325.7) (5.9, 24.5, 328.1) (-5.9, 24.5, 328.1) (0, 22.4, 342.3) | The points lie 0.25 mm or more on either side of the outline. |
| gap: front to middle | 0.12 to 0.3 mm between front and middle | The drawn gap is 0.2 mm between tongue and wall and 0.3 mm at the ends. Flat pieces may cost 0.05 mm on each part, but both bend alike. |
| gap: middle to rear | 0.12 to 0.3 mm between middle and rear | The drawn gap is 0.2 mm between tongue and wall and 0.3 mm at the ends. Flat pieces may cost 0.05 mm on each part, but both bend alike. |
| free: pieces slide together | at least 0.06 mm between front and middle, middle and rear all the way | The tongues bend by 0.06 mm over their length and get wider by 0.17 mm, which takes some of the 0.2 mm. A straight pull still brings them out. |
| blocked: front piece is held sideways | front and middle stop each other: 1 mm along y, 1 mm against y | The tongue has 0.2 mm of room. |
| blocked: rear piece is held sideways | rear and middle stop each other: 1 mm along y, 1 mm against y | The tongue has 0.2 mm of room. |
| overhang: front | at most 1 mm² of front hangs more than 50° from upright | Standing on its end, the wall leans by at most 35°. 1 mm² covers slivers in the mesh. |
| overhang: rear | at most 1 mm² of rear hangs more than 50° from upright | Standing on its end, the wall leans by at most 35°. 1 mm² covers slivers in the mesh. |
| starts: front | no layer of front starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: rear | no layer of rear starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Elbow from a round thread to a flat nozzle

`hose-elbow`

A pipe elbow that turns the flow by 90°. It starts with a round neck that has a thread for a nut, and ends in a wide and flat oval with a flange. On the way around the bend, the channel changes evenly from round to oval, and its wall is equally thick everywhere.

- The middle line of the pipe comes up along z to the origin, bends toward +x around the line x = 45, z = 0 with a radius of 45 mm, and ends at x = 45, z = 45
- Cut square to the middle line, the channel is an ellipse at every angle of the bend. At the start it is a circle 24 mm across. At the end it is 44 mm wide along y and 14 mm high. Width and height both change evenly with the angle
- In each such cut, the wall is 2.4 mm thick all around, measured square to the edge of the channel
- Round neck below the bend, from z = -22 to 0: bore 24 mm, outside 28.8 mm across
- Collar around the neck, 36 mm across, from z = -3 to 0
- Right-hand thread on the neck: 3 mm rise per turn, 4 turns between z = -20 and -6, 1.2 mm tall. The ridge has straight sides and is 2 mm wide at the neck and 0.8 mm at its crest. Each end may run out over the last sixth of a turn
- Flange from x = 45 to 49. Its outline is the oval end of the channel, grown by 14 mm all around. The channel goes straight through it
- Groove for a seal in the face of the flange, 1.6 mm deep. It follows the oval of the channel, from 3 mm to 5.4 mm outside its edge
- Four screw holes 4.4 mm across through the flange, their middles 9.6 mm outside the edge of the channel: one at the middle of each long and each short side

**Placement.** Everything as the sizes say. The bend lies in the plane y = 0, the neck opens toward -z and the flange faces +x.

**What it does.** Water flows through without a step. The seal lies in its groove all around, and the wall is never thinner than 2.4 mm.

**Deliver.** One STL file, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** The part prints with -x up, with supports under the neck and the bend.

<details><summary>23 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 5 ways through part | The channel and four screw holes. |
| bounds: part | part from -18, -36, -22 to 49, 36, 66 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 28637 to 29509 mm³ | 1.5% covers curves cut into flat pieces on both sides of a thin wall, thread ends that run out slowly, and what the flange and the collar share with the bend. |
| points: wall of the bend | part: material at (0.062, 12.533, 2.355) (0.062, 14.533, 2.355) (-3.051, 12.106, 2.518) (-3.588, 14.032, 2.546) (-5.95, 10.852, 2.67) (-6.98, 12.566, 2.724) (-8.438, 8.859, 2.801) (-9.88, 10.244, 2.876) (-10.347, 6.264, 2.901) (-12.094, 7.233, 2.992) (-11.546, 3.242, 2.963) (-13.481, 3.74, 3.065) and 324 more like them, air at (0.062, 0, 2.355) (0.062, 12.133, 2.355) (-2.943, 11.72, 2.513) (-5.744, 10.51, 2.659) (-8.15, 8.583, 2.785) (-9.998, 6.07, 2.882) (-11.159, 3.142, 2.943) (-11.556, 0, 2.964) (-11.159, -3.142, 2.943) (-9.998, -6.07, 2.882) (-8.15, -8.583, 2.785) (-5.744, -10.51, 2.659) and 283 more like them | The points lie 0.2 mm on either side of the inside and the outside, in 24 places around the pipe at seven angles. Flat pieces cost 0.05 mm. |
| holes: bore of the neck | part: round holes along z at (0, 0, -21.8) (0, 0, -11) (0, 0, -0.5), with only air 11.85 mm and only material 12.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: neck | part: round posts along z at (0, 0, -21.5) (0, 0, -13) (0, 0, -4), with only material 14.25 mm and only air 15.75 mm from the middle | The ridge of the thread may start at any angle, so one circle lies just under it and the other just beyond its crest. |
| posts: collar | part: a round post along z at (0, 0, -1.5), with only material 17.85 mm and only air 18.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: collar at y = -16.5 | part from 0, -16.5, -25 to 0, -16.5, 5: 3 material, after 22 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: collar at y = 16.5 | part from 0, 16.5, -25 to 0, 16.5, 5: 3 material, after 22 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| thread: part near its foot | part: a right-hand ridge that rises 3 mm per turn and is 1.76 mm wide at 14.64 mm from the middle, both within 0.2. It lies between z = -20 and -6, and climbs at least 11 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: part halfway up | part: a right-hand ridge that rises 3 mm per turn and is 1.4 mm wide at 15 mm from the middle, both within 0.2. It lies between z = -20 and -6, and climbs at least 11 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: part near its crest | part: a right-hand ridge that rises 3 mm per turn and is 1.04 mm wide at 15.36 mm from the middle, both within 0.2. It lies between z = -20 and -6, and climbs at least 11 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| section: flange | part cut at x = 46: 1898 to 1936 mm², 1 outline, 5 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| points: outline of the flange | part: material at (47, 35.8, 45) (47, 31.806, 55.701) (47, 25.713, 60.586) (47, 19.741, 63.1) (47, 13.493, 64.635) (47, 6.866, 65.512) (47, 0, 65.8) (47, -6.866, 65.512) (47, -13.493, 64.635) (47, -19.741, 63.1) (47, -25.713, 60.586) (47, -31.806, 55.701) and 12 more like them, air at (47, 36.2, 45) (47, 32.112, 55.959) (47, 25.906, 60.936) (47, 19.862, 63.481) (47, 13.566, 65.028) (47, 6.9, 65.91) (47, 0, 66.2) (47, -6.9, 65.91) (47, -13.566, 65.028) (47, -19.862, 63.481) (47, -25.906, 60.936) (47, -32.112, 55.959) and 12 more like them | The points lie 0.2 mm on either side of the outline. |
| points: channel through the flange | part: material at (48.8, 22.2, 45) (48.8, 21.403, 46.941) (48.8, 19.149, 48.675) (48.8, 15.617, 50.14) (48.8, 11.036, 51.259) (48.8, 5.711, 51.961) (48.8, 0, 52.2) (48.8, -5.711, 51.961) (48.8, -11.036, 51.259) (48.8, -15.617, 50.14) (48.8, -19.149, 48.675) (48.8, -21.403, 46.941) and 12 more like them, air at (48.8, 21.8, 45) (48.8, 21.097, 46.683) (48.8, 18.956, 48.325) (48.8, 15.496, 49.759) (48.8, 10.964, 50.865) (48.8, 5.677, 51.562) (48.8, 0, 51.8) (48.8, -5.677, 51.562) (48.8, -10.964, 50.865) (48.8, -15.496, 49.759) (48.8, -18.956, 48.325) (48.8, -21.097, 46.683) and 12 more like them | The points lie 0.2 mm on either side of the edge of the channel. |
| points: groove for the seal | part: material at (48.2, 24.8, 45) (48.2, 27.6, 45) (47.25, 26.2, 45) (48.2, 23.392, 48.615) (48.2, 25.534, 50.419) (47.25, 24.463, 49.517) (48.2, 20.404, 50.952) (48.2, 21.755, 53.405) (47.25, 21.08, 52.178) (48.2, 16.405, 52.618) (48.2, 17.254, 55.286) (47.25, 16.83, 53.952) and 60 more like them, air at (48.2, 25.2, 45) (48.2, 27.2, 45) (47.55, 26.2, 45) (48.2, 23.698, 48.873) (48.2, 25.228, 50.161) (47.55, 24.463, 49.517) (48.2, 20.597, 51.303) (48.2, 21.562, 53.054) (47.55, 21.08, 52.178) (48.2, 16.527, 52.999) (48.2, 17.133, 54.905) (47.55, 16.83, 53.952) and 60 more like them | The points lie 0.2 mm on either side of its walls and 0.15 mm above and below its floor. |
| holes: screw holes | part: round holes along x at (45.2, 31.6, 45) (45.2, -31.6, 45) (45.2, 0, 61.6) (45.2, 0, 28.4) (48.8, 31.6, 45) (48.8, -31.6, 45) (48.8, 0, 61.6) (48.8, 0, 28.4), with only air 2.05 mm and only material 2.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: thickness of the flange beside the hole at 31.6, 45 | part from 40, 31.6, 48 to 55, 31.6, 48: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the flange beside the hole at -31.6, 45 | part from 40, -31.6, 48 to 55, -31.6, 48: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the flange beside the hole at 0, 61.6 | part from 40, 3, 61.6 to 55, 3, 61.6: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: thickness of the flange beside the hole at 0, 28.4 | part from 40, 3, 28.4 to 55, 3, 28.4: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| wall: part | no wall of part is thinner than 2.3 mm, from -40, -40, 0.2 to 44.8, 40, 80 | The wall is 2.4 mm. Flat pieces may cost 0.05 mm on each side. The space holds the bend alone. |

</details>

### Drive that moves in steps

`step-drive`

A counter to turn by hand. The crank turns evenly, but the wheel beside it moves by one sixth of a turn at a time and is held still in between. One to six dots on the wheel show through a window in the cover.

- Base plate 136 x 100 mm, 4 mm thick, corners with an 8 mm radius. The axes of crank and wheel are 50 mm apart. The post for the crank is 8 mm across and ends at z = 13.6, the one for the wheel is 8 mm across and ends at z = 13
- Four pillars 9 mm across from the plate up to z = 16, with screw holes 2.9 mm across and 10 mm deep from the top, with a flat end. Their middles are 7 mm from the edges beside them
- Wheel 86.6 mm across, from z = 4.4 to 10.4, bore 8.4 mm
- Six slots in the wheel, 6.4 mm wide and evenly spaced. Each runs from the rim toward the axis and ends round, with the middle of the round end 24.6 mm from the axis
- Halfway between the slots, six hollows in the rim of the wheel. Each is part of a circle with a 19.4 mm radius around a place 50 mm from the axis of the wheel
- Dots on top of the wheel, 2.4 mm across and 0.8 mm deep, in the fields between the slots. A field has room for two rows of three. Seen from above, with the rim of the wheel up, the outer row is 26 mm from the axis and the inner one 21 mm, and the dots of a row are 4.5 mm apart. They fill the outer row first, each row from left to right
- Crank: a disk 38 mm across from z = 4.4 to 10.8, and on it an arm 10 mm wide with round ends from the axis to the pin, from z = 10.8 to 14.8. The pin is 6 mm across, hangs down from the arm to z = 4.8, and is 25 mm from the axis
- The disk of the crank lacks everything that is within 44 mm of the axis of the wheel when the pin points straight at it
- Hub of the crank, 14 mm across, from the disk up to z = 26. From z = 20 up it has two flat sides, 10 mm apart, that face along the arm and away from it. Bore from below, 8.4 mm across, up to z = 14, with a flat end
- Cover with the same outline as the base plate, from z = 16 to 19, with holes 3.4 mm across for the four screws, a hole 14.8 mm across for the hub, and a window from x = 68 to 79 and from y = -7 to 7

**Placement.** Crank axis along z through x = y = 0, wheel axis through x = 50 and y = 0, underside of the base plate at z = 0. The plate reaches from x = -36 to 100 and has y = 0 in its middle. The pin of the crank points toward -x. Two of the slots point along y, and the field with one dot faces +x. Seen from above, the fields with more dots follow counterclockwise.

**What it does.** One turn of the crank moves the wheel by one field, and the wheel cannot turn while the pin is away. The window then shows one whole field.

**Deliver.** A folder with `base.stl`, `crank.stl`, `wheel.stl`, `cover.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `base`, `wheel` and `cover` print as placed, without supports. `crank` prints as placed, with supports under the arm.

<details><summary>65 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: base | 1 separate body in base | A count has no tolerance. |
| bodies: crank | 1 separate body in crank | A count has no tolerance. |
| bodies: wheel | 1 separate body in wheel | A count has no tolerance. |
| bodies: cover | 1 separate body in cover | A count has no tolerance. |
| tunnels: base | 0 ways through base | A count has no tolerance. |
| tunnels: crank | 0 ways through crank | A count has no tolerance. |
| tunnels: wheel | 1 way through wheel | A count has no tolerance. |
| tunnels: cover | 6 ways through cover | Four screws, the hub and the window. |
| bounds: base | base from -36, -50, 0 to 100, 50, 16 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: crank | crank from -30, -19, 4.4 to 19, 19, 26 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: cover | cover from -36, -50, 16 to 100, 50, 19 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: base | base of 57326 to 58484 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: cover | cover of 39153 to 39944 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: wheel | wheel of 19251 to 19640 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: crank | crank of 7961 to 8122 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: wheel | wheel cut at z = 7: 3221 to 3286 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| holes: bore of the wheel | wheel: round holes along z at (50, 0, 4.6) (50, 0, 7) (50, 0, 10.2), with only air 4.05 mm and only material 4.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: slots | wheel: material at (68.36, 10.6, 7) (76.013, 18.944, 7) (79.413, 13.056, 7) (69.951, 15.444, 7) (73.351, 9.556, 7) (50, 21.2, 7) (46.6, 32, 7) (53.4, 32, 7) (46.6, 25, 7) (53.4, 25, 7) (31.64, 10.6, 7) (20.587, 13.056, 7) and 18 more like them, air at (68.706, 10.8, 7) (70.151, 15.098, 7) (73.151, 9.902, 7) (77.945, 19.598, 7) (80.945, 14.402, 7) (85.739, 24.098, 7) (88.739, 18.902, 7) (50, 21.6, 7) (47, 25, 7) (53, 25, 7) (47, 34, 7) (53, 34, 7) and 30 more like them | The points lie 0.2 mm on either side of the edges. |
| points: hollows | wheel: material at (83.026, -9.8, 7) (81.068, -5.073, 7) (80.4, 0, 7) (81.068, 5.073, 7) (83.026, 9.8, 7) (75, 23.701, 7) (69.927, 24.369, 7) (65.2, 26.327, 7) (61.141, 29.442, 7) (58.026, 33.501, 7) (41.974, 33.501, 7) (38.859, 29.442, 7) and 18 more like them, air at (83.372, -9.6, 7) (81.454, -4.969, 7) (80.8, 0, 7) (81.454, 4.969, 7) (83.372, 9.6, 7) (75, 24.101, 7) (70.031, 24.755, 7) (65.4, 26.674, 7) (61.424, 29.725, 7) (58.372, 33.701, 7) (41.628, 33.701, 7) (38.576, 29.725, 7) and 18 more like them | The points lie 0.2 mm on either side of the edges. |
| points: dots | wheel: material at (76, 0, 10.2) (76, -4.5, 10.2) (71, 4.5, 10.2) (71, 0, 10.2) (71, -4.5, 10.2) (66.897, 20.267, 10.2) (56.603, 20.437, 10.2) (60.5, 18.187, 10.2) (64.397, 15.937, 10.2) (35.603, 15.937, 10.2) (39.5, 18.187, 10.2) (43.397, 20.437, 10.2) and 24 more like them, air at (76, 4.5, 10.2) (59.103, 24.767, 10.2) (63, 22.517, 10.2) (33.103, 20.267, 10.2) (37, 22.517, 10.2) (40.897, 24.767, 10.2) (24, -4.5, 10.2) (24, 0, 10.2) (24, 4.5, 10.2) (29, -4.5, 10.2) (40.897, -24.767, 10.2) (37, -22.517, 10.2) and 30 more like them | Every place of a field is open or closed near the surface, and each dot ends between 0.65 and 0.95 mm below it. |
| holes: edges of the dots | wheel: round holes along z at (76, 4.5, 10) (59.103, 24.767, 10) (63, 22.517, 10) (33.103, 20.267, 10) (37, 22.517, 10) (40.897, 24.767, 10) (24, -4.5, 10) (24, 0, 10) (24, 4.5, 10) (29, -4.5, 10) (40.897, -24.767, 10) (37, -22.517, 10) and 9 more like them, with only air 1.05 mm and only material 1.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: corners of the base plate | base: material at (-35.33, -44.668, 2) (-33.515, -47.515, 2) (-30.668, -49.33, 2) (99.33, -44.668, 2) (97.515, -47.515, 2) (94.668, -49.33, 2) (-35.33, 44.668, 2) (-33.515, 47.515, 2) (-30.668, 49.33, 2) (99.33, 44.668, 2) (97.515, 47.515, 2) (94.668, 49.33, 2), air at (-35.705, -44.805, 2) (-33.798, -47.798, 2) (-30.805, -49.705, 2) (99.705, -44.805, 2) (97.798, -47.798, 2) (94.805, -49.705, 2) (-35.705, 44.805, 2) (-33.798, 47.798, 2) (-30.805, 49.705, 2) (99.705, 44.805, 2) (97.798, 47.798, 2) (94.805, 49.705, 2) | The points lie 0.2 mm on either side of each round. |
| points: corners of the cover | cover: material at (-35.33, -44.668, 17.5) (-33.515, -47.515, 17.5) (-30.668, -49.33, 17.5) (99.33, -44.668, 17.5) (97.515, -47.515, 17.5) (94.668, -49.33, 17.5) (-35.33, 44.668, 17.5) (-33.515, 47.515, 17.5) (-30.668, 49.33, 17.5) (99.33, 44.668, 17.5) (97.515, 47.515, 17.5) (94.668, 49.33, 17.5), air at (-35.705, -44.805, 17.5) (-33.798, -47.798, 17.5) (-30.805, -49.705, 17.5) (99.705, -44.805, 17.5) (97.798, -47.798, 17.5) (94.805, -49.705, 17.5) (-35.705, 44.805, 17.5) (-33.798, 47.798, 17.5) (-30.805, 49.705, 17.5) (99.705, 44.805, 17.5) (97.798, 47.798, 17.5) (94.805, 49.705, 17.5) | The points lie 0.2 mm on either side of each round. |
| posts: posts | base: round posts along z at (0, 0, 4.2) (0, 0, 13.4) (50, 0, 4.2) (50, 0, 12.8), with only material 3.85 mm and only air 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: height of the crank post | base from 0, 0, -5 to 0, 0, 20: 13.6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the wheel post | base from 50, 0, -5 to 50, 0, 20: 13 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: base plate | base from 20, 30, -5 to 20, 30, 20: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: pillars | base: round posts along z at (-29, -43, 4.2) (-29, 43, 4.2) (93, -43, 4.2) (93, 43, 4.2) (-29, -43, 15.8) (-29, 43, 15.8) (93, -43, 15.8) (93, 43, 15.8), with only material 4.35 mm and only air 4.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes of the pillars | base: round holes along z at (-29, -43, 6.2) (-29, 43, 6.2) (93, -43, 6.2) (93, 43, 6.2) (-29, -43, 11) (-29, 43, 11) (93, -43, 11) (93, 43, 11) (-29, -43, 15.8) (-29, 43, 15.8) (93, -43, 15.8) (93, 43, 15.8), with only air 1.3 mm and only material 1.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: screw hole depth at -29, -43 | base from -29, -43, -5 to -29, -43, 20: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at -29, 43 | base from -29, 43, -5 to -29, 43, 20: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at 93, -43 | base from 93, -43, -5 to 93, -43, 20: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole depth at 93, 43 | base from 93, 43, -5 to 93, 43, 20: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes of the cover | cover: round holes along z at (-29, -43, 16.2) (-29, 43, 16.2) (93, -43, 16.2) (93, 43, 16.2) (-29, -43, 18.8) (-29, 43, 18.8) (93, -43, 18.8) (93, 43, 18.8), with only air 1.55 mm and only material 1.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: hole for the hub | cover: round holes along z at (0, 0, 16.2) (0, 0, 18.8), with only air 7.25 mm and only material 7.55 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: window along x | cover from -55, 6, 17.5 to 120, 6, 17.5: 31.67 material, 8.66 air, 63.67 material, 11 air, 21 material, after 19 of air, within 0.15 | The line also crosses the round hole for the hub away from its middle, where flat pieces cost up to 0.06 mm on each side. |
| line: window along y | cover from 73.5, -55, 17.5 to 73.5, 55, 17.5: 43 material, 14 air, 43 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: corners of the window | cover: material at (67.8, -7.2, 17.5) (79.2, 7.2, 17.5) (67.8, 7.2, 17.5) (79.2, -7.2, 17.5), air at (68.2, -6.8, 17.5) (78.8, 6.8, 17.5) (68.2, 6.8, 17.5) (78.8, -6.8, 17.5) | The points lie 0.2 mm on either side of each corner. |
| posts: pin | crank: round posts along z at (-25, 0, 5) (-25, 0, 10.6), with only material 2.85 mm and only air 3.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: length of the pin | crank from -25, 0, 0 to -25, 0, 20: 10 material, after 4.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: bore of the crank | crank: round holes along z at (0, 0, 4.6) (0, 0, 9) (0, 0, 13.8), with only air 4.05 mm and only material 4.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: end of the bore | crank from 0, 0, 0 to 0, 0, 30: 12 material, after 14 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| posts: hub | crank: round posts along z at (0, 0, 15) (0, 0, 19.8), with only material 6.85 mm and only air 7.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: lower end of the hub | crank: material at (0, 6.8, 11) (0, -6.8, 11) (6.8, 0, 11), air at (0, 7.2, 11) (0, -7.2, 11) (7.2, 0, 11) | The points lie 0.2 mm on either side of the round, beside the arm. |
| line: arm | crank from -15, -10, 13 to -15, 10, 13: 10 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: round end of the arm | crank: material at (-26.242, 4.636, 13) (-28.394, 3.394, 13) (-29.8, 0, 13) (-28.394, -3.394, 13) (-26.242, -4.636, 13), air at (-26.346, 5.023, 13) (-28.677, 3.677, 13) (-30.2, 0, 13) (-28.677, -3.677, 13) (-26.346, -5.023, 13) | The points lie 0.2 mm on either side of the round. |
| line: thickness of the arm | crank from -19.5, 0, 0 to -19.5, 0, 30: 4 material, after 10.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: flat sides of the hub | crank from -10, 0, 23 to 10, 0, 23: 10 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hub across its flat sides | crank from 0, -10, 23 to 0, 10, 23: 14 material, after 3 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: disk of the crank | crank: material at (0, -18.8, 7) (9.4, -16.281, 7) (16.281, -9.4, 7) (18.8, 0, 7) (16.281, 9.4, 7) (9.4, 16.281, 7) (0, 18.8, 7) (-7.963, -13.659, 7) (-6.344, -6.914, 7) (-5.8, 0, 7) (-6.344, 6.914, 7) (-7.963, 13.659, 7), air at (0, -19.2, 7) (9.6, -16.628, 7) (16.628, -9.6, 7) (19.2, 0, 7) (16.628, 9.6, 7) (9.6, 16.628, 7) (0, 19.2, 7) (-8.344, -13.535, 7) (-6.739, -6.852, 7) (-6.2, 0, 7) (-6.739, 6.852, 7) (-8.344, 13.535, 7) | The points lie 0.2 mm on either side of the round and of the hollow. |
| gap: crank on its post | 0.12 to 0.25 mm between base and crank | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: wheel on its post | 0.12 to 0.25 mm between base and wheel | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: disk in a hollow | 0.3 to 0.45 mm between crank and wheel | The drawn gap is 0.4 mm. Flat pieces may cost 0.05 mm on each part. |
| free: one turn of the crank | at least 0.08 mm between crank and wheel, base and crank, base and wheel, cover and crank, cover and wheel all the way | The wheel stands still for 240° of the turn, and moves by 60° while the pin is in a slot. The pin has 0.2 mm of room in the slot, less 0.05 mm for flat pieces on each part. |
| sunk: one turn after everything has dropped | after wheel has sunk onto base, crank has sunk onto base or wheel along 0, 0, -1, no piece has to climb by more than 0.05 mm all the way | A loose piece lies on the next one, so gravity closes the gaps between them. It must not have to climb while the parts move. 0.05 mm covers flat pieces. |
| blocked: wheel is held with the pin away | crank and wheel stop each other: 5° alone, -5° alone | The disk has 0.4 mm of room in the hollow, which lets the wheel turn by about 1.5°. |
| blocked: wheel is held just after its step | crank and wheel stop each other: 5° alone, -5° alone | The disk has 0.4 mm of room in the hollow, which lets the wheel turn by about 1.5°. |
| blocked: wheel is held just before its step | crank and wheel stop each other: 5° alone, -5° alone | The disk has 0.4 mm of room in the hollow, which lets the wheel turn by about 1.5°. |
| blocked: pin moves the wheel | crank and wheel stop each other: 15° alone | The pin has 0.2 mm of room in its slot. |
| overhang: base | at most 5 mm² of base hangs more than 50° from upright | Everything rises straight up from the bed. 5 mm² covers slivers in the mesh. |
| overhang: wheel | at most 5 mm² of wheel hangs more than 50° from upright | Everything rises straight up from the bed. 5 mm² covers slivers in the mesh. |
| overhang: cover | at most 5 mm² of cover hangs more than 50° from upright | Everything rises straight up from the bed. 5 mm² covers slivers in the mesh. |
| starts: base | no layer of base starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: wheel | no layer of wheel starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: cover | no layer of cover starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Push button with a printed spring

`spring-button`

A large push button for a game controller at home. A cone-shaped spring, printed too, lifts the button up again. The spring starts and ends almost flat so that it stands well, and is steepest in the middle.

- Base: round plate 54 mm across and 4 mm thick. On it stand a post in the middle, 10 mm across, up to z = 14, and a ring that keeps the spring in place, 31.2 mm across inside and 35 mm outside, up to z = 6
- Four screw holes 3.4 mm across through the base, with room below for heads 6.8 mm across: the holes widen at 45° to 6.8 mm at the underside
- Spring: the wire is 2 x 2 mm. Wherever an upright plane through the axis cuts it, the cut is an upright square
- Seen from above, the middle of the wire runs counterclockwise around the axis as it climbs, 4 turns in all. Its distance from the axis shrinks evenly with the angle, from 14 mm at the bottom to 8 mm at the top
- Climb of the wire, as the height that a whole turn would gain: it grows evenly with the angle from 0 to 8 mm in the first one and a half turns, stays at 8 mm for one turn, and goes evenly back to 0 in the last one and a half turns
- Both ends of the spring are cut flat: the lowest 0.4 mm and the highest 0.4 mm of the wire are taken off
- Button: a flange 36 mm across from z = 25.4 to 28.4, above it a stem 26 mm across up to z = 41.6 whose top edge is rounded with a 3 mm radius, and below the flange a round peg 13 mm across that reaches down to z = 22 into the spring
- Housing: a round block 54 mm across from z = 4 to 31.6, with a round room 37 mm across from below up to z = 28.6, and from there a hole 26.6 mm across through the top
- Four screw holes 2.9 mm across from below into the housing, 10 mm deep with a flat end, above the ones in the base. All eight holes are 22.75 mm from the axis, at 45° to x and y

**Placement.** As built together, with the axis of all pieces along z through x = y = 0 and the underside of the base at z = 0. The spring reaches from z = 4.1 to 25.3, and the lower end of its wire lies at +x.

**What it does.** The button goes down by 8 mm until it meets the post, and cannot come out of the housing.

**Deliver.** A folder with `base.stl`, `spring.stl`, `button.stl`, `housing.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `base` prints as placed, without supports. `spring` prints as placed, with supports between its turns. `button` prints as placed, with supports under the flange. `housing` prints with -z up, without supports.

<details><summary>48 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: base | 1 separate body in base | A count has no tolerance. |
| bodies: spring | 1 separate body in spring | A count has no tolerance. |
| bodies: button | 1 separate body in button | A count has no tolerance. |
| bodies: housing | 1 separate body in housing | A count has no tolerance. |
| tunnels: base | 4 ways through base | A count has no tolerance. |
| tunnels: spring | 0 ways through spring | A count has no tolerance. |
| tunnels: button | 0 ways through button | A count has no tolerance. |
| tunnels: housing | 1 way through housing | A count has no tolerance. |
| bounds: base | base from -27, -27, 0 to 27, 27, 14 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: spring | spring from -14.25, -13.88, 4.1 to 15, 14.63, 25.3 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: button | button from -18, -18, 22 to 18, 18, 41.6 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: housing | housing from -27, -27, 4 to 27, 27, 31.6 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: base | base of 10013 to 10215 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: spring | spring of 1067 to 1088 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: button | button of 10260 to 10467 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: housing | housing of 34480 to 35177 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| points: wire of the spring | spring: material at (11.205, 8.141, 4.727) (11.852, 8.611, 5.527) (10.558, 7.671, 5.527) (4.234, 13.029, 4.807) (4.481, 13.79, 5.607) (3.986, 12.269, 5.607) (-4.187, 12.887, 4.94) (-4.434, 13.648, 5.74) (-3.94, 12.126, 5.74) (-10.841, 7.876, 5.127) (-11.488, 8.347, 5.927) (-11.488, 8.347, 4.327) and 171 more like them, air at (12.176, 8.846, 4.727) (10.234, 7.435, 4.727) (11.205, 8.141, 5.927) (12.176, 8.846, 5.527) (10.234, 7.435, 5.527) (4.604, 14.171, 4.807) (3.863, 11.888, 4.807) (4.234, 13.029, 6.007) (4.604, 14.171, 5.607) (3.863, 11.888, 5.607) (-4.558, 14.028, 4.94) (-3.816, 11.746, 4.94) and 278 more like them | Every tenth of a turn, the points lie 0.2 mm on either side of the four sides of the square. |
| points: ends of the wire | spring: material at (13.986, 0.44, 4.7) (8.004, -0.252, 24.7), air at (14.001, -0.44, 4.7) (7.989, 0.251, 24.7) | The points lie 0.4 mm and 0.25 mm on either side of each end, along the wire. |
| posts: post | base: round posts along z at (0, 0, 4.2) (0, 0, 13.8), with only material 4.85 mm and only air 5.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: ring | base: round posts along z at (0, 0, 4.2) (0, 0, 5.8), with only material 17.35 mm and only air 17.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: inside of the ring | base from -30, 0, 5 to 30, 0, 5: 1.9 material, 10.6 air, 10 material, 10.6 air, 1.9 material, after 12.5 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: height of the ring | base from 16.5, 0, -5 to 16.5, 0, 20: 6 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: base plate | base from 10, 0, -5 to 10, 0, 20: 4 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes of the base | base: round holes along z at (16.087, 16.087, 1.9) (-16.087, 16.087, 1.9) (-16.087, -16.087, 1.9) (16.087, -16.087, 1.9) (16.087, 16.087, 3.8) (-16.087, 16.087, 3.8) (-16.087, -16.087, 3.8) (16.087, -16.087, 3.8), with only air 1.55 mm and only material 1.85 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: room for screw heads | base: round holes along z at (16.087, 16.087, 0.5) (-16.087, 16.087, 0.5) (-16.087, -16.087, 0.5) (16.087, -16.087, 0.5), with only air 2.75 mm and only material 3.05 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: wide end of the room for screw heads | base: round holes along z at (16.087, 16.087, 0.1) (-16.087, 16.087, 0.1) (-16.087, -16.087, 0.1) (16.087, -16.087, 0.1), with only air 3.15 mm and only material 3.45 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: peg | button: round posts along z at (0, 0, 22.2) (0, 0, 25.2), with only material 6.35 mm and only air 6.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: flange | button: round posts along z at (0, 0, 25.6) (0, 0, 28.2), with only material 17.85 mm and only air 18.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: stem | button: round posts along z at (0, 0, 28.6) (0, 0, 38.4), with only material 12.85 mm and only air 13.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: flange under its rim | button from 15.5, 0, 10 to 15.5, 0, 50: 3 material, after 15.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: rounded edge | button: material at (12.425, 0, 40) (0, 12.425, 40) (-12.425, 0, 40) (0, -12.425, 40) (11.4, 0, 41.025) (0, 11.4, 41.025) (-11.4, 0, 41.025) (0, -11.4, 41.025), air at (12.771, 0, 40.2) (0, 12.771, 40.2) (-12.771, 0, 40.2) (0, -12.771, 40.2) (11.6, 0, 41.371) (0, 11.6, 41.371) (-11.6, 0, 41.371) (0, -11.6, 41.371) | The points lie 0.2 mm on either side of the round. |
| holes: room in the housing | housing: round holes along z at (0, 0, 4.2) (0, 0, 28.4), with only air 18.35 mm and only material 18.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: hole for the stem | housing: round holes along z at (0, 0, 28.8) (0, 0, 31.4), with only air 13.15 mm and only material 13.45 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: top of the housing | housing from 16, 0, 0 to 16, 0, 40: 3 material, after 28.6 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes of the housing | housing: round holes along z at (16.087, 16.087, 4.2) (-16.087, 16.087, 4.2) (-16.087, -16.087, 4.2) (16.087, -16.087, 4.2) (16.087, 16.087, 9) (-16.087, 16.087, 9) (-16.087, -16.087, 9) (16.087, -16.087, 9) (16.087, 16.087, 13.8) (-16.087, 16.087, 13.8) (-16.087, -16.087, 13.8) (16.087, -16.087, 13.8), with only air 1.3 mm and only material 1.6 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: depth of screw hole 1 | housing from 16.087, 16.087, 0 to 16.087, 16.087, 40: 17.6 material, after 14 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of screw hole 2 | housing from -16.087, 16.087, 0 to -16.087, 16.087, 40: 17.6 material, after 14 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of screw hole 3 | housing from -16.087, -16.087, 0 to -16.087, -16.087, 40: 17.6 material, after 14 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of screw hole 4 | housing from 16.087, -16.087, 0 to 16.087, -16.087, 40: 17.6 material, after 14 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: spring on the base | 0.05 to 0.15 mm between spring and base | The drawn gap is 0.1 mm. Flat faces cost nothing. |
| gap: spring under the button | 0.05 to 0.15 mm between spring and button | The drawn gap is 0.1 mm. Flat faces cost nothing. |
| free: button goes down | at least 0.08 mm between button and housing, button and base all the way | The button has 8 mm to the post. At 7.9 mm it still has 0.1 mm, and flat faces cost nothing. |
| blocked: post stops the button | button and base stop each other: 8.2 mm down | The peg meets the post after 8 mm. |
| blocked: button stays in | button and housing stop each other: 0.5 mm up | The flange has 0.2 mm of room under the top of the housing. |
| overhang: base | at most 5 mm² of base hangs more than 50° from upright | The room for screw heads widens at 45°, and everything else rises straight up. 5 mm² covers slivers in the mesh. |
| overhang: housing | at most 5 mm² of housing hangs more than 50° from upright | Upside down, everything rises straight up from the bed. 5 mm² covers slivers in the mesh. |
| starts: base | no layer of base starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |
| starts: housing | no layer of housing starts in the air | Every layer needs something below it. A place that starts in the air can be too small for the overhang to notice, and still fails. Undersides that lean by less than 10° may reach 1 mm beyond the layer below. |

</details>

### Worm gearbox for a turntable

`worm-box`

A small gearbox that turns a turntable slowly: a worm drives a wheel with 24 teeth. Both run in ball bearings that I have bought. The box comes apart through the middle, so that everything can be laid in, and four M4 screws hold it together.

- Box 64 x 90 x 32 mm, upright edges with a 6 mm radius, split level at half its height
- Bearings: size 608, 22 mm across outside, 8 mm inside and 7 mm wide. Their seats are 22.2 mm across. The seats of the wheel's bearings are 7 mm deep and those of the worm's bearings 7.2 mm long
- The axes are 34 mm apart. The worm lies level in the split, and the wheel turns around an upright axis
- Worm: one right-hand thread that moves 6.283 mm per turn, 24 mm across outside and 15 mm across at its bottom, from x = -18 to 18, ends cut flat. A cut along its axis shows straight sides that lean by 20°, and the thread is 2.94 mm wide halfway between, at 20 mm across
- Shaft of the worm, in one piece with it: 11 mm across from the thread to x = -22 and 22, and 7.9 mm from there to x = -29 and 50. From x = 36 on, a flat 3 mm from its axis faces away from the wheel
- Wheel: involute teeth with module 2 and a pressure angle of 20° in its flat plane, 52 mm across outside and 43 mm at the bottom of the teeth, 10 mm wide from z = 11 to 21. Each tooth is 2.94 mm wide along the circle of 48 mm across. The teeth are right-handed and lean by 5.71° there, just as the thread climbs
- Shaft of the wheel, in one piece with it: 11 mm across from z = 10 to 22, and 7.9 mm from there down to z = 3.5 and up to z = 45. From z = 33 on, a flat 3 mm from its axis faces +y
- Room in the box for the wheel: 55 mm across, from z = 3 to 29. In it, a ring 28 mm across around each bearing of the wheel, as tall as the bearing
- Room for the worm: 26 mm across from x = -19 to 19, and 13 mm across from there to the bearings
- The worm's shaft leaves the box at +x, and the wheel's shaft at the top, both through holes 9 mm across. The other ends are closed
- Four screw holes 4.4 mm across straight through the box, 6 mm from the edges at the sides, and 6.5 mm from the front edge and 6 mm from the rear one. From below, six-sided pockets for M4 nuts, 7.2 mm between flat sides and 3.4 mm deep. From above, round room for the screw heads, 8 mm across and 4.4 mm deep

**Placement.** As built together, with the wheel in the spaces of the thread. The wheel turns around z through x = y = 0, and the worm around the line along x through y = -34 and z = 16. The box stands on z = 0 and reaches from x = -32 to 32 and from y = -58 to 32.

**What it does.** One turn of the worm moves the wheel by one tooth, and the wheel cannot turn the worm. Both turn without rubbing.

**Deliver.** A folder with `bottom.stl`, `top.stl`, `worm.stl`, `wheel.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `bottom` prints as placed, without supports. `top` prints with -z up, without supports. `worm` prints as placed, with supports under the thread and the shaft. `wheel` prints as placed, with supports under the teeth.

<details><summary>65 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: bottom | 1 separate body in bottom | A count has no tolerance. |
| bodies: top | 1 separate body in top | A count has no tolerance. |
| bodies: worm | 1 separate body in worm | A count has no tolerance. |
| bodies: wheel | 1 separate body in wheel | A count has no tolerance. |
| tunnels: bottom | 4 ways through bottom | The four screw holes. The way of the worm's shaft is open toward the other half. |
| tunnels: top | 5 ways through top | The four screw holes and the way out of the wheel's shaft. |
| tunnels: worm | 0 ways through worm | A count has no tolerance. |
| tunnels: wheel | 0 ways through wheel | A count has no tolerance. |
| bounds: bottom | bottom from -32, -58, 0 to 32, 32, 16 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: top | top from -32, -58, 16 to 32, 32, 32 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: worm | worm from -29, -46, 4 to 50, -22, 28 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: wheel | wheel from -26, -26, 3.5 to 26, 26, 45 within 0.2 | No tooth has to point along x or y. The tip of the nearest one is then up to 0.1 mm short, and flat pieces may cost 0.05 mm. |
| volume: bottom | bottom of 48337 to 49314 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: top | top of 47936 to 48904 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: worm | worm of 13390 to 13661 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: wheel | wheel of 18945 to 19328 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| thread: worm at 8.5 mm | worm: a right-hand ridge that rises 6.283 mm per turn and is 4.034 mm wide at 8.5 mm from the line along x through 0, -34, 16, both within 0.2. It lies between -18 and 18 on it, and climbs at least 31.766 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: worm at 10 mm | worm: a right-hand ridge that rises 6.283 mm per turn and is 2.942 mm wide at 10 mm from the line along x through 0, -34, 16, both within 0.2. It lies between -18 and 18 on it, and climbs at least 32.858 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| thread: worm at 11.5 mm | worm: a right-hand ridge that rises 6.283 mm per turn and is 1.85 mm wide at 11.5 mm from the line along x through 0, -34, 16, both within 0.2. It lies between -18 and 18 on it, and climbs at least 33.95 mm without a break | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. Its ends do not count, since they may run out. |
| points: bottom of the thread | worm: material at (-17, -26.949, 17.889) (-17, -28.838, 21.162) (-17, -32.111, 23.051) (-17, -34, 23.3) (-17, -35.889, 23.051) (-17, -39.162, 21.162) (-17, -41.051, 17.889) (-15.5, -26.949, 17.889) (-15.5, -28.838, 21.162) (-15.5, -32.111, 23.051) (-15.5, -34, 23.3) (-15.5, -35.889, 23.051) and 65 more like them | The points lie 0.2 mm inside the core. |
| posts: shaft of the worm | worm: round posts along x at (-28.8, -34, 16) (-22.2, -34, 16) (22.2, -34, 16) (35.8, -34, 16), with only material 3.8 mm and only air 4.1 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: shoulders of the worm | worm: round posts along x at (-21.8, -34, 16) (-18.2, -34, 16) (18.2, -34, 16) (21.8, -34, 16), with only material 5.35 mm and only air 5.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: flat of the worm at x = 36.2 | worm from 36.2, -50, 16 to 36.2, -20, 16: 6.95 material, after 13 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: flat of the worm at x = 49.8 | worm from 49.8, -50, 16 to 49.8, -20, 16: 6.95 material, after 13 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| teeth: wheel | wheel: 24 evenly spaced teeth, open between them at 21.75 mm, 8.642° wide at 22.75 mm, 7.023° wide at 24 mm, 3.902° wide at 25.5 mm from the middle, turned by 0, 1.146, 2.292° at heights of 11.2, 16, 20.8, within 0.16 mm | Flat pieces cost up to 0.053 mm along the circle on each flank, so a tooth may be 0.11 mm wider or narrower. The teeth may point in any direction, and one of them sets the place of the others. The roots may be rounded, so near them only the gaps count. |
| posts: shaft of the wheel | wheel: round posts along z at (0, 0, 3.7) (0, 0, 9.8) (0, 0, 22.2) (0, 0, 32.8), with only material 3.8 mm and only air 4.1 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| posts: shoulders of the wheel | wheel: round posts along z at (0, 0, 10.2) (0, 0, 10.8) (0, 0, 21.2) (0, 0, 21.8), with only material 5.35 mm and only air 5.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: flat of the wheel at z = 33.2 | wheel from 0, -20, 33.2 to 0, 20, 33.2: 6.95 material, after 16.05 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: flat of the wheel at z = 44.8 | wheel from 0, -20, 44.8 to 0, 20, 44.8: 6.95 material, after 16.05 of air, within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: upright edges of the bottom half | bottom: material at (-31.45, -53.984, 15) (-30.101, -56.101, 15) (-27.984, -57.45, 15) (31.45, -53.984, 15) (30.101, -56.101, 15) (27.984, -57.45, 15) (-31.45, 27.984, 15) (-30.101, 30.101, 15) (-27.984, 31.45, 15) (31.45, 27.984, 15) (30.101, 30.101, 15) (27.984, 31.45, 15) and 12 more like them, air at (-31.826, -54.121, 15) (-30.384, -56.384, 15) (-28.121, -57.826, 15) (31.826, -54.121, 15) (30.384, -56.384, 15) (28.121, -57.826, 15) (-31.826, 28.121, 15) (-30.384, 30.384, 15) (-28.121, 31.826, 15) (31.826, 28.121, 15) (30.384, 30.384, 15) (28.121, 31.826, 15) and 12 more like them | The points lie 0.2 mm on either side of each round. |
| points: seats for the worm's bearings of the bottom half | bottom: material at (-28.9, -23.085, 13.075) (-28.9, -26.01, 8.01) (-28.9, -31.075, 5.085) (-28.9, -34, 4.7) (-28.9, -36.925, 5.085) (-28.9, -41.99, 8.01) (-28.9, -44.915, 13.075) (-22.1, -23.085, 13.075) (-22.1, -26.01, 8.01) (-22.1, -31.075, 5.085) (-22.1, -34, 4.7) (-22.1, -36.925, 5.085) and 16 more like them, air at (-28.9, -23.471, 13.179) (-28.9, -26.293, 8.293) (-28.9, -31.179, 5.471) (-28.9, -34, 5.1) (-28.9, -36.821, 5.471) (-28.9, -41.707, 8.293) (-28.9, -44.529, 13.179) (-22.1, -23.471, 13.179) (-22.1, -26.293, 8.293) (-22.1, -31.179, 5.471) (-22.1, -34, 5.1) (-22.1, -36.821, 5.471) and 16 more like them | The points lie 0.2 mm on either side of the round. |
| points: room for the worm of the bottom half | bottom: material at (-18.8, -21.25, 12.584) (-18.8, -24.666, 6.666) (-18.8, -30.584, 3.25) (-18.8, -34, 2.8) (-18.8, -37.416, 3.25) (-18.8, -43.334, 6.666) (-18.8, -46.75, 12.584) (-9, -30.584, 3.25) (-9, -34, 2.8) (-9, -37.416, 3.25) (-9, -43.334, 6.666) (-9, -46.75, 12.584) and 17 more like them, air at (-18.8, -21.636, 12.687) (-18.8, -24.949, 6.949) (-18.8, -30.687, 3.636) (-18.8, -34, 3.2) (-18.8, -37.313, 3.636) (-18.8, -43.051, 6.949) (-18.8, -46.364, 12.687) (-9, -21.636, 12.687) (-9, -24.949, 6.949) (-9, -30.687, 3.636) (-9, -34, 3.2) (-9, -37.313, 3.636) and 23 more like them | The points lie 0.2 mm on either side of the round. |
| points: way of the worm's shaft of the bottom half | bottom: material at (29.3, -29.46, 14.784) (29.3, -30.677, 12.677) (29.3, -32.784, 11.46) (29.3, -34, 11.3) (29.3, -35.216, 11.46) (29.3, -37.323, 12.677) (29.3, -38.54, 14.784) (31.8, -29.46, 14.784) (31.8, -30.677, 12.677) (31.8, -32.784, 11.46) (31.8, -34, 11.3) (31.8, -35.216, 11.46) and 2 more like them, air at (29.3, -29.847, 14.887) (29.3, -30.959, 12.959) (29.3, -32.887, 11.847) (29.3, -34, 11.7) (29.3, -35.113, 11.847) (29.3, -37.041, 12.959) (29.3, -38.153, 14.887) (31.8, -29.847, 14.887) (31.8, -30.959, 12.959) (31.8, -32.887, 11.847) (31.8, -34, 11.7) (31.8, -35.113, 11.847) and 2 more like them | The points lie 0.2 mm on either side of the round. |
| points: ways from the worm to its bearings in the bottom half | bottom: material at (-21.7, -27.528, 14.266) (-21.7, -29.262, 11.262) (-21.7, -32.266, 9.528) (-21.7, -34, 9.3) (-21.7, -35.734, 9.528) (-21.7, -38.738, 11.262) (-21.7, -40.472, 14.266) (-19.3, -27.528, 14.266) (-19.3, -29.262, 11.262) (-19.3, -32.266, 9.528) (-19.3, -34, 9.3) (-19.3, -35.734, 9.528) and 18 more like them, air at (-21.7, -27.915, 14.369) (-21.7, -29.545, 11.545) (-21.7, -32.369, 9.915) (-21.7, -34, 9.7) (-21.7, -35.631, 9.915) (-21.7, -38.455, 11.545) (-21.7, -40.085, 14.369) (-19.3, -27.915, 14.369) (-19.3, -29.545, 11.545) (-19.3, -32.369, 9.915) (-19.3, -34, 9.7) (-19.3, -35.631, 9.915) and 18 more like them | The points lie 0.2 mm on either side of the round, and of the end of the room for the worm. |
| points: length of the worm's seats in the bottom half | bottom: material at (-21.7, -34, 7) (21.7, -34, 7) (-29.3, -34, 7) (29.3, -34, 7), air at (-22.1, -34, 7) (22.1, -34, 7) (-28.9, -34, 7) (28.9, -34, 7) | The points lie 0.2 mm on either side of the ends. |
| holes: seat for the wheel's bearing in the bottom half | bottom: round holes along z at (0, 0, 9.8) (0, 0, 3.2), with only air 10.95 mm and only material 11.25 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: ring around the wheel's bearing in the bottom half | bottom: material at (13.8, 0, 9.8) (6.9, 11.951, 9.8) (-6.9, 11.951, 9.8) (-13.8, 0, 9.8) (-6.9, -11.951, 9.8) (6.9, -11.951, 9.8), air at (14.2, 0, 3.2) (12.5, 0, 10.2) (7.1, 12.298, 3.2) (6.25, 10.825, 10.2) (-7.1, 12.298, 3.2) (-6.25, 10.825, 10.2) (-14.2, 0, 3.2) (-12.5, 0, 10.2) (-7.1, -12.298, 3.2) (-6.25, -10.825, 10.2) (7.1, -12.298, 3.2) (6.25, -10.825, 10.2) | The points lie 0.2 mm on either side of the ring and of its end. |
| points: room for the wheel in the bottom half | bottom: material at (27.7, 0, 8) (23.989, 13.85, 8) (13.85, 23.989, 8) (0, 27.7, 8) (-13.85, 23.989, 8) (-23.989, 13.85, 8) (-27.7, 0, 8), air at (27.3, 0, 8) (23.642, 13.65, 8) (13.65, 23.642, 8) (0, 27.3, 8) (-13.65, 23.642, 8) (-23.642, 13.65, 8) (-27.3, 0, 8) | The points lie 0.2 mm on either side of the round. |
| line: end of the wheel's room in the bottom half | bottom from 0, 20, -10 to 0, 20, 42: 3 material, after 10 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes of the bottom half | bottom: round holes along z at (-26, -51.5, 3.6) (26, -51.5, 3.6) (-26, 26, 3.6) (26, 26, 3.6) (-26, -51.5, 15.8) (26, -51.5, 15.8) (-26, 26, 15.8) (26, 26, 15.8), with only air 2.05 mm and only material 2.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: upright edges of the top half | top: material at (-31.45, -53.984, 17) (-30.101, -56.101, 17) (-27.984, -57.45, 17) (31.45, -53.984, 17) (30.101, -56.101, 17) (27.984, -57.45, 17) (-31.45, 27.984, 17) (-30.101, 30.101, 17) (-27.984, 31.45, 17) (31.45, 27.984, 17) (30.101, 30.101, 17) (27.984, 31.45, 17) and 12 more like them, air at (-31.826, -54.121, 17) (-30.384, -56.384, 17) (-28.121, -57.826, 17) (31.826, -54.121, 17) (30.384, -56.384, 17) (28.121, -57.826, 17) (-31.826, 28.121, 17) (-30.384, 30.384, 17) (-28.121, 31.826, 17) (31.826, 28.121, 17) (30.384, 30.384, 17) (28.121, 31.826, 17) and 12 more like them | The points lie 0.2 mm on either side of each round. |
| points: seats for the worm's bearings of the top half | top: material at (-28.9, -23.085, 18.925) (-28.9, -26.01, 23.99) (-28.9, -31.075, 26.915) (-28.9, -34, 27.3) (-28.9, -36.925, 26.915) (-28.9, -41.99, 23.99) (-28.9, -44.915, 18.925) (-22.1, -23.085, 18.925) (-22.1, -26.01, 23.99) (-22.1, -31.075, 26.915) (-22.1, -34, 27.3) (-22.1, -36.925, 26.915) and 16 more like them, air at (-28.9, -23.471, 18.821) (-28.9, -26.293, 23.707) (-28.9, -31.179, 26.529) (-28.9, -34, 26.9) (-28.9, -36.821, 26.529) (-28.9, -41.707, 23.707) (-28.9, -44.529, 18.821) (-22.1, -23.471, 18.821) (-22.1, -26.293, 23.707) (-22.1, -31.179, 26.529) (-22.1, -34, 26.9) (-22.1, -36.821, 26.529) and 16 more like them | The points lie 0.2 mm on either side of the round. |
| points: room for the worm of the top half | top: material at (-18.8, -21.25, 19.416) (-18.8, -24.666, 25.334) (-18.8, -30.584, 28.75) (-18.8, -34, 29.2) (-18.8, -37.416, 28.75) (-18.8, -43.334, 25.334) (-18.8, -46.75, 19.416) (-9, -30.584, 28.75) (-9, -34, 29.2) (-9, -37.416, 28.75) (-9, -43.334, 25.334) (-9, -46.75, 19.416) and 17 more like them, air at (-18.8, -21.636, 19.313) (-18.8, -24.949, 25.051) (-18.8, -30.687, 28.364) (-18.8, -34, 28.8) (-18.8, -37.313, 28.364) (-18.8, -43.051, 25.051) (-18.8, -46.364, 19.313) (-9, -21.636, 19.313) (-9, -24.949, 25.051) (-9, -30.687, 28.364) (-9, -34, 28.8) (-9, -37.313, 28.364) and 23 more like them | The points lie 0.2 mm on either side of the round. |
| points: way of the worm's shaft of the top half | top: material at (29.3, -29.46, 17.216) (29.3, -30.677, 19.323) (29.3, -32.784, 20.54) (29.3, -34, 20.7) (29.3, -35.216, 20.54) (29.3, -37.323, 19.323) (29.3, -38.54, 17.216) (31.8, -29.46, 17.216) (31.8, -30.677, 19.323) (31.8, -32.784, 20.54) (31.8, -34, 20.7) (31.8, -35.216, 20.54) and 2 more like them, air at (29.3, -29.847, 17.113) (29.3, -30.959, 19.041) (29.3, -32.887, 20.153) (29.3, -34, 20.3) (29.3, -35.113, 20.153) (29.3, -37.041, 19.041) (29.3, -38.153, 17.113) (31.8, -29.847, 17.113) (31.8, -30.959, 19.041) (31.8, -32.887, 20.153) (31.8, -34, 20.3) (31.8, -35.113, 20.153) and 2 more like them | The points lie 0.2 mm on either side of the round. |
| points: ways from the worm to its bearings in the top half | top: material at (-21.7, -27.528, 17.734) (-21.7, -29.262, 20.738) (-21.7, -32.266, 22.472) (-21.7, -34, 22.7) (-21.7, -35.734, 22.472) (-21.7, -38.738, 20.738) (-21.7, -40.472, 17.734) (-19.3, -27.528, 17.734) (-19.3, -29.262, 20.738) (-19.3, -32.266, 22.472) (-19.3, -34, 22.7) (-19.3, -35.734, 22.472) and 18 more like them, air at (-21.7, -27.915, 17.631) (-21.7, -29.545, 20.455) (-21.7, -32.369, 22.085) (-21.7, -34, 22.3) (-21.7, -35.631, 22.085) (-21.7, -38.455, 20.455) (-21.7, -40.085, 17.631) (-19.3, -27.915, 17.631) (-19.3, -29.545, 20.455) (-19.3, -32.369, 22.085) (-19.3, -34, 22.3) (-19.3, -35.631, 22.085) and 18 more like them | The points lie 0.2 mm on either side of the round, and of the end of the room for the worm. |
| points: length of the worm's seats in the top half | top: material at (-21.7, -34, 25) (21.7, -34, 25) (-29.3, -34, 25) (29.3, -34, 25), air at (-22.1, -34, 25) (22.1, -34, 25) (-28.9, -34, 25) (28.9, -34, 25) | The points lie 0.2 mm on either side of the ends. |
| holes: seat for the wheel's bearing in the top half | top: round holes along z at (0, 0, 22.2) (0, 0, 28.8), with only air 10.95 mm and only material 11.25 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: ring around the wheel's bearing in the top half | top: material at (13.8, 0, 22.2) (6.9, 11.951, 22.2) (-6.9, 11.951, 22.2) (-13.8, 0, 22.2) (-6.9, -11.951, 22.2) (6.9, -11.951, 22.2), air at (14.2, 0, 28.8) (12.5, 0, 21.8) (7.1, 12.298, 28.8) (6.25, 10.825, 21.8) (-7.1, 12.298, 28.8) (-6.25, 10.825, 21.8) (-14.2, 0, 28.8) (-12.5, 0, 21.8) (-7.1, -12.298, 28.8) (-6.25, -10.825, 21.8) (7.1, -12.298, 28.8) (6.25, -10.825, 21.8) | The points lie 0.2 mm on either side of the ring and of its end. |
| points: room for the wheel in the top half | top: material at (27.7, 0, 24) (23.989, 13.85, 24) (13.85, 23.989, 24) (0, 27.7, 24) (-13.85, 23.989, 24) (-23.989, 13.85, 24) (-27.7, 0, 24), air at (27.3, 0, 24) (23.642, 13.65, 24) (13.65, 23.642, 24) (0, 27.3, 24) (-13.65, 23.642, 24) (-23.642, 13.65, 24) (-27.3, 0, 24) | The points lie 0.2 mm on either side of the round. |
| line: end of the wheel's room in the top half | top from 0, 20, -10 to 0, 20, 42: 3 material, after 39 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: screw holes of the top half | top: round holes along z at (-26, -51.5, 16.2) (26, -51.5, 16.2) (-26, 26, 16.2) (26, 26, 16.2) (-26, -51.5, 27.4) (26, -51.5, 27.4) (-26, 26, 27.4) (26, 26, 27.4), with only air 2.05 mm and only material 2.35 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: closed end of the box at -x | bottom: material at (-30, -34, 15.8) (-31.8, -34, 15.8) | The points lie on the axis of the worm, just below the split. |
| line: floor under the wheel's shaft | bottom from 0, 0, -5 to 0, 0, 20: 3 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| holes: way of the wheel's shaft | top: round holes along z at (0, 0, 29.2) (0, 0, 31.8), with only air 4.35 mm and only material 4.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: room for screw heads | top: round holes along z at (-26, -51.5, 27.8) (26, -51.5, 27.8) (-26, 26, 27.8) (26, 26, 27.8) (-26, -51.5, 31.8) (26, -51.5, 31.8) (-26, 26, 31.8) (26, 26, 31.8), with only air 3.85 mm and only material 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: depth of nut pocket 1 | bottom from -23.1, -51.5, -5 to -23.1, -51.5, 20: 12.6 material, after 8.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of nut pocket 2 | bottom from 28.9, -51.5, -5 to 28.9, -51.5, 20: 12.6 material, after 8.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of nut pocket 3 | bottom from -23.1, 26, -5 to -23.1, 26, 20: 12.6 material, after 8.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: depth of nut pocket 4 | bottom from 28.9, 26, -5 to 28.9, 26, 20: 12.6 material, after 8.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: nut pockets | bottom: material at (-21.64, -51.5, 1.7) (-23.82, -47.724, 1.7) (-28.18, -47.724, 1.7) (-30.36, -51.5, 1.7) (-28.18, -55.276, 1.7) (-23.82, -55.276, 1.7) (30.36, -51.5, 1.7) (28.18, -47.724, 1.7) (23.82, -47.724, 1.7) (21.64, -51.5, 1.7) (23.82, -55.276, 1.7) (28.18, -55.276, 1.7) and 12 more like them, air at (-22.6, -51.5, 1.7) (-23.596, -49.096, 1.7) (-26, -48.1, 1.7) (-28.404, -49.096, 1.7) (-29.4, -51.5, 1.7) (-28.404, -53.904, 1.7) (-26, -54.9, 1.7) (-23.596, -53.904, 1.7) (29.4, -51.5, 1.7) (28.404, -49.096, 1.7) (26, -48.1, 1.7) (23.596, -49.096, 1.7) and 20 more like them | A pocket may point in any direction. The points lie 0.2 mm inside its flat sides and 0.2 mm outside its corners. |
| gap: teeth of worm and wheel | 0.08 to 0.25 mm between worm and wheel | The slack of 0.4 mm along the circle leaves 0.19 mm on each side when the wheel stands in the middle. Flat pieces may cost 0.05 mm on each part. |
| free: one turn of the worm | at least 0.05 mm between worm and wheel, worm and bottom, worm and top, wheel and bottom, wheel and top all the way | One turn of the worm moves the wheel by one of its 24 teeth. The least gap is the one between the teeth. |
| blocked: wheel cannot turn alone | worm and wheel stop each other: 2° alone, -2° alone | The slack lets the wheel turn by about 1°. |
| overhang: bottom | at most 130 mm² of bottom hangs more than 50° from upright | Only the roofs of the four nut pockets hang over, 30 mm² each. A hole in the middle of each lets the printer bridge the rest. |
| overhang: top | at most 150 mm² of top hangs more than 50° from upright | Upside down, only the roofs of the four rooms for screw heads hang over, 35 mm² each. |

</details>

### File handle with a soft pad

`tool-grip`

A handle for a file, thicker in the middle and slightly bent, so that it fills the hand. The printer lays a soft material into the front of it, so the pad has to fit into the handle without any gap and must not peel off.

- 120 mm long. Every level cut through handle and pad together is an ellipse
- The ellipse is 24 mm along x and 20 mm along y at both ends, and 34 x 26 mm halfway up. Seen from the front and from the side, each half of the width follows one arc through these three sizes, measured from the middle of the ellipse
- The middle of the ellipse lies on an arc too: at y = 0 at both ends and at y = 5 halfway up. It never leaves x = 0
- Both ends are flat, and their edges are rounded with a 3 mm radius
- Seen straight from the front, the pad is a rounded rectangle, 20 mm wide, from z = 20 to 100, with corners of 6 mm radius. Its edges go straight back along y
- The pad is 3 mm thick, measured square to the surface everywhere. Its front is the surface of the handle
- The lower 1.2 mm of these 3 mm reach 1 mm further on all sides, seen from the front, so that the handle holds the pad
- Hole for the file from the lower end, 8 mm across and 70 mm deep with a flat end, straight up around x = 0 and y = 2

**Placement.** Standing on its lower end at z = 0, front toward -y.

**What it does.** Prints in two materials at once: the two pieces share their faces, with no gap and no overlap.

**Deliver.** A folder with `body.stl`, `pad.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `pad` prints as placed, with supports none, because both pieces print together.

<details><summary>16 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: body | 1 separate body in body | A count has no tolerance. |
| bodies: pad | 1 separate body in pad | A count has no tolerance. |
| tunnels: body | 0 ways through body | A count has no tolerance. |
| tunnels: pad | 0 ways through pad | A count has no tolerance. |
| volume: body | body of 60250 to 61467 mm³ | 1% covers flat pieces and the rounding at the ends, which is worked out for a straight wall. |
| volume: pad | pad of 5214 to 5320 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| seam: pad in the body | pad lies against body within 0.12 mm, apart from 1574 to 1705 mm² of its surface, and they do not overlap | Only the front of the pad is open. Flat pieces may cost 0.05 mm on each part, and 4% covers the places that the checker happens to look at. |
| points: surface of the body | body: material at (12.885, -1.228, 10.018) (12.887, 4.299, 10.035) (9.448, 9.103, 10.042) (3.462, 11.891, 10.043) (-3.462, 11.891, 10.043) (-9.448, 9.103, 10.042) (-12.887, 4.299, 10.035) (-12.885, -1.228, 10.018) (15.398, 0.972, 35.009) (15.399, 7.302, 35.018) (11.289, 12.804, 35.021) (4.136, 15.997, 35.022) and 28 more like them, air at (13.263, -1.353, 9.982) (13.261, 4.423, 9.965) (9.694, 9.408, 9.958) (3.544, 12.272, 9.957) (-3.544, 12.272, 9.957) (-9.694, 9.408, 9.958) (-13.261, 4.423, 9.965) (-13.263, -1.353, 9.982) (15.776, 0.841, 34.991) (15.775, 7.432, 34.982) (11.532, 13.119, 34.979) (4.217, 16.387, 34.978) and 28 more like them | The points lie 0.2 mm on either side of the surface. |
| points: front above and below the pad | body: material at (-8.405, -6.817, 7.998) (0, -9.297, 7.988) (8.405, -6.817, 7.998) (-9.014, -6.305, 14.998) (0, -8.919, 14.99) (9.014, -6.305, 14.998) (-9.014, -6.305, 105) (0, -8.919, 105) (9.014, -6.305, 105) (-8.405, -6.817, 112) (0, -9.297, 112) (8.405, -6.817, 112), air at (-8.63, -7.148, 8.002) (0, -9.697, 8.012) (8.63, -7.148, 8.002) (-9.236, -6.637, 15.002) (0, -9.318, 15.01) (9.236, -6.637, 15.002) (-9.236, -6.637, 105) (0, -9.318, 105) (9.236, -6.637, 105) (-8.63, -7.148, 112) (0, -9.697, 112) (8.63, -7.148, 112) | The points lie 0.2 mm on either side of the surface. |
| points: rounded ends | body: material at (0, -8.838, 1.084) (8.183, -6, 1.019) (11.269, 0.415, 0.869) (7.994, 6.688, 0.793) (0, 9.402, 0.787) (-7.994, 6.688, 0.793) (-11.269, 0.415, 0.869) (-8.183, -6, 1.019) (0, -8.838, 118.9) (8.183, -6, 119) (11.269, 0.415, 119.1) (7.994, 6.688, 119.2) and 4 more like them, air at (0, -9.13, 0.81) (8.363, -6.218, 0.736) (11.528, 0.415, 0.564) (8.151, 6.878, 0.478) (0, 9.647, 0.471) (-8.151, 6.878, 0.478) (-11.528, 0.415, 0.564) (-8.363, -6.218, 0.736) (0, -9.13, 119.2) (8.363, -6.218, 119.3) (11.528, 0.415, 119.4) (8.151, 6.878, 119.5) and 4 more like them | The points lie 0.2 mm on either side of the round, halfway along it. |
| line: length | body from 0, -4, -10 to 0, -4, 130: 120 material, after 10 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: pad | pad: material at (0, -7.8, 60) (0, -6.5, 60) (0, -5.2, 60) (0, -8.474, 25) (0, -7.173, 25) (0, -5.872, 25) (0, -8.474, 95) (0, -7.173, 95) (0, -5.872, 95) (-8.5, -6.176, 40) (-8.5, -4.726, 40) (-8.5, -3.243, 40) and 21 more like them, air at (0, -8.2, 60) (0, -4.8, 60) (0, -8.875, 25) (0, -5.472, 25) (0, -8.875, 95) (0, -5.472, 95) (-8.5, -6.617, 40) (-8.5, -2.778, 40) (8.5, -6.617, 40) (8.5, -2.778, 40) (-8.5, -6.617, 80) (-8.5, -2.778, 80) and 10 more like them | The points lie 0.2 mm on either side of the front and of the back of the pad. |
| points: edge of the pad | pad: material at (9.8, -5.483, 30) (-9.8, -5.483, 30) (9.8, -5.306, 50) (-9.8, -5.306, 50) (9.8, -5.306, 70) (-9.8, -5.306, 70) (9.8, -5.483, 90) (-9.8, -5.483, 90) (0, -8.573, 20.2) (0, -8.573, 99.8) (8.101, -6.593, 98.101) (8.101, -6.593, 21.899) and 16 more like them, air at (10.2, -5.22, 30) (-10.2, -5.22, 30) (10.2, -5.075, 50) (-10.2, -5.075, 50) (10.2, -5.075, 70) (-10.2, -5.075, 70) (10.2, -5.22, 90) (-10.2, -5.22, 90) (0, -8.591, 19.8) (0, -8.591, 100.2) (8.384, -6.449, 98.384) (8.384, -6.449, 21.616) and 16 more like them | The points lie 0.2 mm on either side of the edge, near its front and just above the wider part. |
| points: wider part of the pad | pad: material at (10.8, -2.568, 30) (-10.8, -2.568, 30) (10.8, -2.612, 50) (-10.8, -2.612, 50) (10.8, -2.612, 70) (-10.8, -2.612, 70) (10.8, -2.568, 90) (-10.8, -2.568, 90) (0, -6.916, 19.2) (0, -6.916, 100.8) (8.808, -4.193, 98.808) (8.808, -4.193, 21.192) and 16 more like them, air at (10.8, -3.111, 30) (-10.8, -3.111, 30) (10.8, -3.115, 50) (-10.8, -3.115, 50) (10.8, -3.115, 70) (-10.8, -3.115, 70) (10.8, -3.111, 90) (-10.8, -3.111, 90) (0, -7.316, 19.2) (0, -7.316, 100.8) (8.808, -4.679, 98.808) (8.808, -4.679, 21.192) and 30 more like them | The points lie 0.2 mm on either side of each face of the part that reaches further. |
| holes: hole for the file | body: round holes along z at (0, 2, 0.3) (0, 2, 35) (0, 2, 69.7), with only air 3.85 mm and only material 4.15 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| line: depth of the hole | body from 0, 3, -5 to 0, 3, 130: 50 material, after 75 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |

</details>

### Housing with a domed top for an air sensor

`sensor-housing`

A small housing with a gently domed top for an air sensor on a shelf. Air goes in through slots in the dome, the circuit board hangs on four posts inside, and a bottom plate clicks in with four springy tongues.

- Housing 90 x 60 mm, upright edges with a 12 mm radius, open below. The top is part of a ball with a 150 mm radius and is 40 mm tall in the middle
- The edge between the walls and the dome is rounded with a 6 mm radius all around
- Walls, dome and rounded edge are 2 mm thick everywhere, measured square to the surface
- Seven slots 2.5 mm wide and 30 mm long in all, with round ends, straight up through the dome. They run along y, 5 mm apart from middle to middle, the middle one at x = 0
- Four round posts 7 mm across hang from the inside of the dome down to z = 6, where they end flat, at x = -32 and 32 and y = -18 and 18. Screw holes from below, 2.5 mm across and 10 mm deep with a flat end
- Four windows straight through the long walls, 8.6 mm wide, from z = 13.8 to 18, with their middles at x = -20 and 20
- Bottom plate with the outline of the housing, 2.4 mm thick, and on it a raised field 85.4 x 55.4 mm, 1.6 mm tall, corners with a 9.7 mm radius
- Four tongues stand along the edge of the plate, one behind each window: 8 mm wide and 1.4 mm thick, their outside flush with the raised field, up to z = 17.5
- A hook as wide as the tongue on the outside of each one, reaching out 1.5 mm. Its underside is flat at z = 14, its outside upright up to z = 15, and then slants straight back to the tongue at z = 17.5

**Placement.** As closed, with the middle at x = y = 0 and the long side along x. The housing stands on z = 0, and the bottom plate lies 0.2 mm below it, from z = -2.6 to -0.2.

**What it does.** The hooks hold the bottom plate in the windows until someone presses them in from outside. The tongues have room to bend by 1.4 mm.

**Deliver.** A folder with `housing.stl`, `plate.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `housing` prints as placed, with supports under the dome. `plate` prints as placed, without supports.

<details><summary>49 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: housing | 1 separate body in housing | A count has no tolerance. |
| bodies: plate | 1 separate body in plate | A count has no tolerance. |
| tunnels: housing | 11 ways through housing | Seven slots and four windows. The open underside is no way through on its own. |
| tunnels: plate | 0 ways through plate | A count has no tolerance. |
| bounds: housing | housing from -45, -30, 0 to 45, 30, 40 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: plate | plate from -45, -30, -2.6 to 45, 30, 17.5 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: housing | housing of 29931 to 30536 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: plate | plate of 20724 to 21143 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| points: dome | housing: material at (0, 25, 37.699) (0, 25, 36.065) (20, 0, 38.459) (20, 0, 36.844) (-20, 10, 38.122) (-20, 10, 36.503) (28, 20, 35.795) (28, 20, 34.15) (-35, 0, 35.654) (-35, 0, 34.008) (-28, -22, 35.506) (-28, -22, 33.858) and 4 more like them, air at (0, 25, 38.105) (0, 25, 35.652) (20, 0, 38.862) (20, 0, 36.441) (-20, 10, 38.526) (-20, 10, 36.099) (28, 20, 36.205) (28, 20, 33.739) (-35, 0, 36.065) (-35, 0, 33.596) (-28, -22, 35.918) (-28, -22, 33.446) and 4 more like them | The points lie 0.2 mm on either side of the outside and of the inside. |
| points: rounded edge | housing: material at (0, 29.447, 33.979) (0, 28.43, 35.73) (0, 26.873, 37.024) (-20.281, 29.447, 32.544) (-20.527, 28.43, 34.277) (-20.71, 26.873, 35.558) (44.498, 0, 30.465) (43.623, 0, 32.12) (42.267, 0, 33.41) (41.236, 26.039, 29.122) (40.727, 25.351, 30.751) (39.867, 24.351, 32.034) and 42 more like them, air at (0, 29.822, 34.117) (0, 28.735, 35.988) (0, 27.071, 37.372) (-20.3, 29.822, 32.68) (-20.564, 28.735, 34.532) (-20.759, 27.071, 35.902) (44.877, 0, 30.593) (43.942, 0, 32.362) (42.493, 0, 33.741) (41.512, 26.3, 29.247) (40.967, 25.566, 30.988) (40.048, 24.496, 32.36) and 42 more like them | The points lie 0.2 mm on either side of the outside and of the inside. |
| line: walls along x | housing from -50, 5, 10 to 50, 5, 10: 2 material, 86 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: walls along y | housing from 0, -35, 10 to 0, 35, 10: 2 material, 56 air, 2 material, after 5 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: upright edges | housing: material at (40.212, 25.212, 2) (41.344, 26.344, 2) (40.212, 25.212, 20) (41.344, 26.344, 20) (40.212, -25.212, 2) (41.344, -26.344, 2) (40.212, -25.212, 20) (41.344, -26.344, 20) (-40.212, 25.212, 2) (-41.344, 26.344, 2) (-40.212, 25.212, 20) (-41.344, 26.344, 20) and 4 more like them, air at (39.93, 24.93, 2) (41.627, 26.627, 2) (39.93, 24.93, 20) (41.627, 26.627, 20) (39.93, -24.93, 2) (41.627, -26.627, 2) (39.93, -24.93, 20) (41.627, -26.627, 20) (-39.93, 24.93, 2) (-41.627, 26.627, 2) (-39.93, 24.93, 20) (-41.627, 26.627, 20) and 4 more like them | The points lie 0.2 mm on either side of the outside and of the inside, halfway around each edge. |
| points: slots | housing: material at (-13.55, 0, 38.383) (-16.45, 0, 38.089) (-13.55, 13, 37.812) (-16.45, -13, 37.517) (-15, 15.2, 37.462) (-15, -15.2, 37.462) (-8.55, 0, 38.754) (-11.45, 0, 38.559) (-8.55, 13, 38.185) (-11.45, -13, 37.99) (-10, 15.2, 37.885) (-10, -15.2, 37.885) and 30 more like them, air at (-13.95, 0, 39.149) (-13.95, 0, 38.346) (-13.95, 0, 37.542) (-16.05, 0, 38.938) (-16.05, 0, 38.133) (-16.05, 0, 37.328) (-13.95, 13, 38.581) (-13.95, 13, 37.775) (-13.95, 13, 36.968) (-16.05, -13, 38.369) (-16.05, -13, 37.562) (-16.05, -13, 36.754) and 114 more like them | The points lie 0.2 mm on either side of the edges. |
| points: round ends of the slots | housing: material at (-13.975, 14.775, 37.606) (-13.975, -14.775, 37.606) (-16.025, 14.775, 37.397) (-16.025, -14.775, 37.397) (-8.975, 14.775, 37.994) (-8.975, -14.775, 37.994) (-11.025, 14.775, 37.855) (-11.025, -14.775, 37.855) (-3.975, 14.775, 38.212) (-3.975, -14.775, 38.212) (-6.025, 14.775, 38.143) (-6.025, -14.775, 38.143) and 16 more like them, air at (-14.258, 14.492, 37.607) (-14.258, -14.492, 37.607) (-15.742, 14.492, 37.456) (-15.742, -14.492, 37.456) (-9.258, 14.492, 38.004) (-9.258, -14.492, 38.004) (-10.742, 14.492, 37.904) (-10.742, -14.492, 37.904) (-4.258, 14.492, 38.232) (-4.258, -14.492, 38.232) (-5.742, 14.492, 38.182) (-5.742, -14.492, 38.182) and 16 more like them | The points lie 0.2 mm on either side of the round, halfway to the straight sides. |
| posts: posts | housing: round posts along z at (-32, -18, 6.2) (-32, 18, 6.2) (32, -18, 6.2) (32, 18, 6.2) (-32, -18, 20) (-32, 18, 20) (32, -18, 20) (32, 18, 20) (-32, -18, 31) (-32, 18, 31) (32, -18, 31) (32, 18, 31), with only material 3.35 mm and only air 3.65 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| holes: screw holes | housing: round holes along z at (-32, -18, 6.2) (-32, 18, 6.2) (32, -18, 6.2) (32, 18, 6.2) (-32, -18, 11) (-32, 18, 11) (32, -18, 11) (32, 18, 11) (-32, -18, 15.8) (-32, 18, 15.8) (32, -18, 15.8) (32, 18, 15.8), with only air 1.1 mm and only material 1.4 mm from the middle | The circles lie 0.15 mm on either side of the edge. Flat pieces cost up to 0.05 mm of that, so the edge is within 0.2 mm of its place all around. |
| points: ends of the posts and of their holes | housing: material at (-29.6, -18, 6.2) (-32, -18, 16.2) (-29.6, 18, 6.2) (-32, 18, 16.2) (34.4, -18, 6.2) (32, -18, 16.2) (34.4, 18, 6.2) (32, 18, 16.2), air at (-29.6, -18, 5.8) (-32, -18, 15.8) (-29.6, 18, 5.8) (-32, 18, 15.8) (34.4, -18, 5.8) (32, -18, 15.8) (34.4, 18, 5.8) (32, 18, 15.8) | The points lie 0.2 mm on either side of each flat end. |
| line: windows at y = -29 | housing from -50, -29, 16 to 50, -29, 16: 13.496 material, 8.6 air, 31.4 material, 8.6 air, 13.496 material, after 12.204 of air, within 0.15 | The line enters the rounded edges at a slant, where flat pieces cost up to 0.13 mm. |
| line: windows at y = 29 | housing from -50, 29, 16 to 50, 29, 16: 13.496 material, 8.6 air, 31.4 material, 8.6 air, 13.496 material, after 12.204 of air, within 0.15 | The line enters the rounded edges at a slant, where flat pieces cost up to 0.13 mm. |
| points: lower and upper ends of the windows | housing: material at (-24, -29, 13.6) (-24, -29, 18.2) (-16, -29, 13.6) (-16, -29, 18.2) (16, -29, 13.6) (16, -29, 18.2) (24, -29, 13.6) (24, -29, 18.2) (-24, 29, 13.6) (-24, 29, 18.2) (-16, 29, 13.6) (-16, 29, 18.2) and 4 more like them, air at (-24, -28.2, 14) (-24, -28.2, 17.8) (-24, -29.8, 14) (-24, -29.8, 17.8) (-16, -28.2, 14) (-16, -28.2, 17.8) (-16, -29.8, 14) (-16, -29.8, 17.8) (16, -28.2, 14) (16, -28.2, 17.8) (16, -29.8, 14) (16, -29.8, 17.8) and 20 more like them | The points lie 0.2 mm on either side of each end. |
| line: plate along z | plate from 0, 0, -10 to 0, 0, 10: 4 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: corners of the bottom plate | plate: material at (-44.088, -22.036, -1.4) (-41.344, -26.344, -1.4) (-37.036, -29.088, -1.4) (44.088, -22.036, -1.4) (41.344, -26.344, -1.4) (37.036, -29.088, -1.4) (-44.088, 22.036, -1.4) (-41.344, 26.344, -1.4) (-37.036, 29.088, -1.4) (44.088, 22.036, -1.4) (41.344, 26.344, -1.4) (37.036, 29.088, -1.4), air at (-44.464, -22.173, -1.4) (-41.627, -26.627, -1.4) (-37.173, -29.464, -1.4) (44.464, -22.173, -1.4) (41.627, -26.627, -1.4) (37.173, -29.464, -1.4) (-44.464, 22.173, -1.4) (-41.627, 26.627, -1.4) (-37.173, 29.464, -1.4) (44.464, 22.173, -1.4) (41.627, 26.627, -1.4) (37.173, 29.464, -1.4) | The points lie 0.2 mm on either side of each round. |
| line: raised field along x | plate from -50, 0, 1 to 50, 0, 1: 85.4 material, after 7.3 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: raised field along y | plate from 0, -35, 1 to 0, 35, 1: 55.4 material, after 7.3 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: edge of the plate | plate from 44, 0, -10 to 44, 0, 10: 2.4 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| points: corners of the raised field | plate: material at (39.718, 24.718, 1) (39.718, -24.718, 1) (-39.718, 24.718, 1) (-39.718, -24.718, 1), air at (40, 25, 1) (40, -25, 1) (-40, 25, 1) (-40, -25, 1) | The points lie 0.2 mm on either side of each round. |
| line: tongues at x = -20 | plate from -20, -35, 8 to -20, 35, 8: 1.4 material, 52.6 air, 1.4 material, after 7.3 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hooks at x = -20 | plate from -20, -35, 14.5 to -20, 35, 14.5: 2.9 material, 52.6 air, 2.9 material, after 5.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slant of the hooks at x = -20 | plate from -20, -35, 16.25 to -20, 35, 16.25: 2.15 material, 52.6 air, 2.15 material, after 6.55 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: tongues at x = 20 | plate from 20, -35, 8 to 20, 35, 8: 1.4 material, 52.6 air, 1.4 material, after 7.3 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hooks at x = 20 | plate from 20, -35, 14.5 to 20, 35, 14.5: 2.9 material, 52.6 air, 2.9 material, after 5.8 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slant of the hooks at x = 20 | plate from 20, -35, 16.25 to 20, 35, 16.25: 2.15 material, 52.6 air, 2.15 material, after 6.55 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: width of the tongues at y = -27 | plate from -50, -27, 8 to 50, -27, 8: 8 material, 32 air, 8 material, after 26 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: width of the hooks at y = -28.5 | plate from -50, -28.5, 14.5 to 50, -28.5, 14.5: 8 material, 32 air, 8 material, after 26 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: width of the tongues at y = 27 | plate from -50, 27, 8 to 50, 27, 8: 8 material, 32 air, 8 material, after 26 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: width of the hooks at y = 28.5 | plate from -50, 28.5, 14.5 to 50, 28.5, 14.5: 8 material, 32 air, 8 material, after 26 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the hook at -20, -28.4 | plate from -20, -28.4, 5 to -20, -28.4, 25: 2.333 material, after 9 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the tongue at -20, -27 | plate from -20, -27, -10 to -20, -27, 25: 20.1 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the hook at 20, -28.4 | plate from 20, -28.4, 5 to 20, -28.4, 25: 2.333 material, after 9 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the tongue at 20, -27 | plate from 20, -27, -10 to 20, -27, 25: 20.1 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the hook at -20, 28.4 | plate from -20, 28.4, 5 to -20, 28.4, 25: 2.333 material, after 9 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the tongue at -20, 27 | plate from -20, 27, -10 to -20, 27, 25: 20.1 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the hook at 20, 28.4 | plate from 20, 28.4, 5 to 20, 28.4, 25: 2.333 material, after 9 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: height of the tongue at 20, 27 | plate from 20, 27, -10 to 20, 27, 25: 20.1 material, after 7.4 of air, within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: plate in the housing | 0.12 to 0.25 mm between housing and plate | The drawn gap is 0.2 mm below the housing and under the hooks, and 0.3 mm beside them. Below 0.12 mm the parts stick, above 0.25 mm the plate rattles. |
| blocked: plate holds | housing and plate stop each other: 1 mm down, 1 mm up, 1 mm along x, 1 mm along y | No gap in the request is wider than 0.3 mm, so 1 mm always meets the housing. The hooks reach 1.2 mm into the windows. |
| overhang: plate | at most 52 mm² of plate hangs more than 50° from upright | The four hooks hang over by 1.5 x 8 mm each, 48 mm² together, which is short enough to print. |
| starts: plate | only these layers of plate start in the air: 4 patches, 16.5 to 16.7 mm above the bed and at most 8.3 mm long | Each hook starts with a flat ledge that the tongue holds along its whole width of 8 mm. It reaches out 1.5 mm, which is short enough to print. |

</details>
