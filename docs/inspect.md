# Selecting, measuring, checking and repairing

`Solid.topology` finds the faces, edges and corners that a person sees:

```blood
let t = part.topology()?
let top = t.find_face(cad.face_finder().flat().facing(cad.Z_AXIS))?
let rims = t.find_edges(cad.edge_finder().round().beside(cad.face_finder().cylinder().with_radius(2.0)))?.all()?
let opened = part.choose_faces(top.triangles())?
```

## Where faces come from

A part that was built with this package knows the surface behind each triangle. Triangles that
touch and lie on one and the same surface are one face, with the exact axis and radius. How fine
the facets are makes no difference, and a polygon with 40 sides has 40 flat faces, as it was drawn.

A file has triangles only. The same goes for `hull`, `roof`, threads, fields and sweeps along a
path. There the faces are fitted to the triangles:

1. Neighboring triangles in one plane, to within 0.0001 mm, are one flat patch.
   That is wide enough for the rounding of an STL file.
2. Flat patches are facets of one cylinder, cone, ball or ring when all of their corners lie on it, as exactly as the
   numbers of the file are written. The face gets that surface, with axis and radius. So a wall and the round beside it are
   two faces, and a hole that a slot parted keeps its size.
3. A circle needs 15 or more sides, or several degrees of a finer one. A hexagon stays a hexagon. Patches that fit nothing
   and meet at less than 15 degrees are one `Free` face. For another angle, call `part.with_faces_by_angle(20.0)?` first.

`part.find_surfaces()?` lists what was found, with `off`, how far the corners lie from the surface in mm, and `sureness`. Only
surfaces that are `Sure` become faces. A polygon with 9 to 14 sides is `Likely` a circle, and you decide.

The number of decimals in the file is taken into account. When something else has moved the points, such as a turn after the
rounding or another program, say how far in mm: `part.with_surfaces_found(0.002)?`. The same call before a sweep of changes keeps the search from running again each time.

`face.is_exact()` tells which of both it is. A cut or a union keeps it for each face, so a hole drilled into an
imported part is exact.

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
| `.Free` | Nothing. The face is curved and none of the above, or nobody can tell |

This is the `Surface` that `Solid.surface` gives for the number of a face too. A face never has the last kind, `.Unknown`,
which stands for triangles that no face was fitted to yet. `face.number()` is its number, for a color or a detail on it,
and `face_finder().numbered(cad.START_FACE)` finds the face that a sweep started from.

A rounded corner or half of a hole is a `Cylinder` too, with the radius of its arc. The `degrees` of a countersink are half of
the angle that its screw is sold by: 45 for a screw head of 90 degrees.

`area()` and `center()` work for every surface. `outward()` is the mean direction, and `None` for a face that closes around
itself, such as the side of a whole pin.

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
| `.Hole` | `radius`, `depth`, and at the `mouth` and the `floor` a `Countersink`, `Counterbore`, `Flat`, `Pointed` or other end |
| `.Slot` | `width`, `length`, `depth`, `through`, and `open` when it runs out of the side of the part |
| `.Pocket`, `.Post` | `shape` of the outline with its sides and width, and `depth` or `height` |
| `.Boss` | `radius` and `height` |
| `.Round`, `.Chamfer` | `radius` or `width`, the whole `length`, and `inner` in a corner |
| `.Cone`, `.Ball`, `.Ring`, `.Arc` | What is left of round faces |

`feature.faces()` chooses its faces for other operations. `number()` is the place in the list. The same file always gives the
same numbers, and `measure --features`, `view --features` and `numbered_feature` agree on them. After a change to the part
they can move on, so a program that edits a part should pick by kind, size and place.

What is not found:

- Gear teeth, letters, threads and free curves are no features. Their faces are `Free`
- A hole with 3 to 14 sides is a pocket with so many sides. From 9 sides on, the line says `maybe a coarse circle`
- A round or cone of one or two facets stays flat
- A pocket whose walls lean, or whose mouth is no closed line in one plane
- In a text file with two decimals, small holes, countersinks and rounds. Three decimals are enough for most parts. Where a part
  has slivers, such few decimals can fold them over each other, and then `to_solid` fails with `Tangled`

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

`Solid.print_problems(rules)` lists what is wrong for a printer: too large for the
bed, not on the bed, a small first layer, steep overhangs, thin walls, narrow gaps,
more or fewer bodies than the `bodies` of the rules, which is 1 unless you say so, and a
surface that passes through itself. Each check has a function of its own too:

