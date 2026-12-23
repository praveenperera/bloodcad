# The ladder

30 parts that decide whether BloodCAD can make complex things. They were chosen
before the features they need, so they show what is missing as well as what works.
Each part has a request in plain words, its sizes, and facts that a finished
part must meet. All sizes are in millimeters.

Nothing here says how to model a part. The facts only look at the finished mesh,
so any way of building it is fine.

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

Every part has to pass three more facts:

- **closed**: every edge joins exactly two triangles that face the same way
- **clean**: no surfaces overlap or are inside out. Stretches up to 0.02 mm are
  allowed for rounding
- **fits the printer**: at most 256 mm in each direction, the size of the bed

## Checking the ladder

`node test.ts` builds a reference model of each part with brepjs 20.32.3 and checks that
it meets every fact. It also builds wrong versions, such as one with a missing
hole, and checks that exactly the facts that should notice do so. The volumes in
the facts are worked out from the sizes by hand and agree with the reference
meshes. `node test.ts --full` takes longer and looks closer. The reference meshes
are left in `out/ladder/` to compare with.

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

**Deliver.** One STL file.

<details><summary>9 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 5 ways through part | A count has no tolerance. |
| bounds: part | part from -40, -25, 0 to 40, 25, 5 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 17695 to 17837 mm³ | 0.4% covers curves cut into flat pieces. The four widened holes together are 1.7%, so leaving them out shows. |
| section: back half | part cut at z = 1: 3555 to 3627 mm², 1 outline, 5 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: two screw holes near the back | part from -45, 17, 1 to 45, 17, 1: 5.75 material, 4.5 air, 59.5 material, 4.5 air, 5.75 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: two screw holes near the front | part from -45, -17, 4.75 to 45, -17, 4.75: 3.75 material, 8.5 air, 55.5 material, 8.5 air, 3.75 material within 0.15 | The hole is 8.5 mm wide 0.25 mm below the front. 0.15 mm covers flat pieces on a cone, whose width changes twice as fast as its depth. |
| line: cable hole | part from 0, -30, 2.5 to 0, 30, 2.5: 15 material, 20 air, 15 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: rounded corners | part: material at (37.8, 22.8, 2.5) (-37.8, -22.8, 2.5), air at (39, 24, 2.5) (-39, 24, 2.5) (39, -24, 2.5) (-39, -24, 2.5) | The points lie 0.6 mm inside and 1.1 mm outside the rounding, far more than the 0.05 mm that flat pieces cost. |

</details>

### Shelf bracket with a brace

`shelf-bracket`

An angle bracket for a small shelf with a triangular brace in the corner. Two screws go into the wall and two into the shelf.

- Shelf side 60 mm long, wall side 70 mm tall, both 40 mm wide and 6 mm thick
- Brace 6 mm thick, in the middle of the width. It meets the shelf side 50 mm and the wall side 60 mm from the outer corner
- Four screw holes 5.5 mm across, 24 mm apart, 45 mm from the outer corner on the shelf side and 55 mm on the wall side

**Placement.** Outer corner along the y axis, shelf side along +x with its underside at z = 0, wall side along +z with its back at x = 0, middle of the width at y = 0.

**What it does.** Carries a shelf without the corner opening up. A screwdriver reaches every screw past the brace.

**Deliver.** One STL file.

<details><summary>11 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 4 ways through part | A count has no tolerance. |
| bounds: part | part from 0, -20, 0 to 60, 20, 70 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 35955 to 36681 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: middle | part cut at y = 0: 1913 to 1951 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: shelf side | part cut at z = 3: 2329 to 2376 mm², 1 outline, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: wall side | part cut at x = 3: 2725 to 2780 mm², 1 outline, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: brace thickness | part from 20, -25, 20 to 20, 25, 20: 6 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: shelf screw holes | part from 45, -25, 3 to 45, 25, 3: 5.25 material, 5.5 air, 18.5 material, 5.5 air, 5.25 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: wall screw holes | part from 3, -25, 55 to 3, 25, 55: 5.25 material, 5.5 air, 18.5 material, 5.5 air, 5.25 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| overhang: part | at most 60 mm² of part hangs more than 50° from upright | The tops of the sideways holes are short arches that print without support. Nothing else hangs. |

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

**Deliver.** One STL file.

<details><summary>11 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -60, -40, 0 to 60, 40, 30 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 53292 to 54368 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: compartments | part cut at z = 10: 1196 to 1220 mm², 1 outline, 6 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: above the dividers | part cut at z = 27: 776.2 to 791.8 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: three compartments | part from -65, 20, 10 to 65, 20, 10: 2 material, 37.6 air, 1.6 material, 37.6 air, 1.6 material, 37.6 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: two compartments | part from 20.5, -45, 10 to 20.5, 45, 10: 2 material, 37.2 air, 1.6 material, 37.2 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: floor | part from 30, 20, -5 to 30, 20, 35: 2.4 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: divider height | part from 30, 0, -5 to 30, 0, 35: 24 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Walls stand upright on a flat floor, so nothing hangs. 1 mm² covers slivers in the mesh. |

</details>

### Box for a circuit board

`electronics-box`

An open box for a circuit board. The board sits on four posts with screw holes. One end wall has a round hole for a cable gland, the other a slot for a flat plug.

- Outside 90 x 60 x 35 mm, walls and floor 2.5 mm
- Posts 8 mm across, 8 mm tall above the floor, 70 mm apart along the length and 40 mm across
- Screw holes 3 mm across and 7 mm deep from the top of each post
- Cable hole 12.5 mm across, its middle 20 mm above the table, in the middle of the end wall at +x
- Slot 14 mm wide and 8 mm tall, from 12 to 20 mm above the table, in the middle of the end wall at -x

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0, open at the top.

**What it does.** Holds a board level, with screws that do not come out at the bottom.

**Deliver.** One STL file.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 2 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -30, 0 to 45, 30, 35 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 37507 to 38265 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: posts | part cut at z = 7: 888.8 to 906.8 mm², 5 outlines, 5 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: below the screw holes | part cut at z = 3: 916.8 to 935.3 mm², 5 outlines, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: two posts | part from -50, 20, 7 to 50, 20, 7: 2.5 material, 3.5 air, 2.5 material, 3 air, 2.5 material, 62 air, 2.5 material, 3 air, 2.5 material, 3.5 air, 2.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: screw hole depth | part from 35, 20, -5 to 35, 20, 40: 3.5 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: cable hole | part from 43.75, -35, 20 to 43.75, 35, 20: 23.75 material, 12.5 air, 23.75 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slot width | part from -43.75, -35, 16 to -43.75, 35, 16: 23 material, 14 air, 23 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot height | part from -43.75, 0, -5 to -43.75, 0, 40: 12 material, 8 air, 15 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 80 mm² of part hangs more than 50° from upright | The flat top of the slot is 35 mm² and the arch of the cable hole 22 mm². Both are bridges that print without support. |

</details>

### Saddle clamp for a 25 mm pipe

`pipe-saddle`

A saddle that holds a 25 mm pipe against the wall: a half-round strap with a flat foot on each side and one screw through each foot.

- Strap opening with a 12.75 mm radius, strap 4 mm thick
- 20 mm wide
- Feet 4 mm thick, 62 mm from end to end
- One 5 mm screw hole in each foot, 50 mm apart

**Placement.** Wall at z = 0, pipe along y through x = z = 0, strap above it, width from y = -10 to 10.

**What it does.** Slides over a 25 mm pipe with 0.25 mm of room all around and holds it down.

**Deliver.** One STL file. The part prints with +y up.

