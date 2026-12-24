# Selecting, measuring, checking and repairing

`Solid.topology` finds the faces, edges and corners that a person sees:

```blood
let t = part.topology()?
let top = t.find_face(cad.face_finder().flat().facing(cad.Z_AXIS))?
let rims = t.find_edges(cad.edge_finder().round().beside(cad.face_finder().cylinder().with_radius(2.0)))?.all()?
let opened = part.choose_faces(top.triangles())?
```

## Where faces come from

A part built with this package knows the surface behind each triangle. Touching triangles
that lie on the same surface form one face, with the exact axis and radius. Facet
density makes no difference, and a 40-sided polygon has 40 flat faces, just as it was drawn.

An imported file contains triangles only. The same applies to `hull`, `roof`, threads, fields, and sweeps along a
path. In those cases, faces are fitted to the triangles:

1. Neighboring triangles in one plane within 0.0001 mm merge into one flat patch,
   wide enough to absorb STL rounding.
2. Flat patches are facets of one cylinder, cone, ball or ring when all their corners lie on it, as exactly as the
   file writes its numbers. The face gets that surface, with axis and radius. A wall and the round beside it are
   two faces, and a hole that a slot cuts apart keeps its size.
3. A circle needs 15 or more sides, or several degrees of a finer one, so a hexagon stays a hexagon. Patches that
   fit nothing and meet at less than 15 degrees form one `Free` face. For another angle, call
   `part.with_faces_by_angle(20.0)?` first.

`part.find_surfaces()?` lists what was found, with `off`, how far the corners lie from the surface in mm, and `sureness`.
Only surfaces that are `Sure` become faces. A polygon with 9 to 14 sides is only `Likely` a circle, and you decide.

The search reads the number of decimals from the file, and the part remembers it when you move, turn or scale it. When something else moved the points, such as another program,
say how far in mm: `part.with_surfaces_found(.Some(0.002))?`. Make the same call before a long series of changes, so
the search runs only once.

`face.is_exact()` tells whether the solid has the surface on record or fitted it just now. `with_surfaces_found` puts
fitted surfaces on record, so ask `find_surfaces` first when you need to know how far they are off. Booleans preserve
this per face, so a hole drilled into an imported part is exact.

The border between two faces is one edge up to the next corner. A corner is where three
borders meet, or where one turns by more than 30 degrees and the surfaces do not explain it.

A round face has no seam. So a cylinder has 3 faces, 2 edges and no corner, where
exact kernels count a third edge along its side.

## What a face holds

`find_faces`, `find_face` and `Topology.faces` give a `Face`. `surface()` says what it is:

| `face.surface()` | Holds |
| --- | --- |
| `.Flat` | `outward`, the direction it faces, and `through`, a point of its plane |
| `.Cylinder` | `axis`, `radius`, and `hollow`, which is true for a hole and false for a pin |
| `.Cone` | `axis` from the tip into the cone, `degrees` between the axis and the side, and `hollow` |
| `.Sphere` | `center`, `radius` and `hollow` |
| `.Torus` | `axis`, `ring_radius`, `tube_radius` and `hollow`, as at a rounded rim |
| `.Turned` | `axis`, `curve` and `off`, for any other curve that runs around an axis, as the side of a vase. Only on built parts, not from a file |
| `.Free` | Nothing. The face is curved and none of the above, or nobody can tell |

This is the `Surface` that `Solid.surface` gives for the number of a face too. A face never has the last kind, `.Unknown`,
which stands for triangles that no face was fitted to yet. `face.number()` is its number, for a color or a detail on it,
and `face_finder().numbered(cad.START_FACE)` finds the face that a sweep started from.

A rounded corner or half of a hole is a `Cylinder` too, with the radius of its arc. The `degrees` of a countersink are half of
the angle that its screw is sold by: 45 for a screw head of 90 degrees.

`area()`, `center()` and `bounds()`, the box around the face, work for every surface. `outward()` is the mean direction,
and `None` for a face that closes around itself, such as the side of a whole pin.

The areas and lengths are those of the facets. Radius, axis and the direction of a
cylinder, cone, sphere or torus are those of the surface that the facets follow.

An `Axis` has the point `through` that it goes through and its `direction`. `direction.vector()` gives that as a `V3`
of length 1. The point can lie anywhere along the axis, also outside of the part, except for a cone, where it is the tip.