- `thinnest_wall` and `narrowest_gap` give an `Option` of a `Span`, with its `size` in mm and the points
  `from` and `to` at its ends. They measure from every point of every face straight
  across to a face that is parallel to within 30 degrees. The answer is exact for the
  triangles, not sampled. A knife edge sharper than 30 degrees has a thickness of 0.
  `thinnest` gives the edge and the thinnest wall between other faces apart.
  Where the way leads out through a steeper face, nothing is measured. Between two edges it is not either, so
  `closest_points` of two passages can be [a little less](recipes.md#measure-a-part)
- `bed_fit`, `bed_contact`, `first_layer_area`, `section_area`, `overhang`,
  `overhang_places`, `support_volume`, `air_starts`, `bodies`, `self_crossing`

`self_crossing` finds everything that Booleans and `Mesh.to_solid` refuse with
`Tangled`. It also finds surfaces that cross only along edges, such as two boxes with
parallel sides whose triangles were put into one mesh.

A part of 127,000 triangles takes about half a second per check, and 1.1 for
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

`goals` puts what matters most to you first among steps 4 to 8. When nothing passes step 2
or 3, those stay that come closest, and `why` says so. When several are left, the present
way wins. If it is not among them, steps 4 to 8 decide once more, with 1% of the room for
what is about as good.

`ways.clearly_better()` gives the best way only when turning the part is worth it: the present
way does not fit, stand or hold on, or at least half of the support goes, and that is 10% of
the volume of the part or more, or nothing starts in the air any more. It also gives the present way when
the part fits only after a turn on the bed. `ways.clear_gain()` names the reason. The
[kit](models.md#checks) shows both as a tip.

`ways.with_contact({ way => … })` chooses once more by your own measure of the contact, such as
that of a narrower first layer. Give `None` for a way that cannot be printed,
but not for the present one.

What the choice does not know:

- **Strength.** The angle to a load is geometry, not a number for how much a part holds.
  Name the stress inside the part: the load on a shelf bends its bracket along both legs,
  so name both
- **Bridges.** A level face between two walls often prints without support, and counts as
  overhang here. `support` is the room below, and a slicer fills only part of it
- **Looks.** Layer lines, support marks and the bed side are not compared
- **Bodies above the bed.** They rest on support, and only `overhang` and `support` tell of them
- Other tilts. A part that prints best at 30 degrees on no face at all is not found

Nothing was printed to test the order. The numbers agree with a separate computation on
30,000 random parts, half of them rounded as in a file, and `support` on 22,000 of them. A
part of 370,000 triangles takes about 5 seconds, and a rough scan of 400,000 about 15.

## What starts in the air

An edge or a point that starts in the air is no overhang when its sides are steep: the bar of
a chain link, or a cone on its tip under an arm. It still needs support or a bridge, and
slicers do not warn about it. `Solid.air_starts(degrees)` lists such places, the longest
first. Each `AirStart` says where it is (`box`), how far it reaches (`length`), how much air is
below it (`gap`) and whether it is `free` or grows out of the part at an end. `overhang` is the
area that `Solid.overhang` counts there, as for a level patch. Up to 1 mm² of it is a speck that slicers
leave without support, so `is_steep()` is still true.

It finds every piece that grows by a layer before it joins something lower. Of edges held at
an end it finds those where one layer reaches more than 2 mm over air. Only the stretch with
air below it counts, so an edge over two pockets in a plate is two places. It leaves out what
starts less than a layer above the bed or the part below, edges beside an overhang above 1 mm², and
edges that their own layer joins to a wall beside them.

In 8,000 random parts, all pieces agree with those that begin in a cut right above each low
point. A comparison of neighboring layers found 5 edges held at an end that the search missed:
they rise and fall by about a layer, a little steeper than its limit. For 40,000 edges over
random blocks, the length and the room of each stretch agree with those of the blocks. A block that holds the
side of an edge over less than 0.25 mm can be missed, and then two places are told as one.

## Repair

`Mesh.repair` turns an imported mesh into a solid. It welds open borders, drops
doubled and collapsed triangles, turns triangles that face the wrong way, closes
holes and joins bodies that run into each other. Bodies that only touch stay apart,
and a cavity stays open, even one that touches the outside. `Repaired.report` lists every
change: each hole with its size, each dropped piece with its volume, and the volume
and area before and after.

It closes holes up to 10 mm wide and drops only pieces without volume, unless
`RepairOptions` say otherwise. If the result would still be open, inside out or pass
through itself, the repair fails.

The cover of a hole is a guess. `volume_doubt` in the report estimates how far apart the
volumes are that fit the hole: every way to span the points of its rim, the faces
around it drawn on until they meet, and a tube to another hole as wide as the larger of the
two. When all holes together leave open more than 1% of the volume, the repair fails with
`UncertainVolume`. `RepairOptions.largest_doubt` changes that share, and
`std.f64.INFINITY` always gives the solid with its report.

A missing triangle, a missing face between parallel walls and a small hole in a round
wall pass. A box without two triangles over an edge, a lost corner, the lost tip of a cone
or ridge of a roof and the lost wall of a bore are refused.

The check would rather refuse too much. Tapered walls without their flat end are refused,
as they may have run on to a tip. So are some parts with a hole on each of two sides, as
a bore may have joined them. Of 3,000 solids that lost two triangles, one in six was
refused although the repair was right. Raise `largest_doubt` when you know what was there.

It is no proof that the volume is right. In 12,000 solids that lost triangles at random no
repair passed with an error over 1%, but some losses leave no trace in what remains:

- A pin that stood on a missing face, or a pocket behind it, is gone without a word
- A ring of which exactly half or one straight piece is left becomes a bar
- A bore that was wider inside than at both ends counts as one of the wider end
- A bore with only three walls is missed when the faces around it slope up to its ends

So look at `holes` in the report when a file had wide ones.

## Fewer triangles

A scan or a solid from a [field](fields.md) can have a hundred times the triangles that its
shape needs. `with_fewer_triangles` takes most of them away, and moves the surface by no
more than you allow:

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
- On a dense mesh, a distance far larger than the triangles has less effect than it could,
  as the search for the other side of walls stops early. Calling it again takes more away.
  The distances of all calls add up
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
