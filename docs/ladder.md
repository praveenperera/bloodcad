# The ladder

31 parts that decide whether BloodCAD can make complex things. They were chosen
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

`node test.ts` builds a reference model of each part with brepjs 20.32.3 and checks that
it meets every fact. It also builds wrong versions, such as one with a missing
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
- Right-hand thread on the neck: 4 mm rise per turn, 2.5 turns between z = 37 and 50, 1.5 mm tall. The ridge is 2.6 mm wide at the neck and 0.8 mm at its crest
- Lid 64 mm across, from z = 37.4 to 53.4, its top 3 mm thick
- Inside of the lid 56 mm across, with a matching ridge that points inward. It has the same shape and also 2.5 turns, from the open end of the lid to its top

**Placement.** Both parts as they sit when closed: axis along z through x = y = 0, underside of the jar at z = 0, 0.4 mm of air between the rim of the jar and the lid. The thread may start at any angle.

**What it does.** The lid screws off with about two and a half turns to the left. It cannot be pulled off, and there is at least 0.25 mm of air all around the thread.

**Deliver.** A folder with `jar.stl`, `lid.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `jar` prints as placed, without supports. `lid` prints with -z up.

The request leaves the start of the thread open, so the checker first turns the lid to where it has the most room.

<details><summary>25 facts</summary>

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
| thread: jar | jar: a right-hand ridge that rises 4 mm per turn and is 1.7 mm wide at 26.75 mm from the middle, between z = 39.5 and 47.5, within 0.2 | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. The ends of the ridge are left out, since they may stop short or run out slowly. |
| thread: lid | lid: a right-hand ridge that rises 4 mm per turn and is 1.7 mm wide at 27.25 mm from the middle, between z = 41.5 and 48, within 0.2 | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. The ends of the ridge are left out, since they may stop short or run out slowly. |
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
- Right-hand thread on the post between z = 17 and 30: 3 mm rise per turn, 3 turns, 1.2 mm tall. The ridge is 2 mm wide at its foot and 0.6 mm at its crest
- Ring 40 mm across, from z = 17 to 38. Inside, it is 30.6 mm across up to z = 31, with a matching ridge that points inward. It has the same shape and also 3 turns
- Above that, the inside of the ring follows the ball at a distance of 0.3 mm up to z = 36, and goes straight up from there

**Placement.** Axis along z through x = y = 0, foot on z = 0, stem upright, one screw hole on the +x axis. The thread may start at any angle.

**What it does.** With the ring loose the ball tilts by 20° to any side. Less than half a turn clamps it. The ring holds the ball, and the thread holds the ring.

**Deliver.** A folder with `base.stl`, `ball.stl`, `ring.stl`, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.

**Printing.** `ring` prints with -z up, without supports.

The request leaves the start of the thread open, so the checker first turns the ring to where it has the most room.

<details><summary>37 facts</summary>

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
| thread: base | base: a right-hand ridge that rises 3 mm per turn and is 1.3 mm wide at 14.4 mm from the middle, between z = 20.2 and 26.8, within 0.2 | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. The ends of the ridge are left out, since they may stop short or run out slowly. |
| thread: ring | ring: a right-hand ridge that rises 3 mm per turn and is 1.3 mm wide at 14.7 mm from the middle, between z = 21.7 and 28.3, within 0.2 | Flat pieces cost up to 0.06 mm on each slanted side. The rest allows for a ridge that is not quite even. The ends of the ridge are left out, since they may stop short or run out slowly. |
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
