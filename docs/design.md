# Design

The Blood package `cad` is the library, and uses only the standard library. A
solid is a closed mesh of triangles. Lines, arcs and Bezier curves stay exact in
2D and become facets when a profile turns into a solid.

## Layout

Each area owns its files, and nobody else edits them. A new file of an area
starts with the area's name or with a name from its row.

| Area | Files in `cad/` |
| --- | --- |
| Core, shared | `error` `math` `affine` `plane` `tolerance` `solid` `mesh` `chosen` `bounds` `tree` `region` `clip` `boolean*` `primitive` `cad_tests` |
| Curves: profiles and sketches | `curve*` `path*` `profile*` `sketch*` `drawing*` |
| Solids: making and changing them | `sweep*` `edge*` `shell*` `draft*` `offset*` `thread*` `hull*` `pattern*` `feature*` |
| Topology: selecting, measuring, repairing | `select*` `measure*` `fit*` `printing*` `repair*` `color*` |
| Files | `stl*` `obj*` `dxf*` `import*`, and all of `files/` |
| Text and outlines of faces | `text*` `font*` `projection*` |
| Implicit: fields, lattices, voxels | `implicit*` `lattice*` `voxel*` |
| Mechanisms | `placement*` `assembly*` `mate*` `gear*` `motion*` `joint*` |

A change to a core file is small, only adds, and gets its own commit.

`files/` reads 3MF and SVG files. It is a package of its own because it needs the
packages `xml` and `zip`, and `cad` builds without downloads. The parts that all
readers share are in `cad/import*`: the error, the limits, the split of a mesh
into bodies and the pen for outlines. `Drawing.from_loops` sorts the outlines into
profiles.

`check/` reads STL files and shares no code with `cad`, so a mistake in one does
not hide in the other. `stress/` tries the Booleans and drawings on random hard
cases and the gears at many sizes.

`kit/` joins `cad`, `check`, `print` and `view` behind one command, as [models.md](models.md) says. Its only geometry
is the relief of the first layer. `cad` knows nothing about it. Everything that `export` writes comes from `files` in `kit/run.blood`, which is
also the place for more kinds of files. `kit/pictures.blood` draws the pictures with `view`.

Numbers that depend on a printer have one owner, `kit/printer.blood`: the bed, the gap of each fit and the allowances.
`Builder.build` gets it, and it remembers which values came from a profile, so a report cannot pass a default off as
measured. A `Clearance` with a gap of zero or less, or of the class `Press`, is a pressed pair. Only such a pair may
share material, and `kit/contact.blood` measures how deep.

All files of the package share one namespace. Start the names of free helper
functions and constants with the area's word, or make them methods of a type
that the area owns. Two areas that both add `fn trim(...)` will not merge.

## Where input is checked

`V2`, `V3`, `Affine` and `Affine2` are plain numbers, so arithmetic with them
cannot fail. Every step that takes numbers into a shape checks them, once:

| Type | Promise | Made by |
| --- | --- | --- |
| `Direction`, `Plane` | Length one, axes at right angles | `Direction.new`, `Plane.new`, `Plane.facing`, `Plane.named` |
| `Tolerance` | A chord from 0.00002 to 10 mm, a turn from 0.1 to 90 degrees | `Tolerance.new` |
| `Loop` | Closed. It may still cross itself | `Path.close`, `Loop.polygon` and others |
| `Profile` | An outline with holes that neither cross nor touch at the standard tolerance | `Profile.new`, `Profile.with_holes` |
| `Font` | Tables that lie within the file. A glyph is checked when a text uses it | `Font.parse`, `Fonts.load` |
| `TextOutline` | At least one area. The areas neither cross nor touch | `Font.draw` |
| `Drawing` | At least one profile. Profiles neither cross nor touch | `Loop.drawing`, `Drawing.from_loops`, its Booleans and offsets |
| `Sheet` | A drawing on a plane | `Drawing.on`, `Wire.sheet`, `Solid.sheet` |
| `Wire` | At least one curve in space, each starting where the last one ends | `Wire.lines`, `Path.on` and others |
| `Mesh` | Finite points, and every corner has a point. It may be open or empty | `Mesh.new`, `Mesh.from_places` |
| `Solid` | Closed, within 1 km of the origin, every surface facing the right way, a volume above zero | `Mesh.to_solid`, sweeps, Booleans, `Solid.moved` |
| `ChosenEdges`, `ChosenFaces` | At least one, and bound to one solid | `Solid.choose_edges`, `Solid.choose_faces` |

Lofts, Booleans and `Mesh.to_solid` search for triangles that pass through each
other or fold back, and fail with `Tangled`. The search is not a proof.
[kernel.md](kernel.md) says what it misses. A new operation that can bend a
surface through itself has to call `Solid.is_tangled` before it returns.
Solids from fields do not: a triangle never leaves its cell, and the ones in a
cell are chosen apart. Their tests run that search instead.