## Features of a part

`Topology.features` lists the holes, slots, pockets, bosses, posts, rounds and chamfers. This is the way to find out what a part
from a file consists of, and it works on built parts too:

```blood
let t = cad.read_stl(bytes)?.to_solid()?.topology()?
let lines = [f.in_words() for f in t.features()]
let screw = t.find_feature(cad.feature_finder().hole().with_radius(1.6))?
let near = t.nearest_feature(cad.feature_finder().hole(), cad.v3(38.0, 12.0, 6.0))?
```

A line reads `hole, 3.2 mm, through, 6 mm long, at (10, 10, 6) along -z`. The size of a hole is its diameter. The place is the
middle of its mouth, or of the foot of a boss, and the direction is the way that a drill goes in. `kind()` has the same as numbers:

| `feature.kind()` | Holds |
| --- | --- |
| `.Hole` | `radius`, `depth`, and at the `mouth` and the `floor` a `Countersink`, `Counterbore`, `Flat`, `Pointed`, `Narrower` or other end |
| `.Slot` | `width`, `length`, `depth`, `through`, and `open` when it runs out of the side of the part. An open one is as long as its shorter wall and as deep as the plate at its round end |
| `.Pocket`, `.Post` | `shape` of the outline with its sides and width, and `depth` or `height` |
| `.Boss` | `radius` and `height` |
| `.Round`, `.Chamfer` | `radius` or `width`, the whole `length`, and `inner` in a corner |
| `.Cone`, `.Ball`, `.Ring`, `.Arc` | What is left of round faces. `around` of a cone is 360 for a whole one, and less for a part of it, such as the corner between two leaning walls |

Each width of a stepped hole or shaft is a feature of its own, so that it can be moved and resized alone. Only the place for a screw head
is not: a `Counterbore` or `Countersink` belongs to the narrower hole that it leads into. `feature.row()` is all of them together:
the `steps` with their radius and length from the mouth of the hole or the free end of the shaft, the point `at` where they start, how
both `ends` are cut, and the numbers of the `features`. In a ring groove `core` is the radius of what stands in the middle, and `open` is
the side to which half of a hole is open. `t.flats_on(boss)` has the flats of a shaft and the grooves for a key in it:

```blood
let t = motor.topology()?
let shaft = t.find_feature(cad.feature_finder().boss().with_radius(2.5))?
let whole = if shaft.row() is .Some(r) { r.length() } else { 0.0 }
let flats = t.flats_on(shaft)?
```

`feature.faces()` chooses its faces for other operations. `number()` is the place in the list. The same file always gives the
same numbers, and `measure --features`, `view --features` and `numbered_feature` agree on them. After a change to the part
they can move on, so a program that edits a part should pick by kind, size and place.

Slots, cones and some holes changed, so an older program can get other answers:

- **Open slots**: `at` is their middle now. It was off by half of the radius, so a `nearest_feature` that is given the old place still finds it
- **Around the corner of a box**: two open slots, one in each side, each as deep as its own wall. It was one slot with a negative depth, or two
  that were too deep
- **Slots that get wider, and those with a wall across their open end**: pockets now, since they have no one width or no way out. Search their
  round ends with `with_radius`
- **Cones with a groove all around**: two cones, one on each side of it. It was one over the whole height
- **Holes through a thin plate that leans**: as deep as the plate is along their axis. It was the height of their whole rim
- The numbers of all features after one of these move on

What is not found:

- Gear teeth, letters, threads and free curves are no features. Their faces are `Free`
- A hole with 3 to 14 sides is a pocket with so many sides. From 9 sides on, the line says `maybe a coarse circle`
- A round or cone of one or two facets stays flat
- A blend whose radius changes by 1 percent or more along it, and a round that scaling in one direction squeezed by 2 percent or
  more along one of its walls. Squeezed toward the middle of the edge, it stays within 0.05 percent of a round one for longer,
  up to 10 percent, and then the list has the radius that fits. In a text file a squeezed round can still show as rounds of
  nearly its size
- In a file, a round of about 1 mm or less along a round wall, as at the foot of a boss on a pipe. Larger ones are in the list,
  and those of the part that you built, too. Coarse facets leave the radius open by up to 2 percent there
- A pocket whose walls lean, or whose mouth is no closed line in one plane
- In a text file with two decimals, small holes, countersinks and rounds. Three decimals are enough for most parts. Where a part
  has slivers, such few decimals can fold them over each other, and then `to_solid` fails with `Tangled`