<details><summary>10 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 2 ways through part | A count has no tolerance. |
| bounds: part | part from -31, -10, 0 to 31, 10, 16.75 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 5797 to 5914 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: through the strap | part cut at y = 5: 297.6 to 303.6 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: opening | part from -20, 0, 6 to 20, 0, 6: 4.388 material, 22.5 air, 4.388 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: strap at the top | part from 0, 0, -1 to 0, 0, 20: 4 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot | part from 25, 5, -2 to 25, 5, 10: 4 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole | part from -25, -15, 2 to -25, 15, 2: 7.5 material, 5 air, 7.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| overhang: part | at most 40 mm² of part hangs more than 50° from upright | Printed on its side, only the tops of the two screw holes hang, 14 mm² each. They are short arches. |

</details>

### Flanged hub with a nut pocket

`flanged-hub`

A round hub on a flange, with a hole for an M8 bolt through the middle, a six-sided pocket at the top that keeps the nut from turning, and six screw holes around the flange.

- Flange 40 mm across, 6 mm thick
- Hub 24 mm across, its top 26 mm above the table
- Bolt hole 8.4 mm across
- Nut pocket 13.3 mm between flat sides, 6.8 mm deep
- Six screw holes 3.4 mm across on a circle 32 mm across

**Placement.** Axis along z through x = y = 0, flange underside at z = 0. One screw hole lies on the +x axis. Two flat sides of the pocket face +x and -x.

**What it does.** Takes an M8 nut, 13 mm across, flush with the top. The bolt can be tightened without holding the nut.

**Deliver.** One STL file.

<details><summary>11 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 7 ways through part | A count has no tolerance. |
| bounds: part | part from -20, -20, 0 to 20, 20, 26 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 14013 to 14297 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: flange | part cut at z = 3: 1135 to 1158 mm², 1 outline, 7 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: hub | part cut at z = 12: 393 to 400.9 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: nut pocket | part cut at z = 23: 296.2 to 302.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: between the flat sides | part from -15, 0, 23 to 15, 0, 23: 5.35 material, 13.3 air, 5.35 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: between the corners | part from 0, -15, 23 to 0, 15, 23: 4.321 material, 15.358 air, 4.321 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: pocket depth | part from 5.5, 0, -2 to 5.5, 0, 30: 19.2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Every wall is upright and the pocket opens upward. 1 mm² covers slivers in the mesh. |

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

**Deliver.** A folder with `box.stl`, `lid.stl`. Lid prints with -z up.

<details><summary>15 facts</summary>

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
| gap: rim to wall | 0.12 to 0.25 mm between box and lid in this position | The drawn gap is 0.2 mm. Flat pieces in the corners may cost up to 0.05 mm on each part, and more than 0.25 mm would rattle. |
| free: lid lifts off | at least 0.04 mm between box and lid all the way | It starts 0.05 mm above the rim, because the closed lid touches the box. 0.04 mm leaves room for rounding in the file. |
| blocked: lid stays in place | box and lid stop each other: 0.5 mm along x, 0.5 mm along y, 0.2 mm down | The gap is 0.2 mm, so 0.5 mm sideways always meets the wall. The closed lid rests on the box, so 0.2 mm down does too. |
| overhang: box | at most 1 mm² of box hangs more than 50° from upright | Walls stand upright. 1 mm² covers slivers in the mesh. |
| overhang: lid | at most 1 mm² of lid hangs more than 50° from upright | The lid prints on its flat top, with the rim standing up. 1 mm² covers slivers in the mesh. |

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

**Deliver.** One STL file.

<details><summary>15 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 8 ways through part | A count has no tolerance. |
| bounds: part | part from -50, -32, 0 to 50, 32, 28 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 26465 to 26999 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: upright walls | part cut at z = 20: 603 to 615.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: floor | part cut at z = 1: 5375 to 5484 mm², 1 outline, 8 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: slots | part from -55, 0, 1 to 55, 0, 1: 22.896 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 4.5 material, 2.5 air, 22.896 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: slot length | part from 3.5, -40, 1 to 3.5, 40, 1: 18.646 material, 24 air, 18.646 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: rounded long edge | part from 0, 28, 4 to 0, 33, -1: 2 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: rounded end | part from 46, 0, 4 to 51, 0, -1: 2 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: upright corner | part from 40, 22, 15 to 49, 31, 15: 2 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: roundings | part: material at (48.5, 0, 1.5) (46, 28, 15), air at (49.5, 0, 0.5) (0, 31.5, 0.5) (48.5, 30.5, 15) | Each point is at least 0.3 mm from the true surface, more than flat pieces cost. |
| thin: part | at most 0.2% of the surface of part has less than 1.8 mm behind it | The walls are 2 mm. 1.8 mm leaves room for flat pieces on both sides, and 0.2% for edges of the slots. |
| overhang: part | at most 800 mm² of part hangs more than 60° from upright | The rounding on the bed hangs more than 60° from upright over the last 30° of its curve, 2.1 mm long, around 290 mm of edge. That is 610 mm², all within 0.6 mm of the bed, so it prints. Coarse flat pieces may each cover 18° and add up to 9° of the curve. No other face may hang. |
| bed: part | at least 4500 mm² of part on the bed | The flat underside inside the rounding is 92 x 56 mm less the slots, about 4,640 mm². |

</details>

### Tag with raised lettering

`name-tag`

A tag to hang on a storage box. It says BOX 8 in bold raised letters without serifs, readable from the front, with a hole at the left end for a string.

- Tag 70 x 24 mm, 3 mm thick, corners with a 4 mm radius
- Letters 12 mm tall and raised 1.2 mm, strokes 1.6 to 3 mm wide, not touching each other
- Hole 5 mm across, its middle 6 mm from the left end

**Placement.** Long side along x, middle at x = y = 0, back at z = 0. The text reads from -x to +x with its top toward +y, and its height is centered at y = 0. It lies between x = -24 and x = 32.

**What it does.** Can be read from the front and by touch, with the openings of B, O and 8 clear.

**Deliver.** One STL file.

<details><summary>9 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -35, -12, 0 to 35, 12, 4.2 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 5015 to 5325 mm³ | The letters add between 100 and 370 mm³, which depends on the typeface. 3% allows for all of that and nothing more. |
| section: tag | part cut at z = 1.5: 1630 to 1663 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: letters | part cut at z = 3.6: 94.5 to 325.5 mm², 4 outlines, 5 holes, with 2, 1, 0, 2 holes from left to right, y from -6 to 6 within 0.4 | Strokes of 1.6 to 3 mm give 95 to 325 mm² for these letters. B and 8 have two openings, O has one and X none, in any typeface that fits the request. Round letters may stand 0.4 mm above and below the straight ones. |
| line: string hole | part from -29, -15, 1.5 to -29, 15, 1.5: 9.5 material, 5 air, 9.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: text stays in its place | part: air at (-25, 0, 3.6) (33, 0, 3.6) (0, 8, 3.6) (0, -8, 3.6) | The points lie just outside the area given for the text. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |

</details>

### Round honeycomb grille

`honeycomb-grille`

A round grille for a fan with a honeycomb of six-sided holes and a solid edge around them.

- 90 mm across, 3 mm thick
- Holes 8 mm between flat sides, with 1.6 mm of material between neighbors
- One hole in the middle and three rings around it: 6, 12 and 18 holes

**Placement.** Middle at x = y = 0, underside at z = 0. A row of seven holes lies along the x axis, and each hole has flat sides facing +x and -x.

**What it does.** Lets air through and keeps fingers out.

**Deliver.** One STL file.

<details><summary>9 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 37 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -45, 0 to 45, 45, 3 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 12804 to 13062 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grille | part cut at z = 1.5: 4268 to 4354 mm², 1 outline, 37 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: middle row | part from -50, 0, 1.5 to 50, 0, 1.5: 12.2 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 12.2 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: row at 60° | part from -25, -43.301, 1.5 to 25, 43.301, 1.5: 12.2 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 1.6 material, 8 air, 12.2 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| thin: part | at most 0.2% of the surface of part has less than 1.5 mm behind it | The bars are 1.6 mm thick. 0.2% covers samples that fall on an edge. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |

</details>

### Knob with finger grooves

`scalloped-knob`

A turning knob for a shaft with one flat side. It has twelve shallow grooves around it for grip and a beveled top edge.

- 36 mm across, 14 mm tall
- Twelve grooves over the full height, each part of a circle with a 4 mm radius centered 19.5 mm from the axis
- Top edge of the 36 mm round beveled 1.5 mm at 45°
- Shaft hole from below, 10 mm deep, 6.2 mm across, with a flat side 1.6 mm from the axis

**Placement.** Axis along z through x = y = 0, underside at z = 0. One groove is centered on the +x axis and the flat side of the hole faces +x.

**What it does.** Turns a 6 mm shaft with a 4.5 mm flat without slipping.

**Deliver.** One STL file.

<details><summary>11 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| volume: part | part of 11745 to 11983 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grooves and shaft hole | part cut at z = 5: 834.5 to 851.4 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: above the shaft hole | part cut at z = 12: 858.8 to 876.2 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: through two grooves | part from -20, 0, 5 to 20, 0, 5: 12.4 material, 4.7 air, 13.9 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: shaft hole across the flat | part from 0, -20, 5 to 0, 20, 5: 12.4 material, 6.2 air, 12.4 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: material above the shaft | part from 0, 0, -2 to 0, 0, 16: 4 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: beveled edge | part from -19.319, -5.176, 13.25 to 19.319, 5.176, 13.25: 34.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: evenly spaced grooves | part: material at (16.904, 4.529, 5) (12.374, 12.374, 5) (4.529, 16.904, 5) (-4.529, 16.904, 5) (-12.374, 12.374, 5) (-16.904, 4.529, 5) (-16.904, -4.529, 5) (-12.374, -12.374, 5) (-4.529, -16.904, 5) (4.529, -16.904, 5) (12.374, -12.374, 5) (16.904, -4.529, 5), air at (16, 0, 5) (13.856, 8, 5) (8, 13.856, 5) (0, 16, 5) (-8, 13.856, 5) (-13.856, 8, 5) (-16, 0, 5) (-13.856, -8, 5) (-8, -13.856, 5) (0, -16, 5) (8, -13.856, 5) (13.856, -8, 5) | The points lie 0.5 mm from the true surface, more than flat pieces cost. |
| overhang: part | at most 32 mm² of part hangs more than 50° from upright | Only the ceiling of the shaft hole hangs, 26 mm². It is a 6 mm bridge. |

</details>

### Adapter between two hoses

`hose-adapter`

A straight connector that joins a wide hose to a narrow one. Each end has three barbs that let the hose slide on and hold it there. A collar in the middle stops both hoses.

- 56 mm long
- Wide end, z = 0 to 24: three barbs of 8 mm, each growing from 19 to 21 mm across toward the collar
- Collar, z = 24 to 32: from 21 to 29 mm across in the first 4 mm, then 29 mm for 4 mm
- Narrow end, z = 32 to 56: three barbs of 8 mm, each shrinking from 15 to 13 mm across away from the collar
- Bore 15 mm across up to z = 28, narrowing evenly to 9 mm at z = 34, then 9 mm to the end

**Placement.** Axis along z through x = y = 0, wide end at z = 0.

**What it does.** Water flows through without a leak. No wall is thinner than 2 mm.

**Deliver.** One STL file.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -14.5, -14.5, 0 to 14.5, 14.5, 56 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 8741 to 8917 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: wide end | part cut at z = 12: 133.3 to 141.6 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick. |
| section: collar | part cut at z = 30: 522.5 to 533.1 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: narrow end | part cut at z = 52: 87.611 to 93.03 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2.5 mm thick. |
| line: last wide barb | part from -20, 0, 23 to 20, 0, 23: 2.875 material, 15 air, 2.875 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: foot of a wide barb | part from -20, 0, 17 to 20, 0, 17: 2.125 material, 15 air, 2.125 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: first narrow barb | part from 0, -20, 33 to 0, 20, 33: 2.375 material, 10 air, 2.375 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| thin: part | at most 2% of the surface of part has less than 1.7 mm behind it | The thinnest wall is 2 mm and slopes a little. 2% covers the sharp tips of the barbs. |
| overhang: part | at most 100 mm² of part hangs more than 50° from upright | The two upper barbs start with a ledge 1 mm wide, 44 mm² each. That is one line of plastic, which prints without support. |

</details>

## Level 3. Threads, snap fits, ribs, hinges, swept bars and gears

### Jar with a screw lid

`screw-jar`

A small round jar with a screw lid for spices or screws. The lid turns on easily by hand and holds when I lift the jar by it.

- Jar 60 mm across and 50 mm tall, inside 47 mm across, floor 3 mm
- From z = 36 up, the jar narrows to a neck 52 mm across
- Right-hand thread on the neck: 4 mm rise per turn, 2.5 turns between z = 37 and 50, 1.5 mm tall. The ridge is 2.6 mm wide at the neck and 0.8 mm at its crest
- Lid 64 mm across, from z = 37.4 to 53.4, its top 3 mm thick
- Inside of the lid 56 mm across, with a matching ridge of the same shape that points inward, 1.5 mm tall

**Placement.** Both parts as they sit when closed: axis along z through x = y = 0, underside of the jar at z = 0, 0.4 mm of air between the rim of the jar and the lid. The thread may start at any angle.

**What it does.** The lid screws off with about two and a half turns to the left. It cannot be pulled off, and there is at least 0.25 mm of air all around the thread.

**Deliver.** A folder with `jar.stl`, `lid.stl`. Lid prints with -z up.

The request leaves the start of the thread open, so the checker first turns the lid to where it has the most room.

<details><summary>15 facts</summary>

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
| line: floor | jar from 5, 5, -5 to 5, 5, 55: 3 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: lid top | lid from 5, 5, 30 to 5, 5, 60: 3 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: thread, closed | 0.25 to 0.55 mm between jar and lid | The drawn sizes leave 0.4 mm at the rim and 0.5 mm at the thread. Less than 0.25 mm binds on most printers, and more than 0.55 mm is not a thread of this size. |
| free: lid unscrews | at least 0.25 mm between jar and lid all the way | The same room as in the closed lid, over three and a half turns. That is more than the thread is long, so the lid ends up free. |
| blocked: lid holds | jar and lid stop each other: 2 mm straight up, 1 mm down, a turn to the right | The ridges have at most 0.6 mm of play along the axis, so 2 mm without turning must meet the thread. The rim stops the lid after 0.4 mm. |
| overhang: jar | at most 900 mm² of jar hangs more than 50° from upright | The lower side of the ridge leans 59° from upright, 1.75 mm wide over 420 mm of thread, which is 740 mm². It is one line of plastic wide and prints well. The step to the neck faces up. |

</details>

### Cover that clips into a frame

`snap-cover`

A frame with two slots, and a cover with two springy arms that click through the slots. Small hooks at the ends of the arms hold the cover down until someone squeezes the arms together.

- Frame 60 x 30 x 8 mm
- Two slots straight through the frame, from 16.2 to 20.3 mm from the middle, 8.6 mm wide
- Cover plate 60 x 30 x 3 mm
- Two arms 2 mm thick and 8 mm wide, their outside 20 mm from the middle
- Hooks reach 1.5 mm further out than the arms. Their flat top lies 0.2 mm below the frame, their outside is upright for 2 mm and then slants back to the arm over 2 mm

**Placement.** Both parts as they sit when clipped in: middle at x = y = 0, long side along x, frame from z = 0 to 8, cover plate from z = 8.2 to 11.2, arms down to z = -4.2.

**What it does.** Stays closed when pulled, and comes out once the hooks have moved 1.3 mm inward. The slots leave the arms room for that.

