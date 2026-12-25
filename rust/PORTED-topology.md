# Choosing, measuring and features in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest parts all 1000 400` compares every face, edge, corner, loop, name, search and error on 36,962
solids of nine families, whole, joined, cut and intersected.

## Choosing

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `chosen` | `chosen.rs` | same, but see "equal choices" |
| `select`, `select_topology`, `select_faces`, `select_edges`, `select_loops` | `topology.rs`, `topology/{faces,edges,loops,curvature,summary,found}.rs` | same |
| `select_find` | `topology/finder.rs`, `topology/finder/{faces,edges,corners,walks}.rs` | same |
| `select_error` | `inspect_error.rs` | same kinds, each with a place where there is one |
| `faces_names`, `select_names`, `select_names_error` | `faces/names.rs`, `faces/naming.rs` | same, but see "gone faces" |
| `surfaces` | `surface.rs`, `Solid::surfaces` | same |
| `select_sketch` | `Profile::corners` | left out, see below |
| `shapes*` | `shown.rs`, `shown/*.rs`, `order.rs` | better on purpose, see [surfaces of files](#surfaces-of-files) |

Models use these through `feruscad`: `faces()`, `edges()` and `corners()` describe, `Solid::find_*`, `named*` and `topology`
answer. [docs/faces.md](docs/faces.md) shows them.

### Changed on purpose

- **Equal choices are equal.** A selection holds the leading side of each mesh edge. Blood holds the side that the search walked,
  so the same rim found by name and by description compares as two choices there
- **A gone face leaves its surface behind.** The row of a name remembers where the face was, so the fault can name the
  face that is nearest to it now. Blood only says that it is gone
- **A search without a result has a near miss** (`topology/near.rs`): the part that fits all but one condition, or misses a size by
  the least, with the size it has
- **Numbers of a finder are checked once, before the search.** A radius below zero is refused also where an earlier condition
  fits nothing, and a face of another solid behind `beside` is refused there too
- **An edge without length has a center.** Rounding in a file can put both of its ends into one place, and Blood divides by its
  length there
- **An edge that goes on level is neither convex nor concave.** `convex` and `concave` of Blood both take an edge of 180 degrees, as its
  range of angles has 0.0001 degrees of room at both ends
- **An edge without a length has no direction.** It fails with `NoLength`, where Blood gives the direction (0, 0, 0)
- **A ring looks nowhere.** The shoulder of a bottle, a chamfered rim, a pipe bend and every other face that goes all the way around a line
  or its own tube and leaves it free have no direction. In Blood their mean direction counts, which points along the line although no part
  of the face does. So `facing` took the shoulder along with the lid, and a shell stayed open there. A cap over the line, such as a dome,
  and a curved lid bent only one way keep their direction. `stress digest parts` compares the mean itself, which is the same in both

### Left out

- The finder for corners of a drawing. `Profile::corners` returns place, turn and whether it is in a hole, and Rust filters a list
  without a second language of conditions
- Reading a solid "as stored", without its recorded surfaces. A solid built from its bare mesh is the same

Names through rounds, shells, offsets, drafts, stretches, moved walls and removed bosses are tested in
`kernel/tests/topology/names_kept.rs`.

## Surfaces of files

A part from a file has only triangles. The search finds the cylinders, cones, balls and rings that they follow, so that a hole of a file
is picked, measured and listed as a hole of an own part is. `Solid::find_surfaces` lists them with how sure each one is, and
`Solid::with_surfaces_found` records the sure ones. The searches for faces and features and the skins use them by themselves.

First the port gave the same bits as Blood: at commit 54926e3d no line of `stress digest found all 5000 300` (1,200 parts in files of three
kinds, `digest files` then) and of `stress digest stored all 5000 40` (360) differs. What follows makes it better, so 363 of the 1,200 parts and 22 of the 360
have other surfaces now. Parts that the engine made itself keep all bits.

The search looks at the budget, so it can stop like all long work. Where two patches meet is looked up from the one with
fewer neighbors, so a plate with 2,500 holes takes seconds and no longer gets slower with the square of its holes.

`stress shown all 1 700` holds each found surface against the one that the part was made with, on 7,781 files with 43,856 round faces:

| | Port of Blood | Now |
| --- | --- | --- |
| Round faces that nothing was found for | 815 | 269 |
| Parts with a surface that is called sure and is not there | 105 | 26 |

Of the 269, 204 are pieces of fewer than 24 triangles. Most of the 26 are facets that a cut left, or two rows of a ball, which are two cones.
Corners of other curves and polygons with many sides can lie on a cylinder with every corner, and no file tells them apart. The judge
counts those by themselves.

`stress features` with the families `plates-from-file` and `shafts-from-file` reads known parts from a binary file. Of 1,000 each, 351 plates
and 95 shafts had a wrong or missing feature with the port of Blood. Now none has, of 3,000 plates and 30,000 shafts.

### Changed on purpose

- **A cone is held at its tip.** The rim alone lies on cones of any angle, so the angle of a drill point was up to 0.1 degrees off
- **Blunt and cut cones prove themselves.** A facet of a cone is deeper across the axis than across its side, and deepest at the rim
- **A facet with a whole edge outside of a surface is none of it.** The corners that drawing programs write with cubic curves came
  out as sure circles that they leave by 0.003 mm
- **An outline follows the surface of its skin.** Blood unrolls all that is smooth, so a round corner of a file got the outline of the
  walls beside it too
- **A flat end is no step of a curve**, and the rim of a wall is not taken for a ridge between two of its facets
- **The steps of a hole are compared where they meet**, not at the origin, where the lean of a short wall grows with the distance

### Known limits

- An arc that runs into a flat piece of the length of one facet is not found, since the end of an ellipse looks the same
- With facets of about 8 degrees, one ring can come out as two faces with the same surface
- A surface named as sure can hold a facet or two of its neighbor: 6 of 2,400 generated files (`stress shown all 40001 200`), with those
  facets at most 0.0033 mm off the surface

## Measuring

Weights, balance points, main boxes and outlines come out with the same bits: `stress digest sizes all 1 400` compares 18,000 lines.
Six of them differ, all in the reason for a refusal, see "a face that bulges".

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `measure` | `mass.rs` | same |
| `measure_moments` | `moments.rs` | same |
| `projection` | `skin/outline.rs` | same, but see "slices of a cone" |
| `detail_skin` | `skin.rs` | same, see [PORTED-detail.md](PORTED-detail.md) |
| `widest_ball`, `drawing_widths` | none here | written with the printing checks, `ball.rs` and `drawing/widths.rs` |
| `region` | `region.rs` | written with the drawings |
| `wall_reach`, `wall_error` | `shells/{reach,miss}.rs` | same, see [PORTED-curves.md](PORTED-curves.md) |

Models use these through `feruscad`: `Solid::{balance, main_box, nearest_to, unrolled_at}` and `Balance::together`.
[docs/measuring.md](docs/measuring.md) shows them.

### Changed on purpose

- **Slices of a cone lie where they are.** Blood takes the side of a slice that runs to the tip for a slanted one, so the outline comes
  out a full turn beside the face. Its area is right, which hides it. A test here puts each point of an outline back onto the part
- **A face that bulges says so.** With a direction that points straight out of a ball, Blood names the direction. Another
  direction would not help, so Rust names the bulge

## Features

Both engines list the same features with the same bits: `stress digest machined all 1 2999` makes 11,996 parts as a workshop does,
with steps that cross each other, and compares every kind, size, place, face, row and flat. `stress digest features all 1 300`
does so for 2,700 pairs of solids and their Booleans. No line differed before the changes on purpose below. After them, 2,849 of the
11,996 parts differ in the digest (470 in printed sizes or features): 12 have an opening with something across, 58 a window with even sides
that another step cut into, and the rest come from computing cone end radii from axis reach and slope and dropping conical slivers narrower
than 0.01 mm as both chamfers and cones (cutting listed chamfers under 0.01 mm from 609 to 6 and cones under 0.01 mm high from 55 to 1
across those 11,996 parts).

`stress features all 1 5000` judges the finder by itself. It makes 10,000 plates and shafts from known holes, slots, pockets, bosses
and steps. All 130,739 features come out with their sizes, places and directions within 0.000001 mm, and nothing else is found.
Its family `bars` puts bars and keys at known depths into 45,000 holes, slots and windows of 3,000 plates, and none comes out wrong.

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `feature_list` | `features.rs`, `features/{kinds,holes,slots,pockets,strips,cones,rounds,walls}.rs` | same |
| `feature_rims` | `features/rims.rs` | same |
| `feature_rows` | `features/rows.rs` | same |
| the rolled surfaces in `feature_edges` | `features/rolled.rs` | same, but see "a turned neighbor" |
| `part_features` | `Topology::features`, one finder for all | same |
| the search in `feature_list` | `features/find.rs` | same, with near misses |
| `feature` | `machining.rs`, `machining/{drill,ground,raised,relief}.rs`, `sweep/rod.rs` | same. Two faces that are equally high fail with `SeveralHighest`, where Blood says `NotFlat` |
| `gap_to_round` in `feature_pick` | `machining/drill.rs` | same |
| `feature_drill` | `features/again.rs` | same: a hole that a face cannot be moved for is closed and drilled again |
| `feature_edit` | `features/edit.rs`, `features/edit/{drag,error,finish}.rs` | same, but see "edits" |
| `feature_remove` | `features/remove.rs`, `features/remove/across.rs` | same |
| `feature_roof` | `roof.rs`, `roof/shrink.rs` | same. `straight_skeleton` gives one list for each area of a drawing |
| `halved`, `split_by`, `check_boolean` in `feature_join` | `section/halves.rs`, `boolean/doubt.rs` | same, see "pieces" |
| `pattern` | `pattern.rs` | same. In `feruscad`: `Row`, `Solid::{in_row, in_grid, in_circle, in_arc, with_mirror}`, shown in [docs/patterns.md](docs/patterns.md) |
| the new size in `feature` | `resize.rs` | same, see "pieces" |

Models use these through `feruscad`: `Solid::{features, find_feature, find_features}`, `Topology::{nearest_feature, flats_on}` and
`features()` for descriptions. [docs/features.md](docs/features.md) shows them.

### Changed on purpose

- **An opening with a bar across is not through** (`features/passage.rs`). Blood looks only at the ends of the walls. Here the middle half
  of the width has to be free from end to end, and the depth ends at the bar. A window whose own walls run through its middle is
  taken as before
- **A window with even sides keeps its size when a wall is cut into.** Blood goes by the middles of the walls, which a cut moves, so a
  coarse hole of 8 mm came out as 7.97 mm, or as a window with uneven sides
- **A cut cone keeps its exact end radii.** Blood measures the small end from border points, so a cut through the middle of a facet pulls
  the radius in by the chord sag (9.993 mm for a 10 mm end) and widens a conical chamfer that was cut across. Rust computes the radii from
  the reach along the axis and the slope of the cone, and ignores conical slivers narrower than 0.01 mm (the standard chord tolerance) in
  both chamfer and cone detection so facet-mismatch slivers on a rim are listed as neither
- **An opening whose walls a bar parts is listed once**, not once from each side
- **A turned neighbor is measured.** Blood takes the distance from a rounded edge to a neighbor of the kind `Turned` as endless, so any
  such face passes. Rust measures its height over that surface
- **A search without a result has a near miss** with the size that it has, as for faces
- **The features are a value of their own**, so one search of the solid answers more than one question
- **Rows are called bores in `feruscad`** and carry no numbers of features. A model points at a feature by what it is

### Known limits, the same in Blood

- A countersink that was cut with a cone of other facets than its hole is in the kind of the hole, but its row begins below the cone
  and ends unevenly. Cut both with one tool to get both steps
- The length of a rounded edge comes from the area of its facets and is up to 1 % short
- The place of a rounded edge is the middle of one of its facets, so it lies anywhere along the edge
- A chamfer around a boss that is wider than 0.35 of its radius is a cone. It stays where it is when the boss gets wider or shorter
- A chamfer beside a wall shorter than 1.5 of its width is a side of its pocket, and has no name of its own
- Holes in a boss that moves stay where they are
- A pin in a hole, or the core of a ring groove, stays where it is when the hole moves
- An open slot in a file that gets so short that its straight sides are narrower than a facet of its round end is no longer told as a slot

### Edits, changed on purpose

- **A size that is too large and one that runs into something else are two faults.** Blood says `TooLarge` for both
- **A blind hole that would come out at the far side says so**, as does all that would move into another face, with the place. Blood says
  that the surface crosses itself
- **An edit of a feature of another solid names the most similar feature of this one**
- **Pockets, bosses and roofs take a whole drawing** with several areas. Blood takes one profile
- **Sizes and angles are checked once**, before anything is searched
- **A drill may start farther in front of the part than 1 mm, also with a head.** Blood folds its tool there and refuses, or cuts with it
- **A head deeper than its blind hole is refused.** Blood drills to the end of the head, deeper than asked
- **A hole does not get as wide as its head.** Blood drops the head there
- **No face gets narrower than 0.01 mm in an edit**, measured by its mean width (`2 * area / border`, exact for a strip or even ring and
  half the side for a square), both when faces are dragged and when a hole is closed and drilled again. Nothing would find it anymore. A
  wall that was pushed to 0.00001 mm from its counterbore gave a plain hole
- **A head can move along a round wall to where the wall begins more than 1 mm below the mouth.** Blood refuses that
- **A hole that runs past a pocket is not drilled again only as far as the pocket.** Half of such a hole can lie in the floor of the pocket.
  Where all of it moves into the pocket, Blood cuts the near part, closes the far part, and says nothing. Here that is refused with
  `MeetsOther`
- **One of two holes from one drill changes without losing both.** A drill through two walls gives both holes one face number. Where one of
  them changes, it gets a number of its own with the same names. In Blood the number then stands for no surface anymore, and both
  holes are gone from the list of features
- **A wall that was joined from two halves changes as a whole.** A part that was mirrored has two face numbers on one wall. Blood moves the
  surface behind the lower number only, so half of the wall claims its old radius or place, and the hole is gone from the list of features

### Pieces, changed on purpose

- **`boolean_steps` is left out.** A row of calls with `?` does the same, and each step is proven
- **`sections` is left out.** Map over the planes
- **`check_boolean` cannot name a solid that crosses itself**, since no `Solid` does
- **A new size needs at least one length.** `Resize` begins with one, so a size without any cannot be written. The first length
  gives the scale of the rest in proportion

`stress repeated all 1 400` repeats random parts in rows, grids and circles and beside their mirror image, half of them so that they touch,
and asks at 60 places each whether the part stands there after one of the steps: 1,600 results, 0 wrong and 0 refused. 152 of them no file
can hold, as copies meet at a bare edge. `stress digest repeated all 1 300` gives the bits of Blood for all 1,200

`stress edits all` makes parts from known steps, edits one feature, and holds the result against the part made with the edit from the start,
or against the exact room of the hole or boss at random points. An edge that got another shape is judged by the width of the new one, and
by all points farther than 4 mm from it. Seeds 1 to 400 of each family:

| Family | Refused | Not built | Wrong |
| --- | --- | --- | --- |
| dials, built, from a file and from halves | 0, 0, 1 | 0, 0, 0 | 0, 0, 0 |
| soft, built, from a file and from halves | 2, 2, 2 | 0, 0, 0 | 0, 0, 0 |
| workshop, built, from a file and from halves | 212, 210, 232 | 1, 1, 1 | 0, 0, 0 |
| tools | 27 | 25 | 0 |
| roofs | 0 | 9 | 0 |

A workshop part gets an edit that nobody planned, such as a wall pushed through a round corner, so half of them are refused. Another 1,500
seeds of each family from 10001 on give 0 wrong of 12,000 edits.

Blood gives the same bits for 1,760 of 1,800 edits at seeds 1 to 300. Of the other 40:

- 28 have the same points and other triangles or face numbers, after a round became a chamfer
- 8 are less than 1e-14 mm apart
- 1 is refused only in Rust, as its head is deeper than its blind hole
- 1 is refused only in Rust, and 2 differ, as the features of a file came in another order and the seed picked another one

## Repair of loose triangles

Compared at the same seeds with Blood cb5aed60, whose sines and cosines were replaced by the ones of `trig`. A seed makes a part as a
workshop does and damages its triangles: loose ones with turned and doubled ones among them, points on one side of an edge, holes,
flaps, a wall inside, two parts in each other, or a torn foot that is cut off. The faults, the solid with its face numbers and every
number of the report agree bit for bit.

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `Mesh.faults`, `Mesh.repair`, its options and report in `repair` | `repair.rs`, `repair/report.rs` | same |
| the bench in `repair`: weld, split, face alike | `repair/bench.rs`, `mesh/alike.rs`, `mesh/edges.rs` | same. All that turns triangles alike or lists edges of a mesh uses the last two |
| specks, faces outward and joined bodies in `repair` | `repair/bodies.rs` | same |
| `repair_holes` | `repair/holes.rs` | same |
| `repair_doubt` | `repair/doubt.rs` | same |
| `repair_flaps` | `repair/flaps.rs` | same |
| `repair_cut` | `repair/cut.rs` | same |
| `Solid.simplified` | `repair.rs` | same |

### Changed on purpose

- **Every refusal has a place** where one shows it, and `UncertainVolume` tells how much is open and how much may be. Blood gives only
  the kind
- **Holes that are too wide are refused by the widest one**, so that whoever allows the width named allows them all. Blood names the
  first
- `HoleTooLarge` is two kinds: `HoleTooWide`, which more leave can cure, and `HoleTooRagged`, which it cannot
- A Boolean that fails while bodies are joined keeps its own reason. Blood calls all but `Nothing` a crossing
- A side of a triangle, a point and a patch have types of their own, and a triangle knows whether it was given or covers a hole
- **A cavity that reaches into another body stays a cavity.** Blood asks how many surfaces go around it at one point, so it filled
  cavities where two hollow parts run into each other and gave the wrong volume in silence. Here only a surface that holds another one as
  a whole says which way that faces. An inward one that is held by none and lies mostly in another body is refused with its place, since
  it can be a broken cavity or a body that is inside out
- **A body that touches itself along an edge is no flap.** Blood takes any surface with a loose rim that meets a crowded edge for one, and
  lost whole bodies
- **A loose rim behind the plane of a cut says nothing** about the surface above it, which Blood drops
- **A point in the middle of one side of a crowded edge splits all sides there.** Blood splits only open edges and refuses the rest
- **A repair that welding broke is tried again with less of it.** Welding folds triangles that are thinner than its distance
- **Half of a cavity is not taken for a wall.** Where a wall cuts a cavity in two, each half closes the rest. Blood took the smaller one for
  the wall, filled it, and turned the other one inside out in silence. Here what is left has to face alike without a bent wall
- **An inner wall that hung on a dropped flap leaves its volume open too.** It can be the other half of a cavity
- The volume that a dropped flap may have held counts no edge where the flap touches itself
- **A surface inside the material is told unless it is a clear hollow.** Blood goes by the larger half of its triangles, and
  fills one that faces outward with the words that a body ran into another one. That can be a hollow which a program wrote inside
  out. Here such a surface, and one of which less than three quarters of the area agree, is listed with its place, and its volume
  counts as doubt. It is no more a body that ran into another one
- **A speck that faces inward is listed with the volume it took away**, not with one below zero

| Damage | Blood refuses | Rust refuses | Results that differ |
| --- | --- | --- | --- |
| cracked | 70 | 70 | 0 |
| split | 197 | 11 | 71, with other triangles for the same shape |
| holed | 155 | 155 | 0 |
| flapped | 1 | 1 | 0 |
| walled | 30 | 67 | 8, with a larger volume left open |
| sawn | 22 | 7 | 1 |
| heaped | 30, and it stops with an overflow at one | 14 | 25, 8 of them with the same corners |

Out of seeds 1 to 1,500 for each. All results that differ are right in Rust, or within the
volume they leave open. The 37 walled parts that only Rust refuses are right in Blood within what it leaves open: where a wall may be half of a
cavity, nothing tells the two apart, and other parts of the kind came out wrong in silence

The judge found none of the heaped parts wrong in Rust. In 10 of them nothing in the triangles tells the damage from another part, and that
part came out. Two that Rust refuses because a surface passes through itself are built by Blood

### Known limits

- **The volume left open is an estimate**, the same as in Blood. Of 6,000 parts with holes and no limit on
  their size or doubt it was too small in 15, mostly by a third or less. In some a hole took a whole wall of a bore, a step or a side of
  the part, of which nothing that is left tells. In the worst one 13,800 of 16,560 mm³ were off, and 2,760 reported. With the standard
  limits, 859 of 3,000 such parts were repaired, none of them more than 1 % off, and the others refused. Of these and the 302
  repaired of another 1,000 (seeds 1 to 3,000 and 70,001 to 71,000), the volume told was too small in 4, by 0.46 % of the volume at most
- Where a boss is gone as a whole, a flat hole is left, and nothing tells that something stood there
- An inside-out body with another one wholly in it looks the same as a body with a cavity
- Covers of large holes often pass through the rest of the part. That is found and refused, in about one of nine parts with holes

## Fewer triangles

Compared at the same seeds with the same Blood: the union and the cut of 2,700 random pairs, as they are, from a grid and with every point
out of place, and 3,000 pairs of bodies a hair apart. The solids with their face numbers, the count and the distance agree bit for bit.
Of the close pairs, 11 start from other solids already, as several points of the two bodies are equally near.

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `Solid.with_fewer_triangles`, its options and result in `simplify` | `simplify.rs`, `simplify/error.rs` | same |
| the ground in `simplify_ground`: room, creases, flat pieces | `simplify/ground.rs`, `simplify/pieces.rs` | same |
| the other side of a wall or a gap in `simplify_ground` | `simplify/opposite.rs` | same |
| `simplify_proof` | `simplify/proof.rs` | same |
| `simplify_thin` | `simplify/thinning.rs`, `simplify/plane_sum.rs` | same |

### Changed on purpose

- **Every refusal has a place** where one shows it. Blood gives only the kind
- **Of old triangles that are equally near, the first one counts.** In Blood the order in the search tree decides, and with it how far off the
  surface is said to be. Both distances are proven, and they differ in a few solids of a hundred. The comparison uses a Blood with this rule
- **The new solid knows how far its faces may be off**, as one from a grid does. A check that needs a round face closer than that answers
  `NotClear`. Flat faces stay in their planes and stay exact