## Change a finished part

A part that exists only as a file can be changed by its features. Each call takes one, and gives a new solid:

```blood
let plate = cad.read_stl(bytes)?.to_solid()?
let screw = plate.topology()?.find_feature(cad.feature_finder().hole().with_radius(1.6))?
let wider = cad.resize_feature(plate, screw, 5.0)?
let peg = wider.topology()?.find_feature(cad.feature_finder().boss())?
let moved = cad.move_feature(wider, peg, cad.v3(0.0, 4.0, 0.0))?
let top = moved.faces_at([cad.v3(20.0, 2.0, 6.0)])?
let thick = cad.push_faces(moved, top, 2.0)?
let corner = thick.topology()?.find_feature(cad.feature_finder().rounded())?
let done = cad.change_edge(thick, corner, .Round { radius: 5.0 })?
```

| Call | What it does |
| --- | --- |
| `resize_feature(part, feature, diameter)` | Gives a round hole or boss another diameter. Depth, countersink and rounds at its rim stay, and a drill tip or round floor grows with it |
| `move_feature(part, feature, by)` | Moves a hole, slot, pocket, boss or post by a vector. Along its axis a blind hole gets deeper and a boss longer |
| `change_edge(part, feature, shape)` | Makes a round or chamfer `.Sharp`, a `.Round` with another radius, or a `.Bevel`. For a countersunk hole that is the edge at its mouth |
| `push_faces(part, faces, distance)` | Moves flat faces, or the wall of a hole or boss, outward. The rounds and chamfers beside them go along |
| `remove_faces(part, faces)` | Closes the part without those faces: a hole, pocket, boss, slot, notch, groove, round or chamfer. For a feature pass `feature.faces()` |
| `stretch_face(part, face, distance)` | Makes the part longer behind a flat face, and moves all that is on that end |

`push_faces` and `move_faces` differ in the rounds: `move_faces` moves what goes on smoothly from a face with it. `stretch`
makes the part longer in the middle. Of the faces that `faces_at` gives, `push_faces` and `stretch_face` move only those right
at the places, not the walls behind a round. To make a slot with round ends wider all around, push `feature.faces()`.

After a change, find the next feature in the new part. The old ones belong to the part before it, and fail with `WrongSolid`.

An edit that cannot give a clean solid fails, and the part stays as it was:

- `BadEdge`: a face beside the feature cannot follow, such as a round wall that another one runs into. Holes in round walls work.
  A round that turns nearly all the way back cannot get `.Sharp`, and an edge cannot get another size where that of a wider
  chamfer goes on in line with it
- `TooLarge`: the feature would run over an edge or into another one, or a hole would start or end in another face than before
- `Mismatch`: that kind of feature has no such size

One chamfer of several that meet in a corner cannot change alone. Choose the faces of all of them and use `remove_faces`,
then `chamfer` the edges again. A pocket with two depths closes when you choose both floors and the step between them too. A round at the foot of a boss, a post or a wall is one feature all around, and `change_edge`
gives it another radius. Where it runs along a round wall that fails with `BadEdge`. `move_feature` takes it along.

## Finders

A finder is a description. Every call narrows it, and `not`, `or`, `and` and
`any_of` combine them.

| Finder | Searched with |
| --- | --- |
| `face_finder()` | `find_faces`, `find_face`, `find_faces_where`, `sorted_faces`, `first_face` |
| `edge_finder()` | `find_edges`, `find_edge`, `find_edges_where`, `sorted_edges`, `first_edge` |
| `vertex_finder()` | `find_vertices`, `find_vertex`, `find_vertices_where`, `nearest_vertex` |
| `loop_finder()` | `find_loops`, `find_loops_where` |
| `feature_finder()` | `find_features`, `find_feature`, `nearest_feature` |
| `corner_finder()` | `Loop.find_corners`, for the corners of a sketch |

`face_matches`, `edge_matches`, `vertex_matches` and `loop_matches` test a single one that you have.

A search gives `None`, `One` or `Many`, never the first of several. `one()` fails
with `NotFound` or `Several`. `first_face` and `first_edge` need an order, such as
`Largest`. `with_radius` and `with_area` take what is within 0.001 of the number. Give another slack after it, such as
`with_radius(4.0, 0.02)`.