**Deliver.** A folder with `frame.stl`, `cover.stl`. Cover prints with -z up.

<details><summary>17 facts</summary>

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
| line: slots | frame from -35, 0, 4 to 35, 0, 4: 9.7 material, 4.1 air, 32.4 material, 4.1 air, 9.7 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: slot width | frame from 18, -20, 4 to 18, 20, 4: 10.7 material, 8.6 air, 10.7 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arms | cover from -35, 0, 4 to 35, 0, 4: 2 material, 36 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: arm width | cover from 19, -20, 4 to 19, 20, 4: 8 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: hooks | cover from -35, 0, -1 to 35, 0, -1: 3.5 material, 36 air, 3.5 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: cover in frame | 0.12 to 0.3 mm between frame and cover | The drawn gap is 0.2 mm above and below the frame and 0.3 mm around the arms. Below 0.12 mm the parts stick, above 0.3 mm the cover rattles. |
| blocked: cover holds | frame and cover stop each other: 1 mm up, 1 mm down, 1 mm along x, 1 mm along y | No gap in the request is wider than 0.3 mm, so 1 mm always meets the frame. The hooks reach 1.2 mm under it. |
| overhang: cover | at most 28 mm² of cover hangs more than 50° from upright | The cover prints on its flat top. The two hooks then hang over by 1.5 x 8 mm each, 24 mm² together, which is short enough to print. |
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

**Deliver.** One STL file. The part prints with -z up.

<details><summary>14 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -60, -40, 0 to 60, 40, 32 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: part | part of 42156 to 43008 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: walls | part cut at z = 12: 740.5 to 755.5 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: ribs | part cut at z = 26: 1174 to 1198 mm², 1 outline, 8 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: side walls | part from -65, 10, 16 to 65, 10, 16: 2 material, 110 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: ribs across | part from -65, 10, 26 to 65, 10, 26: 2 material, 27.325 air, 1.6 material, 23.4 air, 1.6 material, 23.4 air, 1.6 material, 27.325 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: top | part from 12, 10, -5 to 12, 10, 40: 2.4 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib depth | part from 25, 10, -5 to 25, 10, 40: 8.4 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: rib along the length | part from 12, -45, 26 to 12, 45, 26: 2 material, 32.325 air, 1.6 material, 32.325 air, 2 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| thin: part | at most 1.5% of the surface of part has less than 1.5 mm behind it | The thinnest parts are the ribs at 1.6 mm. 1.5% covers the lowest 0.4 mm of the walls, where straight through a slanted wall means out at the bottom. |
| overhang: part | at most 1 mm² of part hangs more than 50° from upright | Upside down, the walls lean outward by 11° only. 1 mm² covers slivers in the mesh. |
| bed: part | at least 7200 mm² of part on the bed | The top is 108 x 68 mm, 7,344 mm². |

</details>

### Hinge with a loose pin

`pin-hinge`

A door hinge made of two leaves and a pin that slides in from one end. Each leaf has two screw holes.

- Leaves 60 mm long and 4 mm thick, reaching 36 mm to each side of the pin
- Five barrel sections 12 mm across and 11.6 mm long, 0.4 to 0.5 mm apart. The left leaf has the first, third and fifth, the right leaf the second and fourth
- Each leaf keeps 6.5 mm away from the pin axis where the other leaf has a barrel section
- Pin 5 mm across and 60 mm long, with a head 9 mm across and 2 mm thick. Hole for the pin 5.4 mm across
- Screw holes 4.5 mm across, 22 mm from the pin axis and 36 mm apart

**Placement.** Laid open flat: undersides at z = 0, pin axis along y at x = 0 and z = 6, left leaf toward -x, right leaf toward +x. Leaves and pin reach from y = -30 to 30, and the head of the pin lies beyond y = 30, 0.2 mm away from the barrel.

**What it does.** The right leaf swings half a turn, until it lies over the left one. The leaves cannot come apart while the pin is in.

**Deliver.** A folder with `left.stl`, `right.stl`, `pin.stl`. Pin prints with -y up.

<details><summary>22 facts</summary>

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
| line: barrel sections of the left leaf | left from 0, -35, 10.5 to 0, 35, 10.5: 11.6 material, 12.6 air, 11.6 material, 12.6 air, 11.6 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: barrel sections of the right leaf | right from 0, -35, 10.5 to 0, 35, 10.5: 11.6 material, 12.6 air, 11.6 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: screw holes | left from -22, -35, 2 to -22, 35, 2: 9.75 material, 4.5 air, 31.5 material, 4.5 air, 9.75 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| gap: between the leaves | 0.3 to 0.55 mm between left and right | The drawn gap is 0.5 mm. Less than 0.3 mm would rub, and 0.05 mm covers flat pieces. |
| gap: pin in the right leaf | 0.12 to 0.25 mm between pin and right | The drawn gap is 0.2 mm on each side. Flat pieces may cost 0.05 mm on each part. |
| gap: pin in the left leaf | 0.12 to 0.25 mm between pin and left | The drawn gap is 0.2 mm on each side and under the head. Flat pieces may cost 0.05 mm on each part. |
| free: right leaf swings | at least 0.12 mm between left and right, pin and right all the way | The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part. |
| free: pin slides out | at least 0.12 mm between pin and left, pin and right all the way | The pin keeps its 0.2 mm, less 0.05 mm for flat pieces on each part. |
| blocked: pin holds the right leaf | pin and right stop each other: 1 mm along x, 1 mm up | The pin has 0.2 mm of room, so 1 mm must meet it. |
| blocked: barrels hold the right leaf | left and right stop each other: 1 mm along y, 1 mm against y | The barrel sections are 0.5 mm apart, so 1 mm must meet. |
| overhang: left | at most 330 mm² of left hangs more than 50° from upright | The lower quarter of the barrels lies on the bed or next to it, and the tops of the bores are arches 3.5 mm wide. Together that is 290 mm². |

</details>

### Curved drawer handle

`pull-handle`

A handle for a drawer: a flattened oval bar that rises from two round feet and bends smoothly into the grip. Screws come from behind, through the drawer front into the feet.

- Feet 24 mm across and 5 mm thick, 96 mm apart from middle to middle
- Bar with an oval cross-section, 16 mm wide and 10 mm thick, everywhere the same
- The middle line of the bar rises straight from the middle of each foot to z = 14, bends with a 16 mm radius, and runs level at z = 30
- Screw holes from behind in the middle of each foot, 3.4 mm across and 14 mm deep

**Placement.** Feet on z = 0, their middles at x = -48 and 48, y = 0. The wide side of the bar lies along y.

**What it does.** Leaves 25 mm for the fingers and has no sharp bend.

**Deliver.** One STL file.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | The arch is open toward the drawer and the screw holes end in the material, so nothing leads through the part itself. |
| bounds: part | part from -60, -12, 0 to 60, 12, 35 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 20682 to 21100 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: grip | part cut at x = 0: 124.4 to 126.9 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: both sides of the arch | part cut at z = 15: 246.3 to 256.4 mm², 2 outlines, 0 holes | 2% covers curves cut into flat pieces and the first millimeter of the bend. |
| section: feet | part cut at z = 2.5: 877.8 to 895.5 mm², 2 outlines, 2 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: grip thickness | part from 0, 0, -1 to 0, 0, 40: 10 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: grip width | part from 0, -15, 30 to 0, 15, 30: 16 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: screw hole depth | part from 48, 0, -1 to 48, 0, 40: 13.601 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: thickness in the bend | part from -49.678, 0, 31.678 to -35.536, 0, 17.536: 10 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: round bends | part: material at (-43.3, 0, 25.3) (43.3, 0, 25.3), air at (-49.5, 0, 31.5) (49.5, 0, 31.5) (-39, 0, 21) (39, 0, 21) (0, 0, 24.5) | A square corner or a wider bend would cross one of these points. Each is at least 0.5 mm from the true surface. |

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

