# Selecting, measuring, checking and repairing

A solid is a closed mesh of triangles. `Solid.topology` groups them into the
faces, edges and corners that a person sees:

```blood
let t = part.topology()?
let top = t.find_face(cad.face_finder().flat().facing(cad.Z_AXIS))?
let rims = t.find_edges(cad.edge_finder().round().beside(cad.face_finder().cylinder().with_radius(2.0)))?.all()?
let opened = part.choose_faces(top.triangles())?
```

## How triangles become faces

1. Neighboring triangles in one plane, to within 0.0001 mm, are one flat patch.
   That is wide enough for the rounding of an STL file.
2. Patches that meet at a turn of up to 15 degrees and have a similar breadth are
   facets of one round face. `part.topology(bend)` takes another angle.
3. Four or more facets that fit a cylinder or a cone get that kind, with axis and
   radius. Eight or more can be a sphere, or `Smooth` if they fit nothing simple,
   such as a ring. Fewer facets stay flat faces, so a hexagon is a hexagon.
4. A flat face that runs smoothly into a rounded edge stays a face of its own.
5. The border between two faces is one edge up to the next corner. A corner is
   where three borders meet, or where one turns by more than 30 degrees.

A round face has no seam. So a cylinder has 3 faces, 2 edges and no corner, where
exact kernels count a third edge along its side.

## What a face holds

`find_faces`, `find_face` and `Topology.faces` give a `Face`. `kind()` says what it is:

| `face.kind()` | Holds |
| --- | --- |
| `.Flat` | `outward`, the direction it faces |
| `.Cylinder` | `axis`, `radius`, and `hollow`, which is true for a hole and false for a pin |
| `.Cone` | `axis` from the tip into the cone, `degrees` between the axis and the side, and `hollow` |
| `.Sphere` | `center`, `radius` and `hollow` |
| `.Smooth` | Nothing. The face is round and none of the above |

A rounded corner or half of a hole is a `Cylinder` too, with the radius of its arc. The `degrees` of a countersink are half of
the angle that its screw is sold by: 45 for a screw head of 90 degrees.

`area()` and `center()` work for every kind. `outward()` is the mean direction, and `None` for a face that closes around
itself, such as the side of a whole pin.

The areas and lengths are those of the facets. Radius, axis and the direction of a
cylinder, cone or sphere are those of the surface that the facets follow.

An `Axis` has the point `through` that it goes through and its `direction`. `direction.vector()` gives that as a `V3`
of length 1. The point can lie anywhere along the axis, also outside of the part, except for a cone, where it is the tip.

## Finders

A finder is a description. Every call narrows it, and `not`, `or`, `and` and
`any_of` combine them.

| Finder | Searched with |
| --- | --- |
| `face_finder()` | `find_faces`, `find_face`, `find_faces_where`, `sorted_faces`, `first_face` |
| `edge_finder()` | `find_edges`, `find_edge`, `find_edges_where`, `sorted_edges`, `first_edge` |
| `vertex_finder()` | `find_vertices`, `find_vertex`, `nearest_vertex` |
| `loop_finder()` | `find_loops` |
| `corner_finder()` | `Loop.find_corners`, for the corners of a sketch |

A search gives `None`, `One` or `Many`, never the first of several. `one()` fails
with `NotFound` or `Several`. `first_face` and `first_edge` need an order, such as
`Largest`.

Faces and edges belong to the solid they were found on. Used on another one they
fail with `Foreign`, so search again after each change. So do those from another
`bend`, which numbers the faces in another way.

## Measuring

An exported file is measured like any other solid: `cad.read_stl(bytes)?.to_solid()?` gives it.
[recipes.md](recipes.md#measure-a-part) has a command that lists the faces of a file, and a whole program to copy that
compares a file with the numbers that were asked for.

- `Solid.bounds()` has the corners `low` and `high`, and `size()`. All three are a `V3` with `x`, `y` and `z`. The
  box of a drawing has its corners as calls: `drawing.bounds().low()`
- `Solid.volume_props`, `parts_volume_props`: volume, center, inertia and weight
- `Solid.surface_props`, `Topology.linear_props`, `Solid.main_box`
- `closest_points(a, b)`, and `DistanceQuery` for many questions about one part. The result has the
  `distance` in mm, and the points `first` on `a` and `second` on `b`. They are 0 mm apart when the
  surfaces meet
- `interference` and `interferences`: whether parts are clear of each other, closer
  than a clearance, touching or overlapping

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
several bodies, and a surface that passes through itself. Each check has a function
of its own too:

- `thinnest_wall` and `narrowest_gap` give an `Option` of a `Span`, with its `size` in mm and the points
  `from` and `to` at its ends. They measure from every point of every face straight
  across to a face that is parallel to within 30 degrees. The answer is exact for the
  triangles, not sampled. A knife edge sharper than 30 degrees has a thickness of 0.
  Where the way leads out through a steeper face, nothing is measured
- `bed_fit`, `bed_contact`, `first_layer_area`, `section_area`, `overhang`, `bodies`,
  `self_crossing`

`self_crossing` finds everything that Booleans and `Mesh.to_solid` refuse with
`Tangled`. It also finds surfaces that cross only along edges, such as two boxes with
parallel sides whose triangles were put into one mesh.

A part of 127,000 triangles takes about half a second per check, and 1.1 for
`print_problems`.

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

## Colors

`Solid.painted()` gives a solid that carries colors and tags on its faces.
`Painted.moved`, `union`, `cut` and `intersect` keep them, and a cut face looks like
the tool. `triangle_colors` gives one color per triangle for a file writer. `print.Body.painted`
takes such a solid to 3MF, and `painted` on a part of `files.read_threemf` gives one
back.

The result has the color of the first part as a whole, and faces without any color take
it. When the first part has none, its faces stay without one.

Colors hang on the [face numbers](design.md#names-that-survive-an-edit) of the solid,
and one face has one color. When only a part of a face gets a color, that part gets a
face number of its own. `Solid.simplified` joins such parts again and drops the borders
between flush faces, so use it on a solid that needs no colors.

Where flush faces of two parts overlap, the first part wins. That also holds after a
turn, when the faces agree only up to rounding: in 1,800 Booleans of turned blocks no
color left its part. `Painted.unsure_area` measures it for your own part, and is 0 when
every triangle lies on a face that its color came from.