Faces, edges, corners and loops belong to the solid they were found on. Used on another one they
fail with `Foreign`, so search again after each change. So do those of the same
triangles when they fall into other faces, as after `with_faces_by_angle`. A color changes no face.

## Names

A face, and the number of a face, belong to one solid. A name leads to a face after an edit, and when the program runs again
with other sizes:

```blood
let plate = cad.box(60.0, 40.0, 4.0)?.named("plate")?
let boss = cad.cylinder(6.0, 14.0, .{ at: cad.v3(20.0, 20.0, 2.0) })?.named("boss")?
let part = cad.union(plate, boss)?
let foot = part.named_edges(cad.feature("boss").side(0, 1), cad.feature("plate").end())?
let round = cad.fillet(part, foot, 2.0)?.with_new_faces_named("foot", part)?
let seat = round.named_surface(cad.feature("boss").end())?
```

`cad.feature("boss")` stands for all faces of the boss. `start()`, `end()` and `side(n, of)` are the parts of a sweep or primitive:
the bottom, the top and one wall out of so many. A box has the walls front, right, back and left, and a cylinder has one.

| Call | Gives | Take it to |
| --- | --- | --- |
| `named_surface(name)` | The exact plane, cylinder or other surface, however many pieces are left of it | Place and measure: sketch planes, distances, the axis of a hole |
| `choose_named(name)` | The triangles of the feature, in any number of pieces | Change or color: shells, drafts, tags |
| `named_face(name)` | One `Face`, and only when it is whole | Rely on the face being in one piece and not a part of a larger one |
| `named_edges(a, b)` | The edges where two named faces meet | `fillet` and `chamfer` |
| `face_finder().named(name)` | A rule for a search, beside others such as `flat()` | Find one of several copies |