**Deliver.** A folder with `small.stl`, `large.stl`.

The request leaves the direction of the teeth open, so the checker first turns the large gear within one tooth to where it has the most room.

<details><summary>15 facts</summary>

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
| points: bores | small: material at (3.3, 0, 5) (0, -3.3, 5), air at (0, 0, 5) (2.7, 0, 5) (0, -2.7, 5) | The points lie 0.3 mm on either side of the bore, more than flat pieces cost. |
| points: bore of the large gear | large: material at (52.3, 0, 5) (48, -4.3, 5), air at (48, 0, 5) (51.7, 0, 5) (48, -3.7, 5) | The points lie 0.3 mm on either side of the bore, more than flat pieces cost. |
| gap: between the teeth | 0.08 to 0.2 mm between small and large | The thinner teeth leave 0.3 mm along the pitch circle, 0.14 mm on each side straight across the flank. |
| free: gears turn together | at least 0.04 mm between small and large all the way | Two teeth pass by, so every position of the mesh is seen. 0.04 mm leaves room for flat pieces on both flanks. |
| blocked: large gear cannot turn alone | small and large stop each other: 4° to the left, 4° to the right | The play is 0.6°, and one tooth takes 12°. |
| overhang: small | at most 1 mm² of small hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |
| overhang: large | at most 1 mm² of large hangs more than 50° from upright | Everything rises straight up from the bed. 1 mm² covers slivers in the mesh. |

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

**Deliver.** One STL file.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 2 separate bodies in part | A count has no tolerance. |
| tunnels: left | 0 ways through left | A count has no tolerance. |
| tunnels: right | 0 ways through right | A count has no tolerance. |
| bounds: part | part from -34, -20, 0 to 34, 20, 10 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: left | left of 6626 to 6760 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: right | right of 5633 to 5747 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| line: barrel sections | part from 0, -25, 9 to 0, 25, 9: 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material, 0.5 air, 7.6 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: cones along the axis | part from 0, -25, 5 to 0, 25, 5: 10.1 material, 0.5 air, 2.6 material, 0.5 air, 12.6 material, 0.5 air, 2.6 material, 0.5 air, 10.1 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: joint | 0.25 to 0.45 mm between left and right | The slanted sides of the cones are 0.35 mm apart. Below 0.25 mm most printers fuse them, and above 0.45 mm the hinge is loose. |
| free: folding | at least 0.25 mm between left and right all the way | The joint is round, so its room stays the same through the whole turn. |
| blocked: stays together | left and right stop each other: 1.5 mm along x, 1.5 mm up, 1.5 mm down, 1.5 mm along y, 1.5 mm against y | The cones have 0.5 mm of room in every direction, so 1.5 mm must meet them. |
| overhang: part | at most 180 mm² of part hangs more than 50° from upright | The cones and their hollows lean 45°. Only the lowest 3.5 mm of the round barrels hang further, 0.8 mm above the bed at most, over 38 mm of barrel. That is 133 mm², and coarse flat pieces may each cover 16° of the round. |

</details>

### Duct from square to round

`duct-transition`

An air duct that connects a wide rectangular outlet to a round hose. It changes smoothly from one shape to the other and also shifts to the side.

- Walls 2 mm thick everywhere
- Rectangular end 80 x 40 mm outside with corners of 4 mm radius (76 x 36 mm inside with 2 mm), straight from z = 0 to 10
- Round end 50 mm across outside, its axis 20 mm further toward +x, straight from z = 80 to 100
- In between the outline changes evenly from one to the other

**Placement.** Rectangular end on z = 0 with its middle at x = y = 0 and its long side along x. Round end around x = 20, y = 0.

**What it does.** Leads air through without steps or narrow places, and prints standing up without support.

**Deliver.** One STL file.

<details><summary>11 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -40, -25, 0 to 45, 25, 100 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 35315 to 39823 mm³ | The straight ends are exact. In between, the wall is 2 mm thick, 70 mm tall and from 229 mm to 151 mm around, about 27,000 mm³ with its slant. 6% covers the ways to blend the two outlines and to measure the wall there. |
| section: rectangular end | part cut at z = 5: 449.2 to 458.2 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: round end | part cut at z = 90: 292.5 to 310.6 mm², 1 outline, 1 hole | 3% covers curves cut into flat pieces, which take from both sides of a wall only 2 mm thick. |
| section: halfway | part cut at z = 45: 338.8 to 431.2 mm², 1 outline, 1 hole, x from -22.5 to 42.5 within 3, y from -22.5 to 22.5 within 3 | Halfway, the outline is about 190 mm around, and the wall is 2 to 2.1 mm wide in a level cut. The outline lies in the middle between both ends, and 3 mm allows for different ways to blend them. |
| points: clear way for the air | part: air at (0, 0, 10) (2.857, 0, 20) (5.714, 0, 30) (8.571, 0, 40) (11.429, 0, 50) (14.286, 0, 60) (17.143, 0, 70) (20, 0, 80) | The points lie in the middle of the duct, at least 15 mm from its walls. |
| points: no bulges | part: air at (-39, 0, 45) (49, 0, 45) (10, 30, 45) (10, -30, 45) | The points lie at least 4 mm outside the outline halfway up. |
| thin: part | at most 2% of the surface of part has less than 1.5 mm behind it | The wall is 2 mm. 1.5 mm allows for a wall measured level instead of straight through, and 2% covers the rims. |
| overhang: part | at most 5 mm² of part hangs more than 50° from upright | The steepest side leans by about 30°. 5 mm² covers slivers in the mesh. |

</details>

### T-shaped grip for screwdriver bits

`t-grip`

A T-shaped handle that lies well in the fist. The crossbar swells a little in the middle and has round ends, and the stem grows out of it in a soft curve instead of a corner. Bits with a 1/4 inch hexagon go into the stem.

- Crossbar 90 mm long. It is 26 mm across in the middle and narrows along a flat arc to 20 mm at 35 mm from the middle. Each end is half a ball with a 10 mm radius
- Stem 18 mm across, its end 50 mm below the axis of the crossbar
- Blend with an 8 mm radius all around where the stem meets the crossbar
- Bit hole with six sides, 6.5 mm between flat sides, 15 mm deep

**Placement.** Crossbar along x with its middle at the origin, stem along -z with its end at z = -50. Two flat sides of the bit hole face +x and -x.

**What it does.** Turns a screw hard without an edge that hurts the hand.

**Deliver.** One STL file.

<details><summary>13 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 0 ways through part | A count has no tolerance. |
| bounds: part | part from -45, -13, -50 to 45, 13, 13 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 44658 to 47420 mm³ | The crossbar and the stem are worked out exactly, and the blend adds 600 to 1,200 mm³. 3% allows for ways to run the blend out on the curved bar. |
| line: middle of the crossbar | part from 0, -20, 0 to 0, 20, 0: 26 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: crossbar near its ends | part from 35, -20, 0 to 35, 20, 0: 20 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: length | part from -50, 0, 0 to 50, 0, 0: 90 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: stem | part from -20, 0, -33 to 20, 0, -33: 18 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| section: stem with bit hole | part cut at z = -45: 215.7 to 220.1 mm², 1 outline, 1 hole | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| line: depth of the bit hole | part from 0, 0, -52 to 0, 0, 20: 48 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: between the flat sides | part from -12, 0, -45 to 12, 0, -45: 5.75 material, 6.5 air, 5.75 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: soft curve at the stem | part: material at (10.4, 0, -14.2) (-10.4, 0, -14.2), air at (13, 0, -16.8) (-13, 0, -16.8) (18, 0, -14) | In the corner between bar and stem, the 8 mm blend fills 3.3 mm along the diagonal. The points lie 2 mm and 5.6 mm along it, so a blend of 5 to 12 mm passes. |
| sharp: part | at most 205 mm of edges on part that bend by more than 45° | Only the end of the stem and the bit hole have edges: 57 mm around the stem, 23 mm around the hole, 90 mm along its six corners and 23 mm at its bottom, if the bottom is flat. That is 193 mm. Everything the hand touches bends by less than 45° at any edge. |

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