A reader of a file returns a `Mesh`. `Mesh.to_solid`, `Mesh.to_solids` and
`Mesh.repair` are the ways from there to a `Solid`. The first makes one solid and
changes nothing. `Mesh.repair` reports every change, and fails when the holes that it
closed leave open what the volume was. `Mesh.to_solids` splits a file into its bodies,
each with its cavities, and also refuses walls of no thickness. It has a search for
crossings of its own, because 32-bit files get coarser far from the origin. Only
`Mesh.voxel_repair` goes another way, as it builds a new surface on a grid. Several
parts are a list of solids. There is no solid that holds parts nobody compared, and
`fit` tells whether two solids overlap.

A selection carries a digest of the solid it was made on. An operation reads it
with `sides_on(solid)` or `triangles_on(solid)`, which refuses every other solid
with `WrongSolid`. So select again after each change.

## Tolerances

Lengths are in millimeters and angles in degrees. The constants are in
`cad/tolerance.blood`:

| Name | Size | Meaning |
| --- | --- | --- |
| `REACH` | 1e6 | The farthest a coordinate may be from zero |
| `SPECK` | 2e-5 | Edges and triangle heights below this disappear in Booleans |
| `LEVEL` | 1e-6 | How far a point may leave a flat face when it is merged away |
| `JOIN` | 1e-9 | Points of a sketch closer than this are one point |
| `MOST_POINTS` | 10,000 | Points along one curve or path |
| `MOST_DRAWN` | 500,000 | Points of all outlines and holes of a drawing together |
| `MOST_TRIANGLES` | 4,000,000 | Triangles of one sweep |

- An operation with curves takes a `Tolerance` as its last parameter, or in its
  options, with `Tolerance.standard()` as the default: facets within 0.01 mm
  that turn by at most 8 degrees.
- The points of a curve lie on it, so an outer surface comes out a little small
  and a hole a little narrow.
- Surfaces that should match need the same tolerance and direction. Otherwise
  their facets differ and leave slivers.
- Use exact quarter turns through `sin_cos_degrees`, so that flush faces stay
  flush.
- Never compare for equality across a Boolean. Use a constant from the table.

## Errors

- Expected errors are typed `fails` rows. A failure is never an empty result, a
  default value or a comment.
- `ShapeError` belongs to the core. Every other area has an enum of its own in
  its own file, such as `StlError`, `SketchError` and `DrawingError`, with
  `std.Show` derived and one doc comment per kind.
- An operation or selection that leaves nothing fails with `ShapeError.Nothing`.
- A result that cannot be told from a wrong one is refused, or has a name of its
  own, such as `Fit.Unclear`.
- Test numbers for what must be true, as in `if !(x > 0.0) { fail ... }`. NaN
  fails every comparison, so this form refuses it too.

## Adding an operation

1. Put it in a file of your area. Functions that make a solid are free
   functions, such as `extrude`. Those that read or change one shape are methods.
2. Take checked types where they exist, and put optional inputs in a struct with
   defaults, such as `RoundOptions`. If brepjs has another name for it, say so
   in the doc comment.
3. Build new solids from points and corners through `Solid.from_triangles`, or
   out of existing operations. Both check that the result is closed.
4. Give the operation a limit where it could run away, as `TooFine` does. An
   error about a count says how many there are and how many work, as
   `TooManyPoints` does.
5. Test it in `cad/<file>_tests.blood`.

`cad/primitive.blood` is a short example.

## Tests

- Test files end in `_tests.blood` and sit beside the code. `cad_tests.blood`
  has the shared helpers `near`, `cube`, `centered` and `sound`.
- Compare with an exact value where one exists, and otherwise with a brepjs
  measurement and a stated tolerance.
- Test one refusal for each way that a step can fail, by its kind.
- Keep every failure that was fixed as a case with a name or a seed.
- `scripts/test.sh` runs everything. The bassinet shows changes in the kernel,
  because its part lists hold a digest of every file.

## Names that survive an edit

This is a plan, not code. Today a selection ends with the next change.

A Boolean already knows where each new triangle comes from: it cuts up the faces
of its inputs one by one. If every triangle carried the number of the model face
it belongs to, a Boolean could pass that number on, `Solid.moved` could keep it,
and an edge could be named by its two faces. Sweeps would hand out the first
numbers, such as "side 3 of the outline" or "lid". The open questions are:

- Cleaning after a Boolean merges triangles. It would have to stop at a change
  of number, which leaves more triangles on flush faces. `combine_marked`
  does so for colors
- A face can be split or vanish. A lookup by name then finds several faces or
  none, and must fail when the caller asked for one.
- The digest in a selection would give way to these numbers.