A name leads to its face or to a `cad.FaceNameError`, such as `Gone` when a cut took the face away. [design.md](design.md#names-for-features)
lists what becomes of names in each step.

## Measuring

An exported file is measured like any other solid: `cad.read_stl(bytes)?.to_solid()?` gives it.
[recipes.md](recipes.md#measure-a-part) has a command that lists the faces of a file, and a whole program to copy that
compares a file with the numbers that were asked for.

- `Solid.bounds()` has the corners `low` and `high`, and `size()`. All three are a `V3` with `x`, `y` and `z`. The
  box of a drawing has `low` and `high` too, as a `V2`, and `width()` and `height()` in place of `size()`
- `Solid.volume_props`, `parts_volume_props`: volume, center, inertia and weight
- `Solid.surface_props`, `Topology.linear_props`, `Solid.main_box`
- `closest_points(a, b)`, and `DistanceQuery` for many questions about one part. The result has the
  `distance` in mm, and the points `first` on `a` and `second` on `b`. They are 0 mm apart when the
  surfaces meet
- `interference` and `interferences`: whether parts are clear of each other, closer
  than a clearance, touching or overlapping

`solid.widest_ball()` gives the widest ball inside of a solid, with its `center` and `radius`. For what `intersect` says that two
parts share, it tells how deep they reach into each other, and where.

`interference(a, b, clearance)` has four answers, and fails with `cad.InspectError`. Each answer carries what belongs to it:

```blood
let told = match cad.interference(base, lid, 0.15)? {
    .Clear { closest } => "${closest.distance} mm apart, more than the clearance"
    .Tight { closest } => "only ${closest.distance} mm apart"
    .Touching { at } => "they meet at ${at.x}, ${at.y}, ${at.z}"
    .Overlapping { volume } => "they share $volume mm3"
}
```

For a single answer, `cad.interference(base, lid)? is .Touching { .. }` is enough. A lid that rests on its box is
`Touching`, however wide the gap beside its lip is. Lift it a little first with `Solid.moved`.

## Before a print

`Solid.print_problems(rules)` lists printability issues: oversized for the
bed, not resting on the bed, small first layer, steep overhangs, thin walls, narrow gaps,
a body count different from `rules.bodies` (1 by default), and a
self-intersecting surface. Each check also has its own method:

- `thinnest_wall` and `narrowest_gap` return an `Option<Span>` with `size` in mm and endpoints
  `from` and `to`. They measure straight across from every point of every face
  to an opposing face within 30 degrees of parallel, computed exactly from the
  triangles rather than sampled. A knife edge sharper than 30 degrees has thickness 0.
  `thinnest` separates sharp edges from the thinnest wall between other faces.
  Nothing is measured where the ray exits through a steeper face, or directly between two edges, so
  `closest_points` between two passages can be [slightly less](recipes.md#measure-a-part)
- `bed_fit`, `bed_contact`, `first_layer_area`, `section_area`, `overhang`,
  `overhang_places`, `held_from_bed`, `support_volume`, `air_starts`, `bodies`, `self_crossing`
- `overhang_reach` tells how far an overhang is from the walls that carry it when it is printed, or that it starts in the air. What the
  first layer prints lies on the bed and carries the rest
- `overhang_in_need` gives the places of an overhang that may need supports, and leaves out short ledges, short bridges and small round holes,
  which [print without](recipes.md#is-this-overhang-fine)
- `overhang_above_itself` counts only the overhang that has the part itself below it, where supports
  from the bed cannot reach

`self_crossing` gives a place where a surface passes through itself or folds back onto itself. `Mesh.to_solid`, lofts, sweeps
and details run the same search and fail with `Tangled`. It also catches surfaces that intersect only along edges, such as
two boxes with parallel sides merged into one mesh, which Booleans do not look for.

A 127,000-triangle part takes about half a second per check, and 1.1 seconds for
`print_problems`.

## Which way up to print

`Solid.print_directions(rules)` compares ways to lay a part on the bed, orders them and
says why the first one won:

```blood
let ways = part.print_directions(.{ loads: [cad.Z_AXIS] })?
let best = ways.best()
let ready = part.moved(best.lay)?
let reason = ways.why()
```

For a table with 6 mm legs, `why` says: "Turn the part so that (0, 0, -1) points up. Of 6
directions, 1 needs no support."

It tries the part as it lies, on up to 8 of its largest flat faces and on up to 8 of the
largest faces of its convex hull. Each `PrintDirection` has these numbers, so you can
choose by your own rule from `ways.all()`:

| Field | Meaning |
| --- | --- |
| `up`, `lay` | The direction of the part that points up, and the `Affine` that lays the part on the bed that way |
| `contact` | Area on the bed, as `bed_contact` |
| `overhang`, `places` | Area that `overhang` counts, and where, largest place first |
| `support` | Volume straight below the overhangs, as `support_volume` |
| `starts` | Where the part starts in the air, as `air_starts`. `steep_starts()` counts those with `is_steep()` |
| `height` | Height of the part |
| `margin`, `lean` | How far the center of gravity lies inside of the outline around the contact, in mm, and how far the part can lean before it falls. Of several bodies, the one that falls first |
| `fit` | Whether it fits the printer. `lay` includes a turn on the bed when only that makes it fit |
| `bed_turn` | How far `lay` turns the part on the bed to make it fit, in degrees. Mostly 0 |
| `load_angle` | Angle between the layers and the worst load you named. 0 is along the layers, 90 pulls them apart |

The order comes from steps. Each one keeps the directions that pass, or that are about as
good as the best of those left:

1. It fits the printer
2. It can lean by 5 degrees without falling over
3. It has the contact that `PrintRules.least_first_layer` asks for
4. `LeastSupport`, within 1% of the volume of the part
5. `FewestStarts`: the fewest places that start in the air and count as no overhang, or as one up to 1 mm²
6. `AlongLayers`, within 5 degrees, when you named loads
7. `MostContact`, within 10%
8. `Lowest`

`goals` prioritizes what matters most among steps 4 to 8. When nothing passes step 2
or 3, the closest candidates remain and `why` says so. When several remain tied, the current
orientation wins; if it is not among them, steps 4 to 8 run again using 1% of each original tie margin.

`ways.clearly_better()` returns the top orientation only when reorienting is worthwhile: the current
orientation fails to fit, stand, or keep enough contact; or the new one removes at least half the support
saving at least 10% of the part's volume; or it eliminates all mid-air starts. It also returns the current
orientation when the part only fits after rotating on the bed. `ways.clear_gain()` gives the reason.
[`kit`](models.md#checks) shows both as a tip.

`ways.with_contact({ way => … })` re-ranks using your own contact-area function, such as
after narrowing the first layer. Return `None` for an unprintable orientation,
but not for the current one.

What the choice does not know:

- **Strength.** Load angle is purely geometric, not a strength calculation.
  Specify the internal stress directions: a shelf load bends its bracket along both legs,
  so list both
- **Bridges.** A horizontal face between two walls often prints without support, yet counts as an
  overhang here. `support` measures the full volume below, while a slicer fills only part of it
- **Appearance.** Layer lines, support marks, and bed-side surface finish are not compared
- **Bodies above the bed.** They rest on support, reflected only in `overhang` and `support`
- **Arbitrary tilts.** An orientation that prints best tilted at 30 degrees off any flat face is not explored

Nothing has been printed to test this ranking. Its metrics agree with an independent implementation across
30,000 random parts (half rounded as in an STL file), and `support` agrees on 22,000 of them. A
370,000-triangle part takes about 5 seconds, and a rough 400,000-triangle scan takes about 15.

## What starts in the air

An edge or point starting in mid-air is not an overhang when its sides are steep, such as the bar of
a chain link or a downward cone tip under an arm. It still needs support or bridging, and
slicers do not warn about it. `Solid.air_starts(degrees)` lists these features, longest
first. Each `AirStart` gives its bounding box (`box`), span (`length`), clearance below (`gap`),
and whether it is `free` or attached to the part at an end. `overhang` is the
area `Solid.overhang` counts there (such as a small flat tip); up to 1 mm² is a speck slicers
leave unsupported, so `is_steep()` remains true.

It catches any feature that grows by a layer before joining lower geometry. Among edges anchored at
one end, it flags those where a single layer extends more than 2 mm over air. Only the unsupported span
counts, so an edge spanning two pockets reports as two places. It ignores anything
starting less than a layer above the bed or underlying geometry, edges next to an overhang over 1 mm², and
edges connected to an adjacent wall on their own layer.

Across 8,000 random parts, every detected feature matches what appears in a slice just above each local
minimum. Comparing neighboring slices found 5 end-anchored edges that the search missed:
they rose and fell by about one layer, slightly steeper than its threshold. Across 40,000 edges over
random blocks, the reported length and clearance of every span matched the blocks. A support block contacting
an edge along less than 0.25 mm of its length can be missed, merging two spans into one.

## Repair

`Mesh.repair` turns an imported mesh into a solid. It welds open borders, drops
duplicate and degenerate triangles, flips inverted triangles, closes
holes, and unions overlapping bodies. Bodies that only touch stay separate,
and cavities stay open, even one touching the outside. `Repaired.report` lists every
change: each hole and its size, each dropped piece and its volume, and the volume
and area before and after.

Where three surfaces meet along an edge, one is too many. Repair drops a loose flap that hangs on an edge, and a
wall inside a closed body. A flap that is not flat could also be what is left of a body, so the volume it could have
enclosed counts as doubt, as below. Anything else of this kind is refused with `BranchingEdge`.

It closes holes up to 10 mm wide and drops only zero-volume pieces unless
`RepairOptions` says otherwise. If the result would still be open, inverted, or
self-intersecting, repair fails.

Covering a hole is a guess. `volume_doubt` in the report estimates the range of plausible
volumes that fit the hole: every span across its rim vertices, surrounding faces
extended until they meet, and a tunnel to another hole as wide as the larger of the
two. When all holes together leave more than 1% of the volume uncertain, repair fails with
`UncertainVolume`. `RepairOptions.largest_doubt` adjusts that fraction, and
`std.f64.INFINITY` always returns the solid with its report.

A missing triangle, a missing face between parallel walls, and a small hole in a curved
wall pass. A box missing two triangles across an edge, a missing corner, a missing cone tip
or roof ridge, and a missing bore wall are refused.

The check errs on the side of refusing. Tapered walls missing their flat end are refused
because they might have continued to a tip, as are some parts with a hole on two sides where
a bore might have connected them. Out of 3,000 solids missing two triangles, one in six was
refused even though the repair was right. Raise `largest_doubt` when you know what belongs there.

Passing is not a proof that the volume is right. Across 12,000 solids missing random triangles, no
repair passed with over 1% error, but some missing features leave no trace in the remaining mesh:

- A pin on a missing face, or a pocket behind it, vanishes silently
- A ring with only half or one straight segment left becomes a bar
- A bore wider inside than at its ends is bounded as if it were the width of the wider end
- A three-walled bore is missed when surrounding faces slope toward its ends

Inspect `holes` in the report whenever an imported file had wide holes.

### Models from scan apps and 3D generators

These apps write GLB files. `cad.read_glb` gives a part for every mesh in the scene, in place, with
its name and with z up:

```blood
let scan = cad.read_glb(std.sys.Fs.read("figure.glb")?)?
let figure = scan.parts[0].mesh.repair(.{ largest_hole: 50.0 })?.solid
// a generator makes every model about 1 m high, so this one becomes 80 mm
let size = 80.0 / figure.bounds().size().z
let small = figure.moved(cad.Affine.scale(size, size, size))?
```

GLB files are in meters. When an app wrote other lengths, name them: `read_glb(bytes, .Millimeter)`.
Look at `bounds` before you print.

Most of these models have open borders, so `to_solids` refuses them and `repair` closes them. Holes
are measured before you make the model smaller. A dense scan is slow to work with, so take
[triangles away](#fewer-triangles).

A phone scan is open at the bottom, with a ragged border. Cut that border off, and the scan gets a
flat base to print on. All other triangles stay exactly as they were scanned:

```blood
let mesh = scan.parts[0].mesh.clone()
// the border goes up and down by 5 mm, so the lowest 6 mm go
let base = cad.Plane.named(.Xy, mesh.bounds()?.low.z + 6.0)?
let figure = mesh.repair(.{ cut: .Some(base) })?.solid
```

`cut` keeps what lies in front of the plane, so another plane cuts in another direction. The cut face
can be as wide as it likes. A hole that crosses the plane is closed above it like any other hole.
`report.cut` has the area of the face.

When `repair` refuses a model, the error says what to do:

| Error | What the model has | What to do |
| --- | --- | --- |
| `HoleTooLarge` | A hole wider than `largest_hole`, which is 10 mm, or one with more than 800 corners that is not flat | Cut a ragged bottom off with `cut`. Otherwise raise `largest_hole`. A model that is meters large needs meters there too |
| `UncertainVolume` | Holes that could be closed in quite different ways, or a large bent flap, such as a lip without thickness around a face | Raise `largest_doubt`, and look at the result |
| `CrossesItself` | A surface that passes through itself. Models made for games and pictures often do, as do scans whose border folds over | Try `cut` if the fold is at the bottom. Otherwise use a grid, as below |
| `BranchingEdge` | Triangles that meet along an edge with no way to tell inside from outside | Use a grid |
| `OneSided` | A surface with a twist, such as a Möbius band, which has no inside | Cut it off with `cut` if it lies below. Otherwise mend it in the program that made it |
| `Misfacing` | Surfaces within each other whose directions contradict | Use a grid |
| `Nothing` | Only flat sheets without thickness | Give it a thickness in the program that made it |

A grid builds a new surface around everything the model surrounds, also when triangles cross, are
missing or face the wrong way. It cannot help a surface with only one side, and it closes wide
holes with a skin that is a guess. Choose cells as small as the details that matter to you:

```blood
let figure = mesh.voxel_repair(cad.Sampling.cell(0.5)?, .LeaveOut)?
```

Edges get rounded by up to one cell. Without `.LeaveOut`, it refuses a model with any wall, gap or
grain thinner than about two cells, with `TooThin`, and nearly every model of this kind has one. With it, such
parts are left out, close up or break into pieces, and no message tells where. So look at the
result with [`view`](pictures.md), and drop loose pieces with `repair` and `smallest_piece`.

`color` on a part is its plain color, and `painted` gives the bodies with the plain colors of
their faces. Pictures and colors of single corners are not read, so a part that only has those has
no color.

Hidden meshes are left out, and `scan.skipped` counts them.

What the reader refuses, and what to do:

| Error | Meaning |
| --- | --- |
| `Compressed` | Draco or meshopt packed the triangles with no uncompressed fallback. Re-export without compression |
| `Posed` | A skeleton or blend shape deforms the mesh. Bake the mesh into that pose before exporting |
| `OtherFile` | The mesh buffers live in an external file. Export everything in one GLB file |
| `Unsupported` | The file is not glTF 2, uses a geometry-altering extension, uses instancing, or uses sparse accessors |
| `WrongLength` | The file is truncated. Download it again |
| `BadSyntax` | Not a valid GLB file, or its JSON is damaged. A `.gltf` file is plain text; save it as GLB |
| `BadEntry` | An entry in the file is damaged; `list` and `index` identify which |

## Fewer triangles

A scan or a solid from a [field](fields.md) can have a hundred times more triangles than its
shape needs. `with_fewer_triangles` simplifies it while keeping the surface within
your allowed deviation:

```blood
let scan = cad.read_stl(bytes)?.to_solid()?
let light = scan.with_fewer_triangles(0.05)?
let told = "${light.removed} triangles went, and nothing moved more than ${light.farthest} mm"
let part = light.solid
```

- The distance holds in both directions, for every point of the old and the new surface. The
  new surface is compared with the old one from scratch before it is returned. If that
  proof fails, the call fails with `Unproven`
- Sharp edges stay, from 30 degrees on, and smooth faces get no new ones. `FewerOptions.sharp`
  changes that angle. Between small triangles, an edge counts when what lies up to twice the
  distance beside it turns as well, on average. So the noise of a scan makes no edges, and
  steps or ribs smaller than the distance can go
- Flat faces stay flat. A flat strip counts as part of a curve when it is so narrow that the
  curve through it is closer than the distance you allow. Such a face is `Surface.Free`
  afterwards, as it has no single plane any more
- Next to a thin wall or a narrow gap, the surface moves by at most a quarter of the
  thickness. So a wall of 0.4 mm keeps at least 0.2 mm, and never touches the other side
- A distance far larger than the shape needs takes much longer and hardly takes more away, as
  every triangle then looks far for the other side of its wall. A ball with a radius of 10 mm
  and 6,162 triangles keeps 124 of them after 0.1 s when you allow 1 mm, and 122 after 0.9 s
  when you allow 10 mm. Count on up to 1 ms for each triangle
- On a dense mesh with corners, that search can stop early, and the surface then moves less
  than it may. Calling it again takes more away. The distances of all calls add up
- Thousands of long, thin triangles on one face take seconds. A rod with 1,440 sides needs
  about 7 s when you allow 1 mm
- Faces keep their numbers. The border around a round face stays, and so does one between
  flat faces that are nearly flush
- The triangles of a scan turn more from one to the next afterwards. Call
  `with_faces_by_angle` with a larger angle before `topology`
- All points are points of the old solid. A round part therefore gets a little smaller, and a
  hole a little narrower
- Put drawings, grips and textures on a curved face before this. They take a place no more than
  0.1 mm from the triangles, so a point on the exact surface can be refused afterwards with
  `NoFace` when you allowed about that much or more

| Solid | Within | Before | After | Time |
| --- | ---: | ---: | ---: | ---: |
| Ball, 20 mm wide | 0.05 mm | 57,120 | 1,740 | 1.8 s |
| Block of 20 x 12 x 8 mm from a field | 0.05 mm | 12,396 | 44 | 0.3 s |
| Shell of 0.4 mm around it, from a field | 0.05 mm | 97,272 | 870 | 3.7 s |
| Gyroid of 1.2 mm in a closed cube of 30 mm, cells of 0.4 mm | 0.05 mm | 339,008 | 67,654 | 16 s |

A solid that passes through itself is refused with `Tangled`, so repair a broken scan first.
As after a Boolean, `to_stl` can still refuse a wall that is too thin for the file.
To merge only the triangles of flat faces, and to move nothing, use `Solid.simplified`.

## Colors

`Solid.painted()` gives a solid that carries colors and tags on its faces.
`Painted.moved`, `union`, `cut` and `intersect` keep them, and a cut face looks like
the tool. `triangle_colors` gives one color per triangle for a file writer. `print.Body.painted`
takes such a solid to 3MF, and `painted` on a part of `files.read_threemf` gives one
back.

The result has the color of the first part as a whole, and faces without any color take
it. When the first part has none, its faces stay without one.

A tag is a [name](#names) of the solid: `faces_tagged` also finds the features that `Solid.named` named, and
`named_surface` takes a tag.

Colors hang on the [face numbers](design.md#names-that-survive-an-edit) of the solid,
and one face has one color. When only a part of a face gets a color, that part gets a
face number of its own. `Solid.simplified` joins such parts again and drops the borders
between flush faces, so use it on a solid that needs no colors.

Where flush faces of two parts overlap, the first part wins. That also holds after a
turn, when the faces agree only up to rounding: in 1,800 Booleans of turned blocks no
color left its part. `Painted.unsure_area` measures it for your own part, and is 0 when
every triangle lies on a face that its color came from.