**Deliver.** One STL file.

<details><summary>9 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 3 ways through part | A count has no tolerance. |
| bounds: part | part from 0, 0, 0 to 60, 60, 60 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 75484 to 77009 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| line: plate thickness | part from 40, 25, -5 to 40, 25, 65: 8 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| line: screw hole | part from 38, -5, 4 to 38, 65, 4: 35.5 material, 5 air, 19.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: roundings inside | part: material at (10, 10, 40) (10, 40, 10) (40, 10, 10) (10.8, 10.8, 10.8), air at (11, 11, 40) (11, 40, 11) (40, 11, 11) (12, 12, 12) | The surface of the rounding lies at 10.34 in a plain edge and at 11.38 where three meet. The points are at least 0.5 mm away from it. |
| points: roundings outside | part: material at (1, 1, 30) (30, 1, 1) (1, 30, 1) (1.2, 1.2, 1.2), air at (0.3, 0.3, 30) (30, 0.3, 0.3) (0.3, 30, 0.3) (0.5, 0.5, 0.5) (59.7, 30, 0.3) (59.5, 59.5, 0.5) | The surface of the rounding lies at 0.59 in a plain edge and at 0.85 where three meet. The points are at least 0.3 mm away from it. |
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

**Deliver.** One STL file.

<details><summary>10 facts</summary>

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
| points: struts and gaps | part: material at (6, 6, 10) (42, 42, 10) (9, 9, 14) (27, 33, 6), air at (12, 12, 10) (6, 12, 6) (24, 18, 14) (30, 24, 10) | The points lie on middle lines of struts, or at least 2 mm from the next strut. |
| overhang: part | at most 2300 mm² of part hangs more than 50° from upright | The struts lean 47° from upright. The upper skin starts as bridges of at most 12 mm from strut to strut, 2,304 mm² less the struts. |

</details>

### Long wrist rest in two halves

`split-wrist-rest`

A wrist rest as long as my keyboard. It does not fit on the printer, so it comes in two halves that push together from above and then hold like a puzzle.

- 440 x 70 x 18 mm when joined, split in the middle
- Upper long edge at the front (y = -35) rounded with an 8 mm radius, at the back with 3 mm
- The left half has two keys as tall as the whole part. Each reaches 14 mm out of the face and widens from 12 mm to 18 mm. Their middles are 18 mm in front of and behind the middle of the part
- The right half has matching pockets, 0.15 mm larger all around, and its face is 0.15 mm away from the face of the left half

**Placement.** Both halves joined: long side along x, middle at y = 0, underside at z = 0. The face of the left half is at x = 0 and the face of the right half at x = 0.15. The outer ends are at x = -220 and 220.

**What it does.** Each half fits on a 256 mm bed. Joined, the halves cannot be pulled apart or shifted, only lifted out.

**Deliver.** A folder with `left.stl`, `right.stl`.

<details><summary>17 facts</summary>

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
| line: keys | left from 7, -40, 5 to 7, 40, 5: 15 material, 21 air, 15 material within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| gap: joint | 0.1 to 0.18 mm between left and right | The drawn gap is 0.15 mm with flat faces only. Below 0.1 mm the halves do not go together, above 0.18 mm they are loose. |
| free: goes in from above | at least 0.1 mm between left and right all the way | All faces of the joint are upright, so the gap stays the same. |
| blocked: holds together | left and right stop each other: 1.5 mm apart, 1 mm together, 1 mm sideways | The slanted sides of the keys lean 12°, so 0.15 mm of gap allows 0.72 mm of pull and 0.15 mm of any other shift. |
| points: rounded front edge | left: material at (-100, -32, 15), air at (-100, -34, 17) (-100, -34.5, 14.5) (-100, 34.7, 17.7) | The points lie at least 0.4 mm from the true surface. |
| overhang: left | at most 1 mm² of left hangs more than 50° from upright | Everything rises straight up or leans inward. 1 mm² covers slivers in the mesh. |
| bed: left | at least 15000 mm² of left on the bed | The whole underside lies flat, 15,400 mm² and more. |

</details>

## Level 5. Machines

### Planetary gearbox printed in one go

`planetary-gearbox`

A planetary gear set to play with and to use as a reducer: a sun gear, three planets and a ring with inner teeth, printed together in one piece of work. The teeth are arrow-shaped, so nothing falls out.

- Involute teeth, module 1.25, pressure angle 20°. Sun with 18 teeth, planets with 15, ring with 48
- 12 mm thick. From each face to the middle, the teeth of the sun turn by 10°, and those of the planets and ring by as much as they need to match
- Tooth tips 1.25 mm above the pitch circle, roots 1.5625 mm below it, the other way around in the ring. Each tooth 0.25 mm thinner than half the pitch
- Ring 74 mm across outside. Planets on a circle with a 20.625 mm radius, with a hole 5 mm across
- Sun with a six-sided hole through it, 8 mm between flat sides

**Placement.** Axis along z through x = y = 0, underside at z = 0. One planet lies on the +x axis.

**What it does.** Turning the sun drives the planets around at 18/66 of its speed. All five parts come off the bed loose and stay together.

**Deliver.** One STL file.

<details><summary>26 facts</summary>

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
| gap: sun to planet1 | 0.15 to 0.32 mm between sun and planet1 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet1 to ring | 0.15 to 0.32 mm between planet1 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: sun to planet2 | 0.15 to 0.32 mm between sun and planet2 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet2 to ring | 0.15 to 0.32 mm between planet2 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: sun to planet3 | 0.15 to 0.32 mm between sun and planet3 | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| gap: planet3 to ring | 0.15 to 0.32 mm between planet3 and ring | The thinner teeth leave 0.23 mm on each side of a tooth. Below 0.15 mm the gears fuse in the printer, and above 0.32 mm the teeth are thinner than asked. |
| free: gears turn | at least 0.1 mm between sun and planet1, planet1 and ring, sun and planet2, planet2 and ring, sun and planet3, planet3 and ring all the way | The sun turns by two teeth. The mesh repeats after that. The room of 0.23 mm may shrink to 0.1 mm where flat pieces meet. |
| blocked: planet1 cannot fall out | planet1 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: planet2 cannot fall out | planet2 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: planet3 cannot fall out | planet3 and ring stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: sun cannot fall out | sun and planet1 stop each other: 2 mm up, 2 mm down | The teeth lean 18°, so 2 mm along the axis takes 0.65 mm sideways, and there is less than half of that. |
| blocked: ring drives back | planet1 and ring stop each other: 4° alone | One tooth of the ring takes 7.5° and the play is 1°. |
| overhang: part | at most 5 mm² of part hangs more than 50° from upright | The teeth lean 18° from upright at most. 5 mm² covers slivers in the mesh. |

</details>

### Impeller with twisted blades

`twisted-impeller`

A fan wheel for a small blower: a round plate with a hub, and seven thin blades that stand on the plate and twist on their way up.

- Plate 70 mm across, 3 mm thick
- Hub 18 mm across, its top 23 mm above the bed, with a hole 5 mm across all the way through
- Seven blades, 2 mm thick, from the hub to 33 mm from the axis, their top 21 mm above the bed
- At every height, a blade is straight and points away from the axis. From the plate to its top it turns evenly by 35°, counterclockwise seen from above

**Placement.** Axis along z through x = y = 0, underside at z = 0. The foot of one blade, at z = 3, points along +x.

**What it does.** Runs without wobble, because the blades are all alike and evenly spaced.

**Deliver.** One STL file.

<details><summary>12 facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
| bodies: part | 1 separate body in part | A count has no tolerance. |
| tunnels: part | 1 way through part | A count has no tolerance. |
| bounds: part | part from -35, -35, 0 to 35, 35, 23 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| volume: part | part of 22013 to 22458 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: blades at 4 mm | part cut at z = 4: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| section: blades at 12 mm | part cut at z = 12: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| section: blades at 20 mm | part cut at z = 20: 559.7 to 582.5 mm², 1 outline, 1 hole | 2% covers curves cut into flat pieces and blades that end straight or round. |
| points: blades turn as they rise | part: material at (27.984, 0.95, 4) (26.704, 8.42, 12) (23.468, 15.273, 20) (16.705, 22.471, 4) (10.067, 26.128, 12) (2.691, 27.87, 20) (-7.153, 27.071, 4) (-14.151, 24.161, 12) (-20.112, 19.481, 20) (-25.625, 11.286, 4) (-27.713, 4.001, 12) (-27.77, -3.578, 20) (-24.8, -12.998, 4) (-20.406, -19.172, 12) (-14.517, -23.943, 20) (-5.301, -27.494, 4) (2.266, -27.908, 12) (9.668, -26.278, 20) (18.19, -21.286, 4) (23.233, -15.628, 12) (26.573, -8.826, 20), air at (27.982, -1.004, 4) (27.849, 2.9, 4) (27.226, 6.536, 12) (26.052, 10.262, 12) (24.476, 13.598, 20) (22.345, 16.872, 20) (18.232, 21.251, 4) (15.097, 23.582, 4) (11.865, 25.362, 12) (8.22, 26.766, 12) (4.629, 27.615, 20) (0.741, 27.99, 20) (-5.247, 27.504, 4) (-9.024, 26.506, 4) (-12.431, 25.089, 12) (-15.802, 23.115, 12) (-18.704, 20.837, 20) (-21.422, 18.031, 20) (-24.775, 13.046, 4) (-26.35, 9.471, 4) (-27.366, 5.924, 12) (-27.924, 2.058, 12) (-27.952, -1.632, 20) (-27.453, -5.506, 20) (-25.647, -11.236, 4) (-23.833, -14.696, 4) (-21.694, -17.702, 12) (-19.019, -20.549, 12) (-16.152, -22.872, 20) (-12.812, -24.897, 20) (-7.206, -27.057, 4) (-3.37, -27.796, 4) (0.314, -27.998, 12) (4.208, -27.682, 12) (7.811, -26.888, 20) (11.477, -25.54, 20) (16.661, -22.503, 4) (19.631, -19.966, 4) (22.086, -17.211, 12) (24.266, -13.97, 12) (25.892, -10.658, 20) (27.124, -6.951, 20) | 28 mm from the axis, 4° are 1.95 mm, and half a blade is 1 mm. So the blade is within 2° of its place at three heights. |
| points: length of the blades | part: material at (32.481, 1.103, 4) (30.996, 9.773, 12) (27.24, 17.727, 20) (19.39, 26.082, 4) (11.685, 30.327, 12) (3.124, 32.35, 20) (-8.303, 31.422, 4) (-16.425, 28.044, 12) (-23.344, 22.612, 20) (-29.743, 13.1, 4) (-32.167, 4.643, 12) (-32.234, -4.153, 20) (-28.786, -15.087, 4) (-23.686, -22.254, 12) (-16.851, -27.79, 20) (-6.153, -31.912, 4) (2.631, -32.393, 12) (11.221, -30.501, 20) (21.114, -24.707, 4) (26.966, -18.14, 12) (30.843, -10.244, 20), air at (33.481, 1.137, 4) (31.95, 10.074, 12) (28.078, 18.273, 20) (19.986, 26.885, 4) (12.044, 31.26, 12) (3.22, 33.345, 20) (-8.558, 32.388, 4) (-16.931, 28.907, 12) (-24.062, 23.308, 20) (-30.658, 13.503, 4) (-33.156, 4.786, 12) (-33.225, -4.281, 20) (-29.672, -15.551, 4) (-24.415, -22.938, 12) (-17.369, -28.646, 20) (-6.342, -32.894, 4) (2.712, -33.39, 12) (11.567, -31.44, 20) (21.764, -25.468, 4) (27.796, -18.698, 12) (31.792, -10.559, 20) | The points lie 0.5 mm on either side of the end of each blade. |
| thin: part | at most 3% of the surface of part has less than 1.25 mm behind it | The blades are 2 mm thick measured level, and 1.34 mm straight through at the outer end, where they lean 48°. 3% covers their edges. |
| overhang: part | at most 30 mm² of part hangs more than 50° from upright | At its outer end a blade leans 48° from upright, and less further in. 30 mm² covers coarse flat pieces that lean more than the true surface. |
| bed: part | at least 3700 mm² of part on the bed | The plate lies flat, 3,829 mm². |

</details>

### Chain printed in one go

`printed-chain`

A piece of chain with seven links that hang in each other, straight off the printer.

- Links 32 mm long and 20 mm wide outside, 24 x 12 mm inside, with round ends, 4 x 4 mm thick
- Links 22.5 mm apart from middle to middle, turned around the length of the chain by 45° to one side and 45° to the other in turn
- The lowest corner of each link cut flat, 7.5 mm below the middle of the chain, so that it stands on the bed

**Placement.** Chain along x, its middle line at y = 0 and z = 7.5, the fourth link in the middle at x = 0. The first link leans so that its upper side points toward +y.

**What it does.** Bends at every link and carries a load. No link can come off.

**Deliver.** One STL file.

<details><summary>31 facts</summary>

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
| bed: part | at least 150 mm² of part on the bed | Each link stands on a strip 2 mm wide and at least 12 mm long, 165 mm² together. |

</details>

### Ball mount with a clamping ring

`ball-mount`

A mount for a small camera or lamp: a ball on a stem that tilts in any direction in a cup, and a ring that screws onto the cup and clamps the ball where I want it.

- Foot 50 mm across and 6 mm thick, with three screw holes 4.5 mm across on a circle 40 mm across
- Cup on a post 27.6 mm across that ends at z = 30. The hollow in it is half a ball with a 10.2 mm radius
- Ball 20 mm across with its middle at z = 30, on a stem 8 mm across that ends at z = 60
- Right-hand thread on the post between z = 17 and 30: 3 mm rise per turn, 3 turns, 1.2 mm tall. The ridge is 2 mm wide at its foot and 0.6 mm at its crest
- Ring 40 mm across, from z = 17 to 38. Inside, it is 30.6 mm across up to z = 31, with a matching ridge that points inward, 1.2 mm tall
- Above that, the inside of the ring follows the ball at a distance of 0.3 mm up to z = 36, and goes straight up from there

**Placement.** Axis along z through x = y = 0, foot on z = 0, stem upright, one screw hole on the +x axis. The thread may start at any angle.

**What it does.** With the ring loose the ball tilts by 20° to any side. A quarter turn clamps it. The ring holds the ball, and the thread holds the ring.

**Deliver.** A folder with `base.stl`, `ball.stl`, `ring.stl`. Ring prints with -z up.

The request leaves the start of the thread open, so the checker first turns the ring to where it has the most room.

<details><summary>21 facts</summary>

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
| gap: ball in cup | 0.12 to 0.26 mm between base and ball | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: ball in ring | 0.2 to 0.36 mm between ring and ball | The drawn gap is 0.3 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: thread | 0.18 to 0.36 mm between base and ring | The drawn sizes leave 0.3 mm. Less than 0.18 mm binds on most printers. |
| free: ball tilts | at least 0.09 mm between base and ball, ring and ball all the way | A round ball keeps its 0.2 mm of room at any tilt, less 0.05 mm for flat pieces on each part and 0.01 mm for rounding. The stem moves once around the opening while it tilts to 20° and back. |
| free: ring unscrews | at least 0.15 mm between base and ring, ball and ring all the way | The drawn 0.3 mm less 0.05 mm for flat pieces on each part and 0.05 mm for a thread that is not quite even, over five turns. After that the ring is off. |
| blocked: ring holds the ball | ring and ball stop each other: 2 mm up | The ring closes to 16.7 mm above the 20 mm ball, with 0.3 mm of room. |
| blocked: thread holds the ring | base and ring stop each other: 2 mm up | The ridges have 0.75 mm of play along the axis. |
| blocked: ring clamps the ball | ring and ball stop each other: a quarter turn to the right | A quarter turn lowers the ring by 0.75 mm, and 0.38 mm is enough to touch the ball. |
| overhang: ring | at most 420 mm² of ring hangs more than 50° from upright | Upside down, the hollow of the ring opens upward. Only the lower side of its ridge hangs over, 1.4 mm wide over 280 mm of thread. |

</details>

### Manifold with crossing channels

`crossing-manifold`

A block that carries two separate flows of water past each other. One comes in at the left and splits into two outlets at the right. The other runs from front to back and arches over the first.

- Block 80 x 60 x 30 mm
- All channels round, 10 mm across
- First flow: enters in the middle of the left face at z = 10, runs straight to the middle of the block and splits there. Each branch swings to the side in an S made of two equal arcs and leaves the right face at z = 10, 16 mm from the middle, square to the face
- Second flow: enters the front face at x = -12, z = 10, rises in an S made of two equal arcs to z = 22.5 above the first flow, and comes down the same way to the back face

**Placement.** Long side along x, middle at x = y = 0, underside at z = 0. Left is -x, front is -y.

**What it does.** The flows never mix: at least 2.5 mm of material stays between them. No channel has a corner.

**Deliver.** One STL file.

<details><summary>14 facts</summary>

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
| line: both flows where they cross | part from -12, 0, -5 to -12, 0, 35: 5 material, 10 air, 2.5 material, 10 air, 2.5 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| line: branches near the outlets | part from 38, -35, 10 to 38, 35, 10: 9.057 material, 10.024 air, 21.838 material, 10.024 air, 9.057 material within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| points: S-shaped branches | part: material at (20, 0, 10) (20, 14.5, 10) (20, -14.5, 10), air at (-39, 0, 10) (-20, 0, 10) (0, 0, 10) (10, 1.779, 10) (10, -1.779, 10) (20, 8, 10) (20, -8, 10) (30, 14.221, 10) (30, -14.221, 10) (39, 15.983, 10) (39, -15.983, 10) | The points lie on the middle lines of the channels, or at least 1 mm beside the channels. |
| points: arched channel | part: material at (-12, -15, 24) (-12, 15, 24) (-12, 15, 9), air at (-12, 0, 22.5) (-12, 0, 22.5) (-12, 5, 21.9) (-12, -5, 21.9) (-12, 10, 19.983) (-12, -10, 19.983) (-12, 15, 16.25) (-12, -15, 16.25) (-12, 20, 12.517) (-12, -20, 12.517) (-12, 25, 10.6) (-12, -25, 10.6) (-12, 29, 10.024) (-12, -29, 10.024) | The points lie on the middle line of the channel, or at least 1 mm beside the channel. |
| thin: part | at most 0.4% of the surface of part has less than 2.2 mm behind it | The thinnest places are 2.5 mm above and below the arch. 0.4% covers the sharp wedge where the branches part. |
| overhang: part | at most 1700 mm² of part hangs more than 50° from upright | The ceilings of the lying round channels hang more than 50° from upright over 7 mm of their 31 mm around. That is 190 mm of channel and prints as a small arch. |

</details>

### Crank that moves a slider

`crank-slider`

A small working model that turns a rotation into a back-and-forth movement: a base with rails, a crank wheel, a connecting rod and a slider that the rails hold down.

- Base plate 140 x 50 x 5 mm, with a post 8 mm across that ends at z = 11.4
- Crank wheel 40 mm across from z = 5.4 to 11.4, bore 8.4 mm, with a pin 6 mm across, 15 mm from the axis, that ends at z = 17.2
- Rod from z = 11.8 to 16.8, 12 mm wide with round ends, two holes 6.4 mm across and 50 mm apart
- Slider 24 mm long from z = 5.4 to 11.4. It is 20 mm wide up to z = 7.7, narrows at 45° to 16 mm at z = 9.7, and carries a pin 6 mm across in its middle that ends at z = 17.2
- Two rails 66 mm long and 11.4 mm tall. Their outsides are 28.6 mm apart. Inside, they are 20.6 mm apart up to z = 8, close in at 45° to 16.6 mm at z = 10, and go straight up from there

**Placement.** All parts where they belong in the finished model, with the crank pin and the slider as far toward +x as they go. Crank axis along z through x = y = 0. Base plate from x = -30 to 110 with y = 0 in its middle and its underside at z = 0. Rails from x = 24 to 90.

**What it does.** One turn of the crank moves the slider 30 mm back and forth. Nothing jams and the slider cannot lift off.

**Deliver.** A folder with `base.stl`, `crank.stl`, `rod.stl`, `slider.stl`.

<details><summary>28 facts</summary>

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
| bounds: base | base from -30, -25, 0 to 110, 25, 11.4 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| bounds: crank | crank from -20, -20, 5.4 to 20, 20, 17.2 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: rod | rod from 9, -6, 11.8 to 71, 6, 16.8 within 0.1 | The curve becomes flat pieces up to 0.05 mm inside or outside the true circle on each side, so 0.1 mm covers both sides. |
| bounds: slider | slider from 53, -10, 5.4 to 77, 10, 17.2 within 0.05 | Flat faces at round sizes. 0.05 mm covers rounding in the file and is less than a printer can show. |
| volume: base | base of 38941 to 39728 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: crank | crank of 7298 to 7445 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: rod | rod of 3211 to 3276 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| volume: slider | slider of 2757 to 2813 mm³ | 1% covers curves cut into flat pieces. It is less than the smallest feature that this fact has to notice, or another fact counts that feature. |
| section: rails | base cut at x = 60: 307.7 to 313.9 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| section: slider | slider cut at x = 55: 108.1 to 110.3 mm², 1 outline, 0 holes | 1% covers curves cut into flat pieces. A missing or wrongly sized feature changes this area by more. |
| gap: slider in its rails | 0.25 to 0.32 mm between base and slider | The drawn gap is 0.3 mm between upright faces. All faces are flat, so there is little to allow for. |
| gap: crank on its post | 0.12 to 0.25 mm between base and crank | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: rod on the crank | 0.12 to 0.25 mm between crank and rod | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| gap: rod on the slider | 0.12 to 0.25 mm between rod and slider | The drawn gap is 0.2 mm. Flat pieces may cost 0.05 mm on each part. |
| free: one turn of the crank | at least 0.1 mm between base and crank, base and rod, base and slider, crank and rod, rod and slider, crank and slider all the way | All drawn gaps are 0.2 mm or more. Flat pieces may cost 0.05 mm on each part. |
| blocked: rails hold the slider | base and slider stop each other: 1.5 mm up, 1 mm sideways | The gaps are 0.3 mm sideways and 0.6 mm up. |
| blocked: crank moves the rod | crank and rod stop each other: 15° alone | 15° take the pin 3.9 mm away from the rod, which has 0.2 mm of room. |
| blocked: rod moves the slider | rod and slider stop each other: 1 mm along x | The pin has 0.2 mm of room in the rod. |
| overhang: base | at most 5 mm² of base hangs more than 50° from upright | The rails close in at 45°. 5 mm² covers slivers in the mesh. |
| overhang: slider | at most 5 mm² of slider hangs more than 50° from upright | Everything rises straight up or leans inward. 5 mm² covers slivers in the mesh. |

</details>
